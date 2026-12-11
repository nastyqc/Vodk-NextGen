"""Vodk-NextGen keyboard benchmark; maintained by Nasty. worldsmith by worldsmithh and contributors."""
import sys, argparse, ctypes as C, ctypes.wintypes as W, pathlib, os, time, json, csv, datetime, shutil, importlib.util, re, math, html
from BenchmarkTelemetry import Telemetry, append, stamp, atomic, report_html
ROOT=pathlib.Path(__file__).resolve().parent.parent
TOOLS=pathlib.Path(__file__).resolve().parent

def load(name, path):
    spec=importlib.util.spec_from_file_location(name,path); m=importlib.util.module_from_spec(spec); spec.loader.exec_module(m); return m

def main():
    ap=argparse.ArgumentParser(); ap.add_argument('--full',action='store_true'); ap.add_argument('--log',type=pathlib.Path); ap.add_argument('--auto',action='store_true'); ap.add_argument('--pid',type=int); ap.add_argument('--ws-start',type=float,default=0); a=ap.parse_args()
    if os.name!='nt': raise SystemExit('Windows required')
    measure=load('measure',TOOLS/'Measure-Scenes.py')
    u=C.windll.user32; k=C.windll.kernel32
    u.GetForegroundWindow.restype=W.HWND
    u.GetWindowThreadProcessId.argtypes=[W.HWND,C.POINTER(W.DWORD)]
    k.OpenProcess.argtypes=[W.DWORD,W.BOOL,W.DWORD]; k.OpenProcess.restype=W.HANDLE
    k.QueryFullProcessImageNameW.argtypes=[W.HANDLE,W.DWORD,W.LPWSTR,C.POINTER(W.DWORD)]
    k.CloseHandle.argtypes=[W.HANDLE]
    def foreground():
        pid=W.DWORD(); u.GetWindowThreadProcessId(u.GetForegroundWindow(),C.byref(pid)); return pid.value
    def image(pid):
        h=k.OpenProcess(0x1000,False,pid)
        if not h:return ''
        try:
            b=C.create_unicode_buffer(32768); n=W.DWORD(len(b)); return b.value if k.QueryFullProcessImageNameW(h,0,b,C.byref(n)) else ''
        finally:k.CloseHandle(h)
    settings=pathlib.Path(os.environ['LOCALAPPDATA'])/'worldsmith'/'settings.txt'
    raw=settings.read_text(encoding='utf-8-sig'); slots={}
    for line in raw.splitlines():
        m=re.fullmatch(r'slot([1-9]|10)=(.*)',line.strip())
        if m:
            nums=list(map(float,m[2].split(',')))
            if len(nums)!=5 or not all(map(math.isfinite,nums)):raise ValueError('Invalid slot')
            slots[int(m[1])]=nums
    if len(slots)!=10:raise SystemExit('10 slots required; no keys sent')
    logs=list((ROOT/'Logs').glob('*/play.log')) + list((ROOT/'nextgen-captures').glob('*/play.log'))
    log=a.log or (max(logs,key=lambda p:p.stat().st_mtime) if logs else None)
    if not log or not log.is_file():raise SystemExit('No play.log; use --log PATH')
    def stop(): return bool(u.GetAsyncKeyState(0x7B)&0x8000)
    wslog=settings.with_name('worldsmith.log')
    def ws_lines(since):
        if not wslog.exists(): return []
        lines=[]
        with wslog.open('rb') as f:
            f.seek(max(0,wslog.stat().st_size-2_000_000)); raw=f.read().decode('utf8',errors='replace')
        for line in raw.splitlines():
            m=re.match(r'\[(\d+\.\d+)\] (.*)',line)
            if m and float(m[1])>=since: lines.append(m[2])
        return lines
    expected=next((p.resolve() for p in (ROOT/'Engine'/'vodka.exe', ROOT/'nextgen-dist'/'Release'/'vodka.exe') if p.is_file()), ROOT/'Engine'/'vodka.exe')
    if a.auto:
        if not a.pid or not a.ws_start: raise SystemExit('Automatic mode requires launcher PID and session timestamp')
        pid=a.pid
        print('Waiting for loaded player, WorldSmith and foreground game (max 10 min). F12 stops.',flush=True)
        deadline=time.monotonic()+600; ready=False
        while time.monotonic()<deadline:
            if stop(): return
            if not image(pid): raise SystemExit('Game exited before benchmark')
            if pathlib.Path(image(pid)).resolve()!=expected: raise SystemExit('Wrong engine process')
            ready=any(re.search(r'menu: \d+ collection rows',line) for line in ws_lines(a.ws_start))
            if ready and foreground()==pid and time.time()-log.stat().st_mtime<20: break
            time.sleep(.5)
        else: raise SystemExit('No verified player-ready signal or game focus; no keys sent')
    else:
        print('Open saved positions in game, close with F8, then press F9. F12 stops.',flush=True)
        while not (u.GetAsyncKeyState(0x78)&0x8000):
            if stop(): return
            time.sleep(.05)
        pid=foreground()
        if pathlib.Path(image(pid)).resolve()!=expected: raise SystemExit('Wrong game window')
    if time.time()-log.stat().st_mtime>20: raise SystemExit('Log is not recent')
    out=ROOT/'Logs'/('WS-Benchmark-'+datetime.datetime.now().strftime('%Y%m%d-%H%M%S')); out.mkdir(parents=True)
    shutil.copy2(settings,out/'worldsmith-settings-backup.txt')
    if (log.parent/'settings.json').is_file():shutil.copy2(log.parent/'settings.json',out/'graphics-settings.json')
    report={'status':'incomplete','mode':'keyboard','log':str(log),'slots':slots,'note':'Periodic rendered FPS; no per-frame lows or presented FG FPS. Automatic mode checks trainer acknowledgement, not coordinates or vehicle state.','scenes':[]}
    telemetry=Telemetry(out,pid)
    def save():
        report_html(out,report)
        atomic(out/'report.json',json.dumps(report,indent=2))
        fields=['slot','samples','periodic_fps_mean','periodic_fps_min','periodic_fps_max','frame_ms_mean','status','vram_peak_mib','ram_peak_mib','gpu_peak_percent']
        with (out/'report.csv').open('w',newline='',encoding='utf8') as f:
            w=csv.DictWriter(f,fieldnames=fields,extrasaction='ignore'); w.writeheader(); w.writerows(report['scenes'])
    def check():
        if u.GetAsyncKeyState(0x7B)&0x8000:raise RuntimeError('F12 stop')
        if foreground()!=pid:raise RuntimeError('Game lost focus; no further keys sent')
    def wait(s):
        end=time.monotonic()+s
        while time.monotonic()<end:check(); time.sleep(.05)
    def key(v):
        check(); scan=u.MapVirtualKeyW(v,0); flags=1 if v in (0x24,0x28,0x23) else 0
        u.keybd_event(v,scan,flags,0); time.sleep(.08); u.keybd_event(v,scan,flags|2,0); wait(.3)
    def rows_for(s, i, rows):
        with log.open('rb') as f:
            n=f.seek(0,2); partial=False
            if n:f.seek(-1,2); partial=f.read(1)!=b'\n'
            end=time.monotonic()+s; pending=b''
            while time.monotonic()<end:
                check()
                if log.stat().st_size<f.tell():raise RuntimeError('Log truncated')
                pending+=f.read(); lines=pending.split(b'\n'); pending=lines.pop()
                if partial and lines:lines.pop(0); partial=False
                for x in lines:
                    text=measure.parser.ANSI.sub('',x.decode('utf8',errors='replace'))
                    for row in measure.parser.parse([text]):
                        row.pop('line',None); row.update(utc=stamp(),slot=i); rows.append(row); append(out/'frame-reports.csv',row)
                    if 'frame generation:' in text.lower() or 'presented_each=' in text:
                        append(out/'FG-events.csv',dict(utc=stamp(),slot=i,event=text))
                time.sleep(.15)
            return rows
    save()
    try:
        wait(5 if a.auto else 1)
        if a.auto:
            key(0x77); wait(2)
            for _ in range(5): key(0x08)
            key(0x24)
            for _ in range(8): key(0x28)
            key(0x0D); wait(.7); key(0x23); key(0x0D); wait(.7); key(0x77)
        for i in range(1,11 if a.full else 2):
            telemetry.phase(i,'teleport'); print('Slot',i,flush=True); key(0x77); wait(.6); key(0x24)
            for _ in range(i-1):key(0x28)
            before=time.time(); key(0x0D); wait(1)
            if a.auto:
                deadline=time.monotonic()+12
                while time.monotonic()<deadline:
                    check()
                    if any(re.search(r"menu: (?:at slot|Ã  l'emplacement) "+str(i)+r"(?:\D|$)",line,re.I) for line in ws_lines(before)): break
                    wait(.25)
                else: raise RuntimeError(f'Slot {i}: no teleport confirmation; benchmark stopped')
                current={line.strip() for line in settings.read_text(encoding='utf-8-sig').splitlines() if re.match(r'^slot(?:[1-9]|10)=',line.strip())}
                original={line.strip() for line in raw.splitlines() if re.match(r'^slot(?:[1-9]|10)=',line.strip())}
                if current!=original: raise RuntimeError('Saved positions changed; backup in report folder')
            key(0x77); telemetry.phase(i,'settle'); wait(10)
            telemetry.phase(i,'measure'); rows=[]; scene={'slot':i,'status':'measuring','rows':rows}; report['scenes'].append(scene); save()
            try: rows_for(30,i,rows)
            finally: scene.update(measure.summarize(rows)); save()
            if not rows:raise RuntimeError('No FPS samples in active log')
        report['status']='completed'
    except (Exception,KeyboardInterrupt) as e:report['error']=str(e); print(e)
    finally:
        telemetry.phase(0,'finished'); telemetry.close(); save(); print('Report:',out,flush=True)
    # Close only the game launched by the main Benchmark button, on success.
    if a.auto and a.full and report['status']=='completed' and len(report['scenes'])==10:
        report['shutdown']={'status':'pending','method':'WM_CLOSE'}; save()
        try:
            if stop():
                report['shutdown']['status']='cancelled_by_F12'
            elif not image(pid):
                report['shutdown']['status']='already_exited'
            elif pathlib.Path(image(pid)).resolve()!=expected:
                report['shutdown']['status']='wrong_process_no_close'
            else:
                hwnd=u.GetForegroundWindow()
                owner=W.DWORD(); u.GetWindowThreadProcessId(hwnd,C.byref(owner))
                if not hwnd or owner.value!=pid:
                    report['shutdown']['status']='game_not_focused_no_close'
                else:
                    u.PostMessageW.argtypes=[W.HWND,W.UINT,W.WPARAM,W.LPARAM]
                    u.PostMessageW.restype=W.BOOL
                    if not u.PostMessageW(hwnd,0x0010,0,0):
                        raise OSError('WM_CLOSE failed')
                    print('Benchmark complete. Closing game normally...',flush=True)
                    deadline=time.monotonic()+30
                    while time.monotonic()<deadline and image(pid):time.sleep(.25)
                    report['shutdown']['status']='still_running_no_force' if image(pid) else 'closed'
        except Exception as e:
            report['shutdown'].update(status='error',error=str(e))
        finally:
            save(); print('Game shutdown:',report['shutdown']['status'],flush=True)
if __name__=='__main__':main()
