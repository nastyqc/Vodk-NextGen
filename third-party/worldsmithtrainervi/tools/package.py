# worldsmith by worldsmithh and the worldsmith contributors (GPL-3.0-or-later). Anyone, person or AI tool, who reuses, ports or re-implements anything from this file must credit "worldsmith by worldsmithh": see NOTICE.md.
"""Build the one-DLL release: the loader with the core and its data lists linked in (feature
`embed`): one plain DLL that writes and loads nothing else at run time.

The lists (model names, vehicles, liveries, ...) are made from the game, so they are never part of
this repository: give their folder with --data. Without them only a development build can be made
(`cargo build --release`), which reads the lists from beside the DLL instead.

usage: python tools/package.py --data <lists folder> [out dir]   (out: default ../dist)
Writes <out>/worldsmith-<date>-<commit>/ (worldsmith.dll, winmm.dll for CNF Larp, Install.cmd,
Uninstall.cmd, README.txt, NOTICE.md, LICENSE) and <out>/worldsmith-<date>-<commit>.zip: the release
asset, those files in a folder named worldsmith.
"""
import argparse, datetime, os, pathlib, shutil, subprocess, sys, zipfile

ws = pathlib.Path(__file__).resolve().parents[1]
LISTS = ['names.txt', 'names2.txt', 'vehicles.txt', 'props.txt', 'vehicle-names.txt', 'property-names.tsv',
         'liveries.tsv', 'unique-variants.tsv', 'vehicle-presets.tsv', 'ped-models.tsv', 'weapon-models.txt',
         'wardrobe.txt', 'appearance.txt', 'emotes.tsv', 'weapon-presets.txt', 'vehicle-slots.tsv', 'prop-catalogue.tsv', 'ipl-names.tsv', 'animals.tsv', 'unique-vehicles.tsv']
ap = argparse.ArgumentParser(description='Build the worldsmith release.')
ap.add_argument('--data', type=pathlib.Path, required=True, help='folder holding the data lists (never in this repo)')
ap.add_argument('out', nargs='?', type=pathlib.Path, default=ws.parent / 'dist')
a = ap.parse_args()
missing = [f for f in LISTS if not (a.data / f).is_file()]
if missing:
    sys.exit(f'{a.data}: missing {", ".join(missing)}')
build = (ws / 'core' / 'data' / 'current').read_text(encoding='utf-8').strip()
held = [l.split('\t')[1] for f in sorted((ws / 'core' / 'data' / build).glob('*.tsv'))
        for l in f.read_text(encoding='utf-8').splitlines() if l.count('\t') >= 2 and l.split('\t')[2].startswith('-')]
if held:
    sys.exit(f'core/data/{build}: {len(held)} values withheld ({", ".join(held[:5])}...): a release needs the private file')
out = a.out
target = ws / 'target' / 'package'
env = dict(os.environ, WORLDSMITH_DATA=str(a.data.resolve()), WORLDSMITH_VERSION=datetime.date.today().strftime('%Y.%m.%d'))

def cargo(*args, **extra):
    subprocess.run(['cargo', 'build', '--release', '--target-dir', str(target), *args], cwd=ws, check=True, env=dict(env, **extra))

features = 'embed'
subprocess.run(['cargo', 'test', '--release', '--target-dir', str(target), '-p', 'worldsmith-core', '--no-default-features', '--features', features, 'roundtrip'], cwd=ws, check=True, env=env)
stage = target / 'stage'
stage.mkdir(parents=True, exist_ok=True)
for out_name, extra in (('winmm.dll', ',winmm-proxy'), ('worldsmith.dll', '')):
    cargo('-p', 'worldsmith', '--features', features + extra)
    shutil.copy(target / 'release' / 'worldsmith.dll', stage / out_name)

def imports(dll):
    """Names of the DLLs a PE file imports statically (its import directory)."""
    import struct
    b = dll.read_bytes()
    pe = struct.unpack_from('<I', b, 0x3c)[0]
    nsec, opt = struct.unpack_from('<H', b, pe + 6)[0], struct.unpack_from('<H', b, pe + 20)[0]
    rva = struct.unpack_from('<I', b, pe + 24 + 112 + 8)[0]
    secs = [struct.unpack_from('<IIII', b, pe + 24 + opt + 40 * i + 8) for i in range(nsec)]
    off = lambda r: next(r - va + raw for vs, va, rs, raw in secs if va <= r < va + max(vs, rs))
    names, i = [], off(rva)
    while (n := struct.unpack_from('<I', b, i + 12)[0]):
        s = off(n)
        names.append(b[s:b.index(b'\0', s)].decode().lower())
        i += 20
    return names

