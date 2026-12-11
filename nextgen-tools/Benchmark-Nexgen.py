"""NEXGEN benchmark configuration and read-only WorldSmith slot import.
Format compatibility: worldsmith by worldsmithh (GPL-3.0-or-later).
https://git.gtahub.st/WorldSmith/WorldSmithTrainerVI
"""
import json, math, os, pathlib, re, tempfile, sys
ROOT=pathlib.Path(__file__).resolve().parent.parent
BASE=ROOT/'nextgen-benchmark'
DEFAULT={'measure_seconds':30,'settle_seconds':15,'repetitions':1,'max_positions':10,'cutscene_enabled':True,'cutscene_seconds':60,'cutscene_id':'','tracy':True,'weather':'recorded','hour':'recorded','traffic':'normal'}
def save(path,obj):
    path.parent.mkdir(parents=True,exist_ok=True)
    with tempfile.NamedTemporaryFile(mode='w',encoding='utf8',dir=path.parent,delete=False) as f:
        tmp=pathlib.Path(f.name); json.dump(obj,f,indent=2,ensure_ascii=False,allow_nan=False); f.write('\n')
    try: os.replace(tmp,path)
    finally: tmp.unlink(missing_ok=True)
def read(path,default):
    return json.loads(path.read_text(encoding='utf-8-sig')) if path.exists() else default.copy()
def slots(text):
    found={}
    for line in text.splitlines():
        m=re.fullmatch(r'slot(10|[1-9])\s*=\s*(.+)',line.strip())
        if not m: continue
        k=int(m[1]); a=[float(x.strip()) for x in m[2].split(',')]
        if len(a) not in (3,4,5) or not all(math.isfinite(x) for x in a): raise ValueError(f'Slot {k}: valeurs invalides')
        if k in found: raise ValueError(f'Slot {k}: doublon')
        found[k]={'id':f'slot{k}','name':f'Scene {k}','x':a[0],'y':a[1],'z':a[2],'heading':a[3] if len(a)>3 else None,'vehicle':bool(a[4]) if len(a)>4 else None,'camera':None,'weather':None,'hour':None,'traffic':None}
    return [found[k] for k in sorted(found)]
def validate(c):
    for k,lo,hi in [('measure_seconds',1,3600),('settle_seconds',0,3600),('repetitions',1,100),('max_positions',1,10),('cutscene_seconds',1,3600)]:
        if type(c[k]) is not int or not lo<=c[k]<=hi: raise ValueError(f'{k}: {lo}..{hi}')
    for k in ('cutscene_enabled','tracy'):
        if type(c[k]) is not bool: raise ValueError(k)
    for k,allowed in [('weather',('recorded','clear','cloudy','rain','storm')),('traffic',('normal','low','high','off'))]:
        if c[k] not in allowed: raise ValueError(k)
    if c['hour']!='recorded' and not re.fullmatch(r'(?:[01]\d|2[0-3]):[0-5]\d',c['hour']): raise ValueError('Heure HH:MM ou recorded')
    if not isinstance(c['cutscene_id'],str): raise ValueError('cutscene_id')
    return c

def plan(c,points):
    validate(c); points=points[:c['max_positions']]
    if not points: raise ValueError('Aucune position importee')
    scenes=[]
    for rep in range(1,c['repetitions']+1):
        for p in points:
            scenes.append({'repeat':rep,'kind':'position','position':p,'settle_seconds':c['settle_seconds'],'measure_seconds':c['measure_seconds'],'environment':{k:c[k] for k in ('weather','hour','traffic')}})
        if c['cutscene_enabled']: scenes.append({'repeat':rep,'kind':'cutscene','id':c['cutscene_id'] or None,'measure_seconds':c['cutscene_seconds']})
    return {'schema':1,'status':'planned_only','tracy':c['tracy'],'scenes':scenes,'estimated_seconds':sum(s.get('settle_seconds',0)+s['measure_seconds'] for s in scenes),'blockers':['Pont natif WorldSmith non integre; aucune teleportation automatique.','Camera et environnement par position non disponibles dans les slots originaux.']+(['Identifiant et declenchement de cinematique non verifies.'] if c['cutscene_enabled'] else [])}
def prompt(label,default):
    return input(f'{label} [{default}]: ').strip() or str(default)
def configure(c):
    n=c.copy()
    for k,label in [('measure_seconds','Mesure par position (s)'),('settle_seconds','Stabilisation (s)'),('repetitions','Repetitions'),('max_positions','Nombre maximum de positions'),('cutscene_seconds','Duree max cinematique (s)')]: n[k]=int(prompt(label,c[k]))
    for k,label in [('cutscene_enabled','Cinematique (o/n)'),('tracy','Tracy (o/n)')]:
        v=prompt(label,'o' if c[k] else 'n').lower()
        if v not in ('o','n'): raise ValueError('Repondre o ou n')
        n[k]=v=='o'
    for k,label in [('weather','Meteo (recorded/clear/cloudy/rain/storm)'),('hour','Heure (recorded ou HH:MM)'),('traffic','Trafic (normal/low/high/off)'),('cutscene_id','Identifiant cinematique (inconnu: vide)')]: n[k]=prompt(label,c[k])
    return validate(n)
