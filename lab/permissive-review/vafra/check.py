import pathlib,sys,json,subprocess,hashlib,statistics,time
sys.path.insert(0,str(pathlib.Path(__file__).resolve().parents[2]))
from corpus import records
work,out,exe=map(pathlib.Path,sys.argv[1:]);out.mkdir(exist_ok=True)
c=json.loads((work/'corpus.json').read_text()); games=tags=length=0;fp=14695981039346656037;h=hashlib.sha256();fallback=0
with (work/'input.pgn').open('rb') as f:
 for g in records(f):
  games+=1
  try: s=g.decode('utf-8')
  except UnicodeDecodeError: s=g.decode('cp1252',errors='replace');fallback+=1
  b=s.encode('utf-8');h.update(b);length+=len(b);fp=((fp^len(b))*1099511628211)&((1<<64)-1)
  tags+=sum(1 for l in g.splitlines() if l.startswith(b'['))
expected=dict(games=games,tags=tags,bytes=length,fingerprint=fp,sha256=h.hexdigest(),fallback=fallback)
(out/'expected.json').write_text(json.dumps(expected,indent=2)+'\n')
samples=[]
for i in range(5):
 t=time.perf_counter_ns()
 r=subprocess.run(['/usr/bin/time','-f','%M','-o',str(out/'rss.tmp'),'dotnet',str(exe),str(work/'input.pgn')],capture_output=True,text=True,timeout=240)
 wall=time.perf_counter_ns()-t
 try:v=json.loads(r.stdout)
 except ValueError:v={}
 ok=r.returncode==0 and all(v.get(k)==a for k,a in expected.items())
 samples.append(dict(round=i,exit=r.returncode,parity=ok,output=v,wall_ns=wall,rss_kib=(out/'rss.tmp').read_text().strip(),stderr=r.stderr[:500]))
 (out/'samples.json').write_text(json.dumps(samples,indent=2)+'\n')
(out/'rss.tmp').unlink()
ok=all(s['parity'] for s in samples)
summary=dict(parity=ok,median_wall_MB_s=c['bytes']*1000/statistics.median(s['wall_ns'] for s in samples) if ok else None,median_rss_kib=statistics.median(int(s['rss_kib']) for s in samples if s['rss_kib'].isdigit()))
(out/'summary.json').write_text(json.dumps(summary,indent=2)+'\n'); print(summary)
