"""Read-only verification of a NEXGEN engine package against its local manifest."""
import argparse, hashlib, json, pathlib, re, sys

def verify(root):
    root=root.resolve(strict=True)
    seen=set(); errors=[]
    manifest=root/'SHA256SUMS.txt'
    for i,line in enumerate(manifest.read_text(encoding='utf-8-sig').splitlines(),1):
        m=re.fullmatch(r'([a-fA-F0-9]{64})  (.+)',line)
        if not m: errors.append(f'invalid manifest line {i}'); continue
        digest,raw=m.groups(); rel=pathlib.PureWindowsPath(raw)
        if rel.drive or rel.root or '..' in rel.parts or ':' in raw or not rel.parts:
            errors.append(f'unsafe path line {i}'); continue
        key='/'.join(rel.parts).casefold()
        if key in seen or key=='sha256sums.txt': errors.append(f'duplicate/self entry: {raw}'); continue
        seen.add(key)
        p=root.joinpath(*rel.parts)
        try:
            p=p.resolve(strict=True)
            if root not in p.parents or not p.is_file(): raise ValueError('not a contained regular file')
            with p.open('rb') as f: actual=hashlib.file_digest(f,'sha256').hexdigest()
            if actual!=digest.lower(): errors.append(f'hash mismatch: {raw}')
        except (OSError,ValueError) as e: errors.append(f'{raw}: {e}')
    required=['vodka.exe','d3d12/d3d12core.dll','sdl3.dll']
    for key in required:
        if key not in seen: errors.append(f'not in manifest: {key}')
    if not any(k.startswith('shader-replace/') and k.endswith('.dxil') for k in seen): errors.append('no compiled replacement shader in manifest')
    optional=[k for k in ('dlss/nvngx_dlss.dll','streamline/sl.interposer.dll','fsr/amd_fidelityfx_loader_dx12.dll') if k not in seen]
    extras=[str(p.relative_to(root)) for p in root.rglob('*') if p.is_file() and p.relative_to(root).as_posix().casefold() not in seen|{'sha256sums.txt'}]
    for extra in extras:
        if pathlib.Path(extra).suffix.lower() in {'.dll','.exe','.dxil','.views','.interface'}:
            errors.append(f'unlisted executable or shader: {extra}')
    return {'listed_files':len(seen),'errors':errors,'optional_runtimes_unlisted':optional,'unlisted_files':extras,'note':'Local manifest checks integrity, not publisher authenticity or freshness. Unlisted files are not verified.'}

def main():
    p=argparse.ArgumentParser(description=__doc__); p.add_argument('package',type=pathlib.Path); a=p.parse_args()
    try: result=verify(a.package)
    except (OSError,ValueError) as e: p.error(str(e))
    print(json.dumps(result,indent=2)); return int(bool(result['errors']))
if __name__=='__main__': sys.exit(main())
