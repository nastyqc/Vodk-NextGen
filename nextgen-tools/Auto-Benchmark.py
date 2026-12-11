"""Autonomous position benchmark, requires the matching functional WorldSmith bridge."""
import argparse, datetime, hashlib, importlib.util, json, math, os, pathlib, subprocess, sys, time, uuid
HERE=pathlib.Path(__file__).resolve().parent

def module(name,file):
    spec=importlib.util.spec_from_file_location(name,HERE/file); m=importlib.util.module_from_spec(spec); spec.loader.exec_module(m); return m
measure=module('measure','Measure-Scenes.py')
config=module('config','Benchmark-Nexgen.py')

def wait_for(path,process,seconds,unavailable=None):
    deadline=time.monotonic()+seconds
    while time.monotonic()<deadline:
        if process.poll() is not None: raise RuntimeError('Engine exited')
        if unavailable and unavailable.exists(): raise RuntimeError(unavailable.read_text())
        if path.exists(): return path.read_text(encoding='utf8')
        time.sleep(.1)
    raise RuntimeError(f'Timeout: {path.name}')

def teleport(bridge,process,point):
    values=[point.get(k) for k in ('x','y','z','heading')]
    if any(type(x) not in (int,float) or not math.isfinite(x) or abs(x)>1e7 for x in values) or type(point.get('vehicle')) is not bool: raise ValueError('Position must include finite coordinates, heading and vehicle state')
    token=uuid.uuid4().hex
    text=' '.join([token,str(int(time.time())+30),*map(str,values),str(int(point['vehicle']))])
    tmp=bridge/'request.tmp'; tmp.write_text(text,encoding='ascii'); tmp.rename(bridge/'request.txt')
    if wait_for(bridge/(token+'.reply'),process,35)!='ok': raise RuntimeError('Teleport rejected or position not verified; stopping benchmark')

def main():
    p=argparse.ArgumentParser(description=__doc__)
    for k in ('engine','game','data','cache','output','plan'): p.add_argument('--'+k,type=pathlib.Path,required=True)
    p.add_argument('--console',choices=['series-s','series-x'],default='series-s'); a=p.parse_args()
    if os.name!='nt': p.error('Windows required')
    engine,game,data,cache,out,planpath=[getattr(a,k).resolve() for k in ('engine','game','data','cache','output','plan')]
    if not engine.is_file() or engine.name.lower()!='vodka.exe' or not game.is_file(): p.error('Invalid executables')
    if any(x==game.parent or game.parent in x.parents for x in (data,cache,out)) or data==cache or data in cache.parents or cache in data.parents: p.error('Separate data/cache/output outside game required')
    raw=planpath.read_bytes(); plan=json.loads(raw); scenes=plan['scenes']
    if not scenes or any(s['kind']!='position' for s in scenes): p.error('Disable cutscene: not supported yet')
    if plan.get('tracy'): p.error('Disable Tracy for autonomous mode: capture not yet connected')
    for s in scenes:
        if s.get('environment')!={'weather':'recorded','hour':'recorded','traffic':'normal'}: p.error('Environment overrides not implemented')
        if not 1<=s['measure_seconds']<=3600 or not 0<=s['settle_seconds']<=3600: p.error('Invalid durations')
    if not (engine.parent/'mods'/'worldsmith.dll').is_file(): p.error('Install the matching benchmark-enabled WorldSmith DLL first')
    if hashlib.sha256((engine.parent/'mods'/'worldsmith.dll').read_bytes()).hexdigest()=='dcd66d6e644023beee303610eb5ed4cc6d1c9e128e950b3e1ced7465ff53aa55': p.error('Official WorldSmith fac95df has no confirmed NEXGEN bridge; use manual benchmark')
    subprocess.run([sys.executable,str(HERE/'Verify-Nexgen.py'),str(engine.parent)],check=True)
    data.mkdir(parents=True,exist_ok=True); cache.mkdir(parents=True,exist_ok=True); out.mkdir(parents=True,exist_ok=False)
    bridge=out/'bridge'; bridge.mkdir(); log=out/'play.log'
    report={'schema':1,'mode':'automatic','plan_sha256':hashlib.sha256(raw).hexdigest(),'status':'incomplete','scenes':[],'metric_note':'Periodic FPS; camera, weather and clock not restored; no individual frame times.'}
    def save(): config.save(out/'report.json',report)
    env=os.environ.copy(); env.update(NEXGEN_BENCHMARK_BRIDGE=str(bridge),LARP_DATA_DIR=str(data),LARP_CACHE_DIR=str(cache),LARP_FRAME_GENERATION='off',LARP_LOG='info'); env.pop('LARP_NO_MODS',None); env.pop('LARP_MODS_DIR',None)
    for k,folder in [('LARP_DLSS_PATH','dlss'),('LARP_STREAMLINE_DIR','streamline'),('LARP_FSR_PATH','fsr'),('LARP_XESS_PATH','xess')]:
        env.pop(k,None)
        if (engine.parent/folder).is_dir(): env[k]=str(engine.parent/folder)
    save()
    with log.open('xb') as f:
        proc=subprocess.Popen([str(engine),'run',str(game),'--execute','--console',a.console],cwd=engine.parent,env=env,stdout=f,stderr=subprocess.STDOUT)
        try:
            print('Load your save; waiting for WorldSmith readiness (max 300s).',flush=True)
            wait_for(bridge/'ready',proc,300,bridge/'unavailable')
            for i,s in enumerate(scenes,1):
                print(f'Scene {i}/{len(scenes)}',flush=True); teleport(bridge,proc,s['position'])
                deadline=time.monotonic()+s['settle_seconds']
                while time.monotonic()<deadline:
                    if proc.poll() is not None: raise RuntimeError('Engine exited during stabilization')
                    time.sleep(min(.2,max(0,deadline-time.monotonic())))
                rows=measure.read_window(log,s['measure_seconds'])
                if proc.poll() is not None: raise RuntimeError('Engine exited during measurement')
                report['scenes'].append({'index':i,'scene':s,**measure.summarize(rows),'rows':rows}); save()
            report['status']='completed' if all(s['status']=='ok' for s in report['scenes']) else 'completed_with_missing'
        except (OSError,RuntimeError,ValueError,KeyboardInterrupt) as e:
            report['error']=str(e); print(f'Benchmark stopped: {e}')
        finally:
            (bridge/'cancel').touch(); save()
            print('Close the game normally. Report:',out/'report.json')
    return int(report['status']!='completed')
if __name__=='__main__': sys.exit(main())
