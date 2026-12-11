"""Read-only prerequisite checks; never installs dependencies."""
import json, os, pathlib, shutil, sys, subprocess
ROOT=pathlib.Path(__file__).resolve().parent.parent

def find_dxc():
    configured=os.environ.get('DXC')
    if configured:
        return shutil.which(configured)
    kits=pathlib.Path(os.environ.get('ProgramFiles(x86)',r'C:\Program Files (x86)'))/'Windows Kits'/'10'/'bin'
    for base,rel in [(kits,'x64/dxc.exe'),(pathlib.Path(r'C:\VulkanSDK'),'Bin/dxc.exe')]:
        try:
            versions=[p for p in base.iterdir() if p.is_dir() and all(x.isdigit() for x in p.name.split('.'))]
            for v in sorted(versions,key=lambda p:tuple(map(int,p.name.split('.'))),reverse=True):
                if (v/rel).is_file(): return str(v/rel)
        except OSError: pass
    return shutil.which('dxc.exe')

def checks():
    files=['Cargo.toml','Cargo.lock','rust-toolchain.toml','scripts/get-runtimes.ps1']
    tools=['Build-Nexgen.ps1','Assemble-Nexgen.ps1','Run-Nexgen.py','Verify-Nexgen.py','Collect-Nexgen.ps1','Capture-NexgenTracy.ps1','Extract-FrameReports.py','Compare-FrameReports.py','Menu-Nexgen.py','Prepare-Nexgen.py']
    missing=[p for p in files+['nextgen-tools/'+t for t in tools] if not (ROOT/p).is_file()]
    commands={n:shutil.which(n) for n in ['cargo','rustup','powershell.exe','nvidia-smi']}
    commands['dxc']=find_dxc() if os.name=='nt' else None
    return {'windows':os.name=='nt','python':sys.version.split()[0],'python_ok':sys.version_info>=(3,11),'missing_files':missing,'commands':commands,'free_disk_gib':round(shutil.disk_usage(ROOT).free/2**30,2),'note':'MSVC, Windows SDK, pinned Rust toolchain and runtime compatibility require actual Windows build. NVIDIA-SMI is optional for diagnostics.'}
def main():
    c=checks(); print(json.dumps(c,indent=2)); return int(not c['windows'] or not c['python_ok'] or bool(c['missing_files']) or any(not c['commands'][n] for n in ['cargo','rustup','powershell.exe','dxc']))
if __name__=='__main__': sys.exit(main())
