"""NEXGEN V2 interactive Windows console; no changes to V1 or game files."""
import pathlib, subprocess, sys, os, datetime, uuid
TOOLS=pathlib.Path(__file__).resolve().parent
ROOT=TOOLS.parent

def py(name,*args): return [sys.executable,str(TOOLS/name),*map(str,args)]
def ps(name,*args): return ['powershell.exe','-NoProfile','-File',str(TOOLS/name),*map(str,args)]
def ask(label,default=None):
    value=input(label+(f' [{default}]' if default is not None else '')+': ').strip().strip('"')
    if not value and default is None: raise ValueError('Valeur obligatoire')
    return value or str(default)
def run(cmd):
    result=subprocess.run(cmd,cwd=ROOT)
    print(f'Code de sortie: {result.returncode}')
    return result.returncode

def command(choice):
    if choice=='1': return ps('Build-Nexgen.ps1','-Mode','Release')
    if choice=='2': return ps('Build-Nexgen.ps1','-Mode','Tracy')
    if choice in ('3','4'):
        mode='Release' if choice=='3' else 'Tracy'
        dest=ask('Nouveau dossier de distribution',ROOT/'nextgen-dist'/mode)
        args=ps('Assemble-Nexgen.ps1','-Mode',mode,'-Destination',dest)
        if ask('Telecharger les runtimes officiels (o/n)','o').lower()=='o': args.append('-DownloadRuntimes')
        return args
    if choice=='5': return py('Verify-Nexgen.py',ask('Dossier de distribution',ROOT/'nextgen-dist'/'Release'))
    if choice in ('6','7','14'):
        mode='Tracy' if choice=='7' else 'Release'
        engine=ask('Executable moteur',ROOT/'nextgen-dist'/mode/'vodka.exe')
        game=ask('Chemin executable original du jeu',ROOT.parent/'gt6'/'game_scarlett_master.exe')
        data=pathlib.Path(ask('Dossier donnees V2',ROOT.parent/'V2-DATA'/mode)).resolve()
        cache=pathlib.Path(ask('Dossier cache V2',ROOT.parent/'V2-CACHE'/mode)).resolve()
        game_dir=pathlib.Path(game).resolve().parent
        if not pathlib.Path(game).is_file(): raise ValueError('Executable du jeu introuvable')
        if any(p==game_dir or game_dir in p.parents for p in (data,cache)): raise ValueError('Donnees hors du jeu obligatoires')
        if data==cache or data in cache.parents or cache in data.parents: raise ValueError('Dossiers distincts obligatoires')
        console=ask('Console (series-s/series-x)','series-s')
        seconds=int(ask('Duree collecte materielle en secondes','120'))
        if console not in ('series-s','series-x') or not 1<=seconds<=3600: raise ValueError('Parametres invalides')
        if any(p==ROOT or ROOT in p.parents for p in (data,cache)): raise ValueError('Donnees et cache hors du dossier source obligatoires')
        resolution=ask('Resolution (1280x720 / 1664x936 / 1920x1080 / 2560x1440 / 3840x2160)','1920x1080').lower()
        display=ask('Affichage (borderless/windowed)','borderless').lower()
        upscaler=ask('Upscaler (dlss/fsr/xess/off)','dlss').lower()
        scale=ask('Mode (quality/balanced/performance/ultra performance/ultra quality/native)','performance').lower()
        fg='off'; generator='fsr'
        if choice=='14':
            fg=ask('Frame Generation (off/2x)','off').lower()
            if fg not in ('off','2x'): raise ValueError('RTX 3060 Ti: choisir off ou 2x')
            if fg!='off':
                generator=ask('Generateur (fsr/xess)','fsr').lower()
                if generator not in ('fsr','xess'): raise ValueError('Choisir fsr ou xess')
        out=ROOT/'nextgen-captures' /(datetime.datetime.now().strftime('%Y%m%d-%H%M%S')+'-'+uuid.uuid4().hex[:8])
        args=py('Run-Nexgen.py','--engine',engine,'--game',game,'--data',data,'--cache',cache,'--output',out,'--console',console,'--seconds',seconds,'--resolution',resolution,'--display',display,'--upscaler',upscaler,'--scale',scale,'--fg',fg,'--generator',generator)
        if choice=='7': args+=['--capture',ask('Executable tracy-capture.exe compatible')]
        data.mkdir(parents=True,exist_ok=True); cache.mkdir(parents=True,exist_ok=True)
        return args
    if choice=='8': return py('Compare-FrameReports.py',ask('CSV reference'),ask('CSV candidat'))
    if choice=='9': return py('Preflight-Nexgen.py')
    if choice=='10': return py('Prepare-Nexgen.py','--mode','Release')
    if choice=='11': return py('Prepare-Nexgen.py','--mode','Tracy')
    if choice=='13': return py('Install-WorldSmith.py',ask('Dossier distribution',ROOT/'nextgen-dist'/'Release'),ask('Archive WorldSmith fac95df',ROOT/'vendor'/'worldsmith-2026-12-10-fac95df.zip'))
    if choice=='12': return py('Benchmark-Nexgen.py')
    raise ValueError('Choix inconnu')

def main():
    if os.name!='nt': print('Windows requis'); return 1
    if sys.argv[1:]==['--play']:
        try: return run(command('14'))
        except (ValueError,OSError) as e: print(f'Erreur: {e}'); return 1
        except (EOFError,KeyboardInterrupt): return 1
    while True:
        print('\nNEXGEN V2 — VODKA 0.5.2\n1 Compilation Release\n2 Compilation Tracy\n3 Assemblage Release\n4 Assemblage Tracy\n5 Verification distribution\n6 Diagnostic FPS natifs\n7 Diagnostic + Tracy\n8 Comparer rapports\n9 Preflight\n10 Preparation complete Release\n11 Preparation complete Tracy\n12 NEXGEN Benchmark\n13 Installer WorldSmith officiel\n14 Jouer - resolution et Frame Generation\n0 Quitter')
        try:
            choice=input('Choix: ').strip()
            if choice=='0': return 0
            run(command(choice))
        except (ValueError,OSError) as e: print(f'Erreur: {e}')
        except (EOFError,KeyboardInterrupt): return 0
if __name__=='__main__': sys.exit(main())