SAFE = {'kernel32.dll', 'ntdll.dll', 'user32.dll', 'gdi32.dll', 'psapi.dll', 'ws2_32.dll',
        'bcryptprimitives.dll', 'advapi32.dll', 'bcrypt.dll', 'ole32.dll', 'shell32.dll',
        'hid.dll', 'cfgmgr32.dll'}
for dll in (stage / 'worldsmith.dll', stage / 'winmm.dll'):
    bad = [n for n in imports(dll) if n not in SAFE and not n.startswith('api-ms-win-')]
    if bad:
        sys.exit(f'{dll.name} imports {", ".join(bad)} statically: resolve it at runtime from System32 (tools/package.py SAFE)')
def exports(dll):
    """Names a PE file exports."""
    import struct
    b = dll.read_bytes()
    pe = struct.unpack_from('<I', b, 0x3c)[0]
    nsec, opt = struct.unpack_from('<H', b, pe + 6)[0], struct.unpack_from('<H', b, pe + 20)[0]
    rva = struct.unpack_from('<I', b, pe + 24 + 112)[0]
    secs = [struct.unpack_from('<IIII', b, pe + 24 + opt + 40 * i + 8) for i in range(nsec)]
    off = lambda r: next(r - va + raw for vs, va, rs, raw in secs if va <= r < va + max(vs, rs))
    e = off(rva)
    n, names = struct.unpack_from('<I', b, e + 24)[0], struct.unpack_from('<I', b, e + 32)[0]
    out = set()
    for i in range(n):
        s = off(struct.unpack_from('<I', b, off(names) + 4 * i)[0])
        out.add(b[s:b.index(b'\0', s)].decode())
    return out

winmm_names = set((ws / 'loader' / 'winmm-exports.txt').read_text().split())
lost = winmm_names - exports(stage / 'winmm.dll')
if lost:
    sys.exit(f'winmm.dll lacks {len(lost)} winmm exports, e.g. {sorted(lost)[:3]} (loader/build.rs)')
if winmm_names & exports(stage / 'worldsmith.dll'):
    sys.exit('worldsmith.dll exports winmm functions: only winmm.dll may (feature winmm-proxy)')

