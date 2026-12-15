import pathlib,sys,json,subprocess,time,statistics
sys.path.insert(0,str(pathlib.Path(__file__).resolve().parents[2]))
from corpus import records
work,out,exe=map(pathlib.Path,sys.argv[1:])
c=json.loads((work/'corpus.json').read_text());fp=14695981039346656037;games=length=0
with (work/'input.pgn').open('rb') as f:
 for g in records(f):
  n=len(g.rstrip(b' \t\r\n\x0b\x0c'));games+=1;length+=n;fp=((fp^n)*1099511628211)&((1<<64)-1)
expected=dict(games=games,bytes=length,fingerprint=fp)
(out/'expected.json').write_text(json.dumps(expected,indent=2)+'\n')
a=[]
for i in range(5):
 t=time.perf_counter_ns()
 r=subprocess.run(['/usr/bin/time','-f','%M','-o',str(out/'rss.tmp'),str(exe),str(work/'input.pgn')],capture_output=True,text=True,timeout=120)
 wall=time.perf_counter_ns()-t
 try:v=json.loads(r.stdout)
 except ValueError:v={}
 a.append(dict(round=i,exit=r.returncode,parity=r.returncode==0 and all(v.get(k)==v0 for k,v0 in expected.items()),wall_ns=wall,output=v,stderr=r.stderr,rss_kib=(out/'rss.tmp').read_text().strip()))
 (out/'samples.json').write_text(json.dumps(a,indent=2)+'\n')
(out/'rss.tmp').unlink()
ok=all(s['parity'] for s in a)
(out/'summary.json').write_text(json.dumps(dict(parity=ok,median_wall_MB_s=c['bytes']*1000/statistics.median(s['wall_ns'] for s in a) if ok else None,median_rss_kib=statistics.median(int(s['rss_kib']) for s in a)),indent=2)+'\n')
