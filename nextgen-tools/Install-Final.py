"""Prepare isolated Release and install the supplied stock trainer. Windows only."""
import os, pathlib, subprocess, sys, hashlib
ROOT=pathlib.Path(__file__).resolve().parent.parent
TOOLS=ROOT/'nextgen-tools'
DEST=ROOT/'nextgen-dist'/'Release'
ARCHIVE=ROOT/'vendor'/'worldsmith-2026-12-10-fac95df.zip'
EXPECTED="dcd66d6e644023beee303610eb5ed4cc6d1c9e128e950b3e1ced7465ff53aa55"
def run(name,*args):
    subprocess.run([sys.executable,str(TOOLS/name),*map(str,args)],cwd=ROOT,check=True)
def main():
    if os.name!='nt' or sys.version_info<(3,11): raise RuntimeError('Windows et Python 3.11+ requis')
    if not DEST.exists(): run('Prepare-Nexgen.py','--mode','Release')
    run('Verify-Nexgen.py',DEST)
    dll=DEST/'mods'/'worldsmith.dll'
    if dll.exists():
        if hashlib.sha256(dll.read_bytes()).hexdigest()!=EXPECTED: raise RuntimeError('Trainer different: aucun ecrasement')
    else: run('Install-WorldSmith.py',DEST,ARCHIVE)
    run('Verify-Nexgen.py',DEST)
    print('Release assemblee. Ouvrir NEXGEN-V2.cmd. Trainer officiel: F8, benchmark manuel uniquement.')
if __name__=='__main__':
    try: main()
    except (OSError,RuntimeError,subprocess.CalledProcessError) as e:
        print(f'Echec installation: {e}',file=sys.stderr); sys.exit(1)
