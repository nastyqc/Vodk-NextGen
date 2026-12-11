"""Extract VODKA 0.5.2 periodic frame reports; Python 3 standard library."""
import argparse, csv, re, pathlib, math
NUM=r"([0-9]+(?:\.[0-9]+)?)"
PAT=re.compile(r"\s*".join([NUM+r" fps,",NUM+r" ms/frame \(",NUM+r" ms preparing: copies",NUM+r" ms",NUM+r" MB;",NUM+r" ms on the GPU;",NUM+r" ms copying back",NUM+r" MB\),",NUM+r" draws/frame; dropped per frame:",NUM+r" without a host pipeline \(",NUM+r" being made\),",NUM+r" indirect executions"]))
FIELDS='fps frame_ms cpu_prepare_ms copy_ms copy_mb gpu_ms copy_back_ms copy_back_mb draws dropped pipelines_making indirect'.split()
ANSI=re.compile(r"\x1b\[[0-?]*[ -/]*[@-~]")
def parse(lines):
    for n,line in enumerate(lines,1):
        line=ANSI.sub('',line)
        m=PAT.search(line)
        if m:
            values=[float(v) for v in m.groups()]
            if all(math.isfinite(v) for v in values) and values[0]>0 and values[1]>0:
                yield dict(line=n,**dict(zip(FIELDS,values)))
def main():
    p=argparse.ArgumentParser(description=__doc__); p.add_argument('log',type=pathlib.Path); p.add_argument('output',type=pathlib.Path); a=p.parse_args()
    with a.log.open(encoding='utf-8-sig',errors='replace') as f: rows=list(parse(f))
    if not rows: p.error('No matching VODKA 0.5.2 frame reports; no output written')
    with a.output.open('x',newline='',encoding='utf-8') as f:
        w=csv.DictWriter(f,fieldnames=['line']+FIELDS); w.writeheader(); w.writerows(rows)
    print(f'{len(rows)} reports exported')
if __name__=='__main__': main()