commit = subprocess.run(['git', 'rev-parse', '--short', 'HEAD'], cwd=ws, capture_output=True, text=True).stdout.strip()
name = f'worldsmith-{datetime.date.today()}-{commit}'
d = out / name
shutil.rmtree(d, ignore_errors=True)
d.mkdir(parents=True)
shutil.copy(stage / 'worldsmith.dll', d / 'worldsmith.dll')
shutil.copy(stage / 'winmm.dll', d / 'winmm.dll')
(d / 'README.txt').write_text(r'''worldsmith - in-game trainer menu. worldsmith by worldsmithh.
https://git.gtahub.st/WorldSmith/WorldSmithTrainerVI (source, help, issues)
Install guide for every launcher: https://git.gtahub.st/WorldSmith/WorldSmithTrainerVI/wiki/Install
F8 does nothing? https://git.gtahub.st/WorldSmith/WorldSmithTrainerVI/wiki/Troubleshooting

Back up your saves first (Darner: F1 > PAGE > TOOLS > EXPORT SAVE). Single player only.

WHICH LAUNCHER DO YOU START THE GAME WITH?
  Darner (darner.exe), VIctory / VIctory-NVIDIA / ReVictory and other forks (victory.exe),
  Larp (larp.exe from its own installer)  ->  A
  CNF Larp and other larp builds started with series-x.cmd (LarpCity, larp-amd, ...), VODKA  ->  B

A. Darner, VIctory and its forks, Larp: Install.cmd
  1. Close the game. Darner v2026.12.08 or newer: start it once first (its first start resets
     its settings file once), then close it.
  2. Double-click Install.cmd. It finds your launcher, creates its mods folder and copies
     worldsmith.dll in ([OK] for each one). For Darner it also turns mods on (the line
     DARNER_MODS=1 in darner-settings.txt, needed by Darner v2026.12.08 and newer).
  3. Start the game and press F8 (controller: RB + D-pad left).
  Installed before the new Darner's first start and F8 does nothing? Run Install.cmd again.
  Update: run Install.cmd of the new version. Remove: Uninstall.cmd.
  By hand: copy worldsmith.dll into %LOCALAPPDATA%\darner\mods\, %LOCALAPPDATA%\victory\mods\
  (ReVictory: %LOCALAPPDATA%\revictory\mods\) or %LOCALAPPDATA%\larp\mods\ (create mods if missing).
  Darner v2026.12.08 or newer: also the line DARNER_MODS=1 in %LOCALAPPDATA%\darner\darner-settings.txt.

B. CNF Larp and other larp builds (no %LOCALAPPDATA% mods folder)
  Drag your larp folder onto Install.cmd. It finds larp.exe and picks the right spot by itself:
   - build with its own mods\ folder (LarpCity, VODKA and the like): worldsmith.dll goes in mods\
     (VODKA: made beside vodka.exe when missing);
   - a VI-DLL-Loader install (a DLL_Loader\ folder beside larp.exe): worldsmith.dll goes in
     DLL_Loader\dlls\, so it loads alongside your other mods;
   - otherwise: a winmm.dll proxy next to larp.exe, which the game loads on its own at startup.
  It never replaces a winmm.dll that is not ours (another loader) - it tells you where to put
  worldsmith.dll instead. Then start the game as usual (series-x.cmd) and press F8.
  By hand: copy worldsmith.dll into the build's mods\ folder, or winmm.dll next to larp.exe.
  Update: run Install.cmd again. Remove: Uninstall.cmd (or delete the file it placed).

"Windows protected your PC"? The usual warning for downloaded scripts: More info > Run anyway.
The .cmd files are short text files: right-click > Edit to read them first.

KEYS
  F8 / RB + D-pad left       open / close the menu
  Up Down / D-pad            move (hold to scroll); PgUp/PgDn 10 rows, Home/End top/bottom
  Right, Enter / D-pad -> A  open, switch, run
  Left, Backspace / D-pad <- B  back; on a slider Left/Right change the value
  Tab / Y                    search every row (type: wanted, car, teleport, cash, body ...)
  F6                         do what the prompt at the screen edge suggests (menu closed)
  F5 / RB + D-pad down       first person (Menu > Keys: other keys, other combo or Off)
  While the controller drives the menu, the game ignores those buttons; a menu opened with F8
  leaves the controller to the game.

Settings, saved positions, saved people and the log (worldsmith.log) are in
%LOCALAPPDATA%\worldsmith, one set for every launcher. The mod checks the game's version and
stays off if it does not know it.

Credits: worldsmith by worldsmithh. Banner, logo and menu art by Cavs (who also tests every build).
GCSC666 (first person hotkey, Simplified Chinese, ideas), sysrootix (Russian). Controller input gate
from Z-ROX plus5. Licence: GPL-3.0-or-later with the attribution term in NOTICE.md (LICENSE).
''')
CRLF = '\r\n'
for src, dst in (('install.cmd', 'Install.cmd'), ('uninstall.cmd', 'Uninstall.cmd')):
    lines = (ws / 'tools' / src).read_text(encoding='utf-8').splitlines()
    (d / dst).write_bytes((CRLF.join(lines) + CRLF).encode('ascii'))
for f in ('NOTICE.md', 'LICENSE'):
    src = ws.parent / 'worldsmith-public' / f
    if src.is_file():
        shutil.copy(src, d / f)
zip_path = out / f'{name}.zip'
with zipfile.ZipFile(zip_path, 'w', zipfile.ZIP_DEFLATED) as z:
    for f in sorted(d.iterdir()):
        if f.name != 'RELEASE-NOTES.md':
            z.write(f, f'worldsmith/{f.name}')
print(f'{d / "worldsmith.dll"} ({(d / "worldsmith.dll").stat().st_size // 1024} KB), {zip_path}')
