"""Run a local assembled engine, collect hardware and logs; optional Tracy capture."""
import argparse, hashlib, json, os, pathlib, subprocess, sys, datetime

def sha(p):
    with p.open('rb') as f: return hashlib.file_digest(f,'sha256').hexdigest()

def main():
    p=argparse.ArgumentParser(description=__doc__)
    for name in ('engine','game','data','cache','output'): p.add_argument('--'+name,type=pathlib.Path,required=True)
    p.add_argument('--console',choices=['series-s','series-x'],default='series-s')
    p.add_argument('--seconds',type=int,default=120)
    p.add_argument('--capture',type=pathlib.Path,help='Trusted matching tracy-capture.exe; use only with Tracy build')
    p.add_argument('--resolution',choices=['1280x720','1664x936','1920x1080','2560x1440','3840x2160'],default='1920x1080')
    p.add_argument('--display',choices=['borderless','windowed'],default='borderless')
    p.add_argument('--upscaler',choices=['dlss','fsr','xess','off'],default='dlss')
    p.add_argument('--scale',choices=['quality','balanced','performance','ultra performance','ultra quality','native'],default='performance')
    p.add_argument('--fg',choices=['off','2x','3x','4x'],default='off')
    p.add_argument('--generator',choices=['fsr','xess','dlss'],default='fsr')
    a=p.parse_args()
    if a.fg!='off' and (a.upscaler=='off' or (a.generator=='fsr' and a.fg!='2x')): p.error('Incompatible frame generation settings')
    if os.name!='nt': p.error('Windows required')
    if not 1<=a.seconds<=3600: p.error('seconds must be 1..3600')
    engine,game,data,cache,out=[getattr(a,k).resolve() for k in ('engine','game','data','cache','output')]
    if not engine.is_file() or engine.name.lower()!='vodka.exe' or not game.is_file(): p.error('Select engine and game executable files')
    if not data.is_dir() or not cache.is_dir() or data==cache or data in cache.parents or cache in data.parents: p.error('Select existing separate data/cache directories')
    if any(x==game.parent or game.parent in x.parents for x in (data,cache,out)): p.error('Keep diagnostics and data/cache outside the game folder')
    if a.capture and (not a.capture.is_file() or a.capture.name.lower()!='tracy-capture.exe'): p.error('Invalid Tracy capture executable')
    tools=pathlib.Path(__file__).resolve().parent
    if subprocess.run([sys.executable,str(tools/'Verify-Nexgen.py'),str(engine.parent)]).returncode:
        p.error('Engine distribution failed manifest verification')
    out.mkdir(parents=True,exist_ok=False)
    env=os.environ.copy(); env.update(LARP_DATA_DIR=str(data),LARP_CACHE_DIR=str(cache),LARP_FRAME_GENERATION=a.fg,LARP_FRAME_GENERATOR=a.generator,LARP_RESOLUTION=a.resolution,LARP_DISPLAY_MODE=a.display,LARP_UPSCALER=a.upscaler,LARP_UPSCALER_SCALE=a.scale,LARP_LOG='info')
    for key,folder in [('LARP_DLSS_PATH','dlss'),('LARP_STREAMLINE_DIR','streamline'),('LARP_FSR_PATH','fsr'),('LARP_XESS_PATH','xess')]:
        env.pop(key,None)
        if (engine.parent/folder).is_dir(): env[key]=str(engine.parent/folder)
    cmd=[str(engine),'run',str(game),'--execute','--console',a.console]
    meta={'engine_sha256':sha(engine),'command':cmd,'environment':{k:v for k,v in env.items() if k in {'LARP_DATA_DIR','LARP_CACHE_DIR','LARP_FRAME_GENERATION','LARP_FRAME_GENERATOR','LARP_RESOLUTION','LARP_DISPLAY_MODE','LARP_UPSCALER','LARP_UPSCALER_SCALE','LARP_LOG','LARP_DLSS_PATH','LARP_STREAMLINE_DIR','LARP_FSR_PATH','LARP_XESS_PATH'}},'start_utc':datetime.datetime.now(datetime.timezone.utc).isoformat(),'capture_requested':bool(a.capture)}
    (out/'run.json').write_text(json.dumps(meta,indent=2),encoding='utf8')
    with (out/'play.log').open('xb') as log, (out/'collector.log').open('xb') as clog, (out/'tracy.log').open('xb') as tlog:
        gameproc=subprocess.Popen(cmd,cwd=engine.parent,env=env,stdout=log,stderr=subprocess.STDOUT)
        collector=trace=None
        try:
            collector=subprocess.Popen(['powershell.exe','-NoProfile','-File',str(tools/'Collect-Nexgen.ps1'),'-ProcessId',str(gameproc.pid),'-Seconds',str(a.seconds),'-OutputRoot',str(out/'hardware')],stdout=clog,stderr=subprocess.STDOUT)
            if a.capture:
                trace=subprocess.Popen([str(a.capture.resolve()),'-a','127.0.0.1','-p','8086','-o',str(out/'capture.tracy')],stdout=tlog,stderr=subprocess.STDOUT)
            print('Close the game normally to finish the session.',flush=True)
            meta['engine_exit']=gameproc.wait()
        finally:
            for label,proc in [('collector',collector),('tracy',trace)]:
                if proc:
                    try: meta[label+'_exit']=proc.wait(timeout=30)
                    except subprocess.TimeoutExpired: meta[label+'_status']='still running; not terminated to avoid losing data'
            (out/'run.json').write_text(json.dumps(meta,indent=2),encoding='utf8')
    result=subprocess.run([sys.executable,str(tools/'Extract-FrameReports.py'),str(out/'play.log'),str(out/'frames.csv')])
    meta['extract_exit']=result.returncode
    (out/'run.json').write_text(json.dumps(meta,indent=2),encoding='utf8')
    return int(meta.get('engine_exit',1)!=0 or result.returncode!=0 or meta.get('collector_exit',1)!=0 or (a.capture and meta.get('tracy_exit',1)!=0))
if __name__=='__main__': sys.exit(main())
