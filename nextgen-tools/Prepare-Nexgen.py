"""Build, assemble and verify an isolated NEXGEN distribution; stop on failure."""
import argparse, pathlib, subprocess, sys, os, tempfile, shutil
TOOLS=pathlib.Path(__file__).resolve().parent
ROOT=TOOLS.parent

def commands(mode,dest,jobs,lto):
    ps=['powershell.exe','-NoProfile','-File']
    return [[sys.executable,str(TOOLS/'Preflight-Nexgen.py')],
            ps+[str(TOOLS/'Build-Nexgen.ps1'),'-Mode',mode,'-Jobs',str(jobs),'-Lto',lto],
            ps+[str(TOOLS/'Assemble-Nexgen.ps1'),'-Mode',mode,'-Destination',str(dest),'-DownloadRuntimes'],
            [sys.executable,str(TOOLS/'Verify-Nexgen.py'),str(dest)]]

def main():
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument('--mode',choices=['Release','Tracy'],default='Release')
    p.add_argument('--destination',type=pathlib.Path)
    p.add_argument('--jobs',type=int,choices=range(1,13),default=4)
    p.add_argument('--lto',choices=['thin','fat'],default='thin')
    p.add_argument('--plan',action='store_true')
    a=p.parse_args(); dest=(a.destination or ROOT/'nextgen-dist'/a.mode).resolve()
    # Restrict automated assembly to the dedicated V2 distribution directory.
    base=(ROOT/'nextgen-dist').resolve()
    if base not in dest.parents: p.error('Destination must be inside nextgen-dist')
    steps=commands(a.mode,dest,a.jobs,a.lto)
    if a.plan:
        import json
        print(json.dumps(steps,indent=2)); return 0
    if os.name!='nt': p.error('Windows required')
    if dest.exists(): p.error('Destination already exists; choose a new directory')
    dest.parent.mkdir(parents=True, exist_ok=True)
    staging=pathlib.Path(tempfile.mkdtemp(prefix='.nexgen-stage-',dir=dest.parent))
    payload=staging/'payload'
    try:
        for step in commands(a.mode,payload,a.jobs,a.lto):
            rc=subprocess.run(step,cwd=ROOT).returncode
            if rc: return rc
        # Windows rename refuses an existing destination; never overwrite V1 or another build.
        if dest.exists(): p.error('Destination appeared during build; refusing to overwrite')
        payload.rename(dest)
        print(f'Verified distribution: {dest}')
        return 0
    finally:
        shutil.rmtree(staging,ignore_errors=True)
if __name__=='__main__': sys.exit(main())
