"""Progressive benchmark telemetry; optional psutil, NVIDIA driver CLI."""
import csv, datetime, html, json, pathlib, shutil, statistics, subprocess, threading, time, os

def stamp(): return datetime.datetime.now(datetime.timezone.utc).isoformat()
def atomic(path,text):
    tmp=path.with_suffix(path.suffix+'.tmp'); tmp.write_text(text,encoding='utf8'); tmp.replace(path)
def append(path,row,fields=None):
    fields=fields or list(row)
    with path.open('a',newline='',encoding='utf8') as f:
        w=csv.DictWriter(f,fieldnames=fields,extrasaction='ignore')
        if f.tell()==0:w.writeheader()
        w.writerow(row); f.flush(); os.fsync(f.fileno())

class Telemetry:
    fields='utc slot phase gpu_index gpu_percent vram_used_mib vram_total_mib gpu_temp_c gpu_power_w gpu_clock_mhz gpu_memory_clock_mhz cpu_total_percent cpu_cores_json process_cpu_percent process_rss_mib ram_used_mib ram_available_mib disk_read_bytes_per_s disk_write_bytes_per_s process_read_bytes_per_s process_write_bytes_per_s'.split()
    def __init__(self,out,pid):
        self.out=out; self.pid=pid; self.context=(0,'initializing'); self.done=threading.Event(); self.errors=set(); self.nv=shutil.which('nvidia-smi'); self.ps=None; self.proc=None
        if not self.nv:self.errors.add('nvidia-smi unavailable')
        try:
            import psutil
            self.ps=psutil; self.proc=psutil.Process(pid); self.proc.cpu_percent(); psutil.cpu_percent(percpu=True)
        except Exception as e:self.errors.add('psutil unavailable: '+str(e))
        self.thread=threading.Thread(target=self.loop,daemon=True); self.thread.start()
    def phase(self,slot,phase):self.context=(slot,phase); append(self.out/'events.csv',dict(utc=stamp(),slot=slot,phase=phase))
    def loop(self):
        previous={}; last=time.monotonic()
        while not self.done.is_set():
            start=time.monotonic(); slot,phase=self.context; row=dict(utc=stamp(),slot=slot,phase=phase); dt=start-last
            if self.ps:
                try:
                    cores=self.ps.cpu_percent(percpu=True); vm=self.ps.virtual_memory(); row.update(cpu_total_percent=statistics.mean(cores),cpu_cores_json=json.dumps(cores),ram_used_mib=round((vm.total-vm.available)/1048576,2),ram_available_mib=round(vm.available/1048576,2))
                    if self.proc:row.update(process_cpu_percent=self.proc.cpu_percent(),process_rss_mib=round(self.proc.memory_info().rss/1048576,2))
                    for prefix,obj in [('disk',self.ps.disk_io_counters()),('process',self.proc.io_counters() if self.proc else None)]:
                        if obj:
                            for direction in ('read','write'):
                                key=prefix+'_'+direction+'_bytes_per_s'; val=getattr(obj,direction+'_bytes'); old=previous.get(key); previous[key]=val
                                if old is not None and dt>0:row[key]=max(0,(val-old)/dt)
                except Exception as e:self.errors.add(str(e))
            last=start; gpu=[]
            if self.nv:
                try:
                    result=subprocess.run([self.nv,'--query-gpu=index,utilization.gpu,memory.used,memory.total,temperature.gpu,power.draw,clocks.gr,clocks.mem','--format=csv,noheader,nounits'],capture_output=True,text=True,timeout=3,creationflags=getattr(subprocess,'CREATE_NO_WINDOW',0),check=True)
                    for vals in csv.reader(result.stdout.splitlines()):
                        if len(vals)==8:gpu.append(dict(zip(self.fields[3:11],[v.strip() for v in vals])))
                except Exception as e:self.errors.add('NVIDIA: '+str(e))
            for g in gpu or [{}]:append(self.out/'hardware.csv',{**row,**g},self.fields)
            self.done.wait(max(0,1-(time.monotonic()-start)))
    def close(self):self.done.set(); self.thread.join(5); atomic(self.out/'telemetry-status.json',json.dumps({'issues':sorted(self.errors),'note':'GPU VRAM is device-wide, not process-specific. CPU process percent may exceed 100 on multicore. Actual sample intervals vary.'},indent=2))

def report_html(out,report):
    hw=[]
    if (out/'hardware.csv').exists():
        with (out/'hardware.csv').open(encoding='utf8') as f:hw=list(csv.DictReader(f))
    rows=[]
    for s in report['scenes']:
        subset=[r for r in hw if r['slot']==str(s['slot']) and r['phase']=='measure']
        def peak(k):
            vals=[]
            for r in subset:
                try:vals.append(float(r[k]))
                except (ValueError,KeyError,TypeError):pass
            return round(max(vals),2) if vals else None
        s['vram_peak_mib']=peak('vram_used_mib'); s['ram_peak_mib']=peak('ram_used_mib'); s['gpu_peak_percent']=peak('gpu_percent')
        vals=[s.get(k) for k in ('slot','status','periodic_fps_mean','periodic_fps_min','periodic_fps_max','frame_ms_mean','vram_peak_mib','ram_peak_mib','gpu_peak_percent')]
        rows.append('<tr>'+''.join('<td>'+html.escape(str(round(v,2) if isinstance(v,float) else v if v is not None else 'N/D'))+'</td>' for v in vals)+'</tr>')
    atomic(out/'report.html','<!doctype html><meta charset="utf-8"><title>Vodk NextGen benchmark</title><style>body{background:#111827;color:#e5e7eb;font:16px Arial;padding:30px}table{border-collapse:collapse}td,th{padding:12px;border:1px solid #374151}th{color:#6ee7b7}</style><h1>Vodk NextGen — Benchmark</h1><p>Status: '+html.escape(report['status'])+'</p><p>'+html.escape(report.get('error',''))+'</p><p>Fermeture du jeu: '+html.escape(report.get('shutdown',{}).get('status','non demandee'))+'</p><table><tr>'+''.join('<th>'+x+'</th>' for x in ['Slot','Etat','FPS moy.','FPS min.','FPS max.','ms moy.','VRAM max MiB','RAM max MiB','GPU max %'])+'</tr>'+''.join(rows)+'</table><p>FPS periodiques, pas de 1% low ni 0.1% low. VRAM globale par GPU. Valeurs manquantes: N/D. Voir hardware.csv, frame-reports.csv et FG-events.csv.</p>')