def main():
    config=BASE/'Benchmark-Config.json'; route=BASE/'Benchmark-Positions.json'
    while True:
        print('\nNEXGEN BENCHMARK\n1 Configurer\n2 Importer les positions WorldSmith\n3 Afficher les positions\n4 Exporter le plan (simulation, pas de lancement)\n5 Restaurer les parametres\n6 Mesurer les scenes manuellement (jeu deja lance)\n7 Comparer deux rapports A/B\n8 Analyser les ralentissements\n9 Statistiques par image (CSV externe)\n10 Benchmark autonome (INDISPONIBLE avec le trainer officiel)\n0 Retour')
        try:
            choice=input('Choix: ').strip(); c=validate(read(config,DEFAULT)); r=read(route,{'positions':[]})
            if choice=='0': return 0
            if choice=='1': save(config,configure(c))
            elif choice=='2':
                default=pathlib.Path(os.environ.get('LOCALAPPDATA','.' ))/'worldsmith'/'settings.txt'
                p=pathlib.Path(prompt('Fichier settings.txt WorldSmith',default).strip('"'))
                points=slots(p.read_text(encoding='utf-8-sig'))
                if not points: raise ValueError('Aucun slot enregistre; export refuse')
                if route.exists() and prompt('Remplacer le parcours existant (o/n)','n')!='o': continue
                save(route,{'schema':1,'source':'WorldSmith slots','positions':points}); print(f'{len(points)} positions exportees: {route}')
            elif choice=='3': print(json.dumps(r,indent=2,ensure_ascii=False))
            elif choice=='4':
                p=plan(c,r['positions']); save(BASE/'Benchmark-Plan.json',p); print(json.dumps(p,indent=2,ensure_ascii=False))
            elif choice=='5': save(config,DEFAULT)
            elif choice=='6':
                import subprocess, datetime
                p=plan(c,r['positions']); save(BASE/'Benchmark-Plan.json',p)
                log=pathlib.Path(input('Chemin du play.log actif: ').strip().strip(chr(34)))
                if not log.is_file(): raise ValueError('Log introuvable')
                out=BASE/'runs'/datetime.datetime.now().strftime('%Y%m%d-%H%M%S-%f')
                subprocess.run([sys.executable,str(pathlib.Path(__file__).with_name('Measure-Scenes.py')),str(BASE/'Benchmark-Plan.json'),str(log),str(out)],check=False)
                print(f'Rapport: {out}')
            elif choice=='10':
                import subprocess, datetime
                p=plan(c,r['positions']); save(BASE/'Benchmark-Plan.json',p)
                out=BASE/'runs'/datetime.datetime.now().strftime('%Y%m%d-%H%M%S-%f')
                args=[sys.executable,str(pathlib.Path(__file__).with_name('Auto-Benchmark.py')),'--plan',str(BASE/'Benchmark-Plan.json'),'--output',str(out)]
                for key,label,default in [('engine','Executable moteur',ROOT/'nextgen-dist'/'Release'/'vodka.exe'),('game','Executable jeu',''),('data','Donnees V2',ROOT/'nextgen-data'/'Release'),('cache','Cache V2',ROOT/'nextgen-cache'/'Release'),('console','Console','series-s')]:
                    args += ['--'+key,prompt(label,default).strip(chr(34))]
                subprocess.run(args,check=False)
            elif choice in ('7','8','9'):
                import subprocess, datetime
                mode={'7':'compare','8':'diagnose','9':'frames'}[choice]
                inputs=[input(label+': ').strip().strip(chr(34)) for label in (['Rapport A','Rapport B'] if choice=='7' else ['Rapport JSON' if choice=='8' else 'CSV frame_ms (une ligne par image)'])]
                BASE.mkdir(parents=True,exist_ok=True)
                out=BASE/(mode+'-'+datetime.datetime.now().strftime('%Y%m%d-%H%M%S-%f')+'.json')
                subprocess.run([sys.executable,str(pathlib.Path(__file__).with_name('Analyze-Benchmark.py')),mode,*inputs,str(out)],check=False)
            else: print('Choix invalide')
        except (ValueError,OSError,KeyError,TypeError) as e: print(f'Erreur: {e}')
        except (EOFError,KeyboardInterrupt): return 0
if __name__=='__main__': sys.exit(main())
