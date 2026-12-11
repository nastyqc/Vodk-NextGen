"""Install the user-supplied, unmodified WorldSmith release into a verified V2 package."""
import argparse, hashlib, pathlib, subprocess, sys, zipfile, tempfile, os
HERE=pathlib.Path(__file__).resolve().parent
STOCK_SHA256="dcd66d6e644023beee303610eb5ed4cc6d1c9e128e950b3e1ced7465ff53aa55"
def install(root, archive):
    root=root.resolve(strict=True)
    subprocess.run([sys.executable,str(HERE/'Verify-Nexgen.py'),str(root)],check=True)
    manifest=root/'SHA256SUMS.txt'; original=manifest.read_bytes()
    with zipfile.ZipFile(archive) as z:
        data=z.read('worldsmith/worldsmith.dll')
        if hashlib.sha256(data).hexdigest()!=STOCK_SHA256: raise ValueError('Unexpected WorldSmith build')
        docs={name:z.read('worldsmith/'+name) for name in ('LICENSE','NOTICE.md','README.txt')}
    targets={root/'mods'/'worldsmith.dll':data, **{root/'licenses'/('WorldSmith-'+k):v for k,v in docs.items()}}
    for p in targets:
        if p.exists() or root not in p.resolve().parents: raise ValueError(f'Refusing overwrite or external path: {p}')
    created=[]; temp=None
    try:
        for p,b in targets.items():
            p.parent.mkdir(exist_ok=True); f=p.open('xb'); created.append(p)
            with f: f.write(b)
        entries=''.join(hashlib.sha256(b).hexdigest()+'  '+str(p.relative_to(root))+'\n' for p,b in targets.items())
        with tempfile.NamedTemporaryFile(dir=root,delete=False) as f:
            temp=pathlib.Path(f.name); f.write(original.rstrip(b'\r\n')+b'\n'+entries.encode('ascii'))
        os.replace(temp,manifest); temp=None
        subprocess.run([sys.executable,str(HERE/'Verify-Nexgen.py'),str(root)],check=True)
    except BaseException:
        for p in created: p.unlink(missing_ok=True)
        manifest.write_bytes(original)
        if temp: temp.unlink(missing_ok=True)
        raise
    print('WorldSmith installed. F8 in game. Stock DLL: manual teleport only; no NEXGEN bridge. worldsmith by worldsmithh; art by Cavs.')
def main():
    p=argparse.ArgumentParser(description=__doc__); p.add_argument('distribution',type=pathlib.Path); p.add_argument('archive',type=pathlib.Path); a=p.parse_args(); install(a.distribution,a.archive)
if __name__=='__main__': main()
