"""Manual scene measurement from a live VODKA log. No game injection."""
import argparse, importlib.util, json, pathlib, statistics, time, datetime, hashlib
HERE=pathlib.Path(__file__).resolve().parent
spec=importlib.util.spec_from_file_location('frame_reports',HERE/'Extract-FrameReports.py'); parser=importlib.util.module_from_spec(spec); spec.loader.exec_module(parser)
def summarize(rows):
    if not rows: return {'samples':0,'status':'no_samples'}
    out={'samples':len(rows),'status':'ok','periodic_fps_mean':statistics.mean(r['fps'] for r in rows),'periodic_fps_min':min(r['fps'] for r in rows),'periodic_fps_max':max(r['fps'] for r in rows)}
    for k in ('frame_ms','cpu_prepare_ms','gpu_ms','copy_ms','copy_back_ms','dropped','pipelines_making'):
        out[k+'_mean']=statistics.mean(r[k] for r in rows)
    out['periodic_fps_stdev']=statistics.pstdev(r['fps'] for r in rows)
    out['warnings']=[msg for condition,msg in [(len(rows)<5,'Fewer than five periodic samples'),(any(r['pipelines_making']>0 for r in rows),'Pipeline compilation occurred'),(any(r['dropped']>0 for r in rows),'Dropped draws reported')] if condition]
    return out

def read_window(path, seconds):
    # Only complete newly appended lines; discard any partial line at start.
    with path.open('rb') as f:
        end=f.seek(0,2)
        if end:
            f.seek(-1,2); partial=f.read(1)!=b'\n'
        else: partial=False
        deadline=time.monotonic()+seconds; pending=b''; rows=[]
        while time.monotonic()<deadline:
            if path.stat().st_size<f.tell(): raise RuntimeError('Log truncated during measurement')
            pending+=f.read(); lines=pending.split(b'\n'); pending=lines.pop()
            if partial and lines: lines.pop(0); partial=False
            rows.extend(parser.parse(x.decode('utf8',errors='replace') for x in lines))
            time.sleep(min(.15,max(0,deadline-time.monotonic())))
    return rows

def main():
    p=argparse.ArgumentParser(description=__doc__); p.add_argument('plan',type=pathlib.Path); p.add_argument('log',type=pathlib.Path); p.add_argument('output',type=pathlib.Path); a=p.parse_args()
    raw=a.plan.read_bytes(); plan=json.loads(raw); scenes=plan['scenes']; a.output.mkdir(parents=True,exist_ok=False)
    result={'schema':1,'mode':'manual','plan_sha256':hashlib.sha256(raw).hexdigest(),'metric_note':'Periodic engine reports, not individual frame times. No 1% lows. Reporting windows can straddle boundaries.','scenes':[],'status':'incomplete'}
    def save():
        tmp=a.output/'report.tmp'; tmp.write_text(json.dumps(result,indent=2),encoding='utf8'); tmp.replace(a.output/'report.json')
    save()
    try:
        for i,s in enumerate(scenes,1):
            measure=s['measure_seconds']; settle=s.get('settle_seconds',0)
            if type(measure)!=int or not 1<=measure<=3600 or type(settle)!=int or not 0<=settle<=3600: raise ValueError('Invalid scene durations')
            print(f'\nScene {i}/{len(scenes)}: '+json.dumps(s.get('position',s.get('id')),ensure_ascii=False))
            answer=input('Teleport manually (or start cutscene), then Enter; s to skip, q to stop: ').strip().lower()
            if answer=='q': break
            if answer=='s': result['scenes'].append({'index':i,'scene':s,'status':'skipped'}); save(); continue
            if answer: raise ValueError('Unknown command')
            print(f'Stabilization: {settle}s'); time.sleep(settle)
            print(f'Measuring: {measure}s'); start=datetime.datetime.now(datetime.timezone.utc).isoformat(); rows=read_window(a.log,measure)
            result['scenes'].append({'index':i,'scene':s,'start_utc':start,**summarize(rows),'rows':rows}); save()
        else: result['status']='completed_with_skips_or_missing' if any(r['status']!='ok' for r in result['scenes']) else 'completed'
    except (KeyboardInterrupt,EOFError): print('Interrupted; partial report saved')
    finally: save()
    return 0 if result['status']=='completed' else 1
if __name__=='__main__': raise SystemExit(main())
