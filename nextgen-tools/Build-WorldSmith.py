"""Build the supplied trainer only if the upstream private game data is present."""
import pathlib, subprocess, sys, os
root=pathlib.Path(__file__).resolve().parent.parent/'third-party'/'worldsmithtrainervi'
if os.name!='nt': sys.exit('Windows required')
current=(root/'core/data/current').read_text().strip()
private=root/'core/data'/current/'private.tsv'
missing=[line for line in private.read_text().splitlines() if not line.startswith('#') and len(line.split('\t'))>=3 and line.split('\t')[2].startswith('-')]
if missing: sys.exit(f'BLOCKED: {len(missing)} withheld values in WorldSmith upstream source. Request a complete authorized source build; do not use guessed offsets.')
if not os.environ.get('WORLDSMITH_DATA'): sys.exit('Set WORLDSMITH_DATA to the authorized trainer data directory for embedded build.')
subprocess.run(['cargo','build','--locked','--release','-p','worldsmith','--features','embed','--target','x86_64-pc-windows-msvc'],cwd=root,check=True)
print('Built trainer; integrate into isolated distribution and regenerate manifest through trusted assembly before testing.')
