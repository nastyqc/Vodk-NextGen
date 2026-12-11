"""Compare selected windows of periodic frame reports (not individual frames)."""
import argparse,csv,statistics,math,pathlib,json
FIELDS=('fps','frame_ms','cpu_prepare_ms','gpu_ms','copy_ms','copy_back_ms','dropped','pipelines_making')
def read(path,skip,count):
    with path.open(newline='',encoding='utf-8-sig') as f: rows=list(csv.DictReader(f))
    rows=rows[skip:skip+count] if count else rows[skip:]
    if not rows: raise ValueError(f'Empty window: {path}')
    out={}
    for field in FIELDS:
        v=[float(r[field]) for r in rows]
        if not all(math.isfinite(x) and x>=0 for x in v): raise ValueError(f'Invalid {field}: {path}')
        out[field]=statistics.median(v)
    return {'reports':len(rows),'medians':out}
def main():
    p=argparse.ArgumentParser(description=__doc__); p.add_argument('baseline',type=pathlib.Path); p.add_argument('candidate',type=pathlib.Path); p.add_argument('--skip',type=int,default=0); p.add_argument('--count',type=int,default=0); a=p.parse_args()
    if min(a.skip,a.count)<0:p.error('skip/count must be nonnegative')
    try: b=read(a.baseline,a.skip,a.count); c=read(a.candidate,a.skip,a.count)
    except (ValueError,KeyError,OSError) as e:p.error(str(e))
    delta={k:round(100*(c['medians'][k]/v-1),3) if v else None for k,v in b['medians'].items()}
    print(json.dumps({'baseline':b,'candidate':c,'delta_percent':delta,'warning':'Report-window medians, not true frame-level 1% lows. Match scene/settings and disable frame generation for native FPS comparisons.'},indent=2))
if __name__=='__main__':main()
