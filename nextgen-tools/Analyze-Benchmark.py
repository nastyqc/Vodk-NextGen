"""Compare matching manual benchmark runs and analyze explicitly supplied frame times."""
import argparse, csv, json, math, pathlib, statistics

def frame_stats(values):
    if not values or any(not math.isfinite(x) or x<=0 for x in values):
        raise ValueError('Frame times must be finite positive milliseconds')
    slow=sorted(values,reverse=True); n=len(slow)
    out={'frames':n,'fps_mean':1000/statistics.mean(slow),'frame_ms_mean':statistics.mean(slow),'frame_ms_max':slow[0],'over_33_3_ms':sum(x>1000/30 for x in slow),'over_50_ms':sum(x>50 for x in slow)}
    for fraction,label in ((.01,'1pct_low'),(.001,'0_1pct_low')):
        out[label]=1000/statistics.mean(slow[:math.ceil(n*fraction)]) if n>=math.ceil(1/fraction) else None
    return out

def hints(s):
    if s.get('status')!='ok': return ['No valid measurement']
    out=[]
    if s.get('pipelines_making_mean',0)>0: out.append('Pipeline compilation active; compare a warm-cache run')
    if s.get('dropped_mean',0)>0: out.append('Dropped draws: check visual correctness')
    frame=s.get('frame_ms_mean',0)
    if frame>0:
        for k,label in [('gpu_ms_mean','GPU work'),('cpu_prepare_ms_mean','CPU preparation'),('copy_ms_mean','Upload copies'),('copy_back_ms_mean','Readback copies')]:
            if s.get(k,0)>=frame*.5: out.append(label+' >= 50% of reported frame time; investigate with Tracy')
    return out or ['No threshold triggered; not a proof of absence of bottlenecks']

def compare(a,b):
    if not a.get('plan_sha256') or a['plan_sha256']!=b.get('plan_sha256'): raise ValueError('Different or missing plan hashes')
    def index(r):
        items=r['scenes']; d={s['index']:s for s in items}
        if len(d)!=len(items): raise ValueError('Duplicate scene index')
        return d
    aa,bb=index(a),index(b); out=[]
    for i in sorted(aa.keys()|bb.keys()):
        x,y=aa.get(i,{}),bb.get(i,{})
        row={'index':i,'baseline_status':x.get('status'),'candidate_status':y.get('status')}
        if x.get('status')==y.get('status')=='ok':
            if x.get('scene')!=y.get('scene'): raise ValueError('Scene mismatch')
            row['metrics']={}
            for k in ('periodic_fps_mean','frame_ms_mean','cpu_prepare_ms_mean','gpu_ms_mean','copy_ms_mean','copy_back_ms_mean'):
                v,w=x.get(k),y.get(k)
                if isinstance(v,(int,float)) and isinstance(w,(int,float)) and math.isfinite(v) and math.isfinite(w): row['metrics'][k]={'baseline':v,'candidate':w,'delta_pct':100*(w-v)/v if v else None}
        out.append(row)
    return {'plan_sha256':a['plan_sha256'],'baseline_status':a.get('status'),'candidate_status':b.get('status'),'scenes':out,'note':'Periodic samples only; identical plan does not guarantee identical actual camera/environment. Positive FPS delta is better; negative time delta is better.'}

def main():
    p=argparse.ArgumentParser(description=__doc__); sub=p.add_subparsers(dest='mode',required=True)
    for name,n in [('compare',2),('diagnose',1),('frames',1)]:
        q=sub.add_parser(name); q.add_argument('inputs',nargs=n,type=pathlib.Path); q.add_argument('output',type=pathlib.Path)
    a=p.parse_args()
    if a.mode=='frames':
        with a.inputs[0].open(encoding='utf-8-sig',newline='') as f: result=frame_stats([float(r['frame_ms']) for r in csv.DictReader(f)])
    else:
        docs=[json.loads(f.read_text(encoding='utf-8-sig')) for f in a.inputs]
        result=compare(*docs) if a.mode=='compare' else {'scenes':[{'index':s['index'],'hints':hints(s)} for s in docs[0]['scenes']],'note':'Heuristic only; GPU and CPU intervals may overlap. No hardware utilization measured.'}
    with a.output.open('x',encoding='utf8') as f: json.dump(result,f,indent=2,allow_nan=False)
    print(a.output)
if __name__=='__main__': main()
