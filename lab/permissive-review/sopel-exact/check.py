import pathlib,sys,json,subprocess,statistics,time
sys.path.insert(0,str(pathlib.Path(__file__).resolve().parents[2]))
from corpus import records,TOK,SAN,MASK
work,out,exe=map(pathlib.Path,sys.argv[1:]);out.mkdir(exist_ok=True)
c=json.loads((work/'corpus.json').read_text())
h=14695981039346656037
with (work/'input.pgn').open('rb') as f:
 for g in records(f):
  depth=0
  text=b'\n'.join(l for l in g.splitlines() if not l.startswith((b'[',b'%')))
  for m in TOK.finditer(text):
   v=m.group()
   if v==b'(':depth+=1
   elif v==b')':depth-=1
   elif depth==0 and SAN.fullmatch(v):
    for b in v+b'\0':h=((h^b)*1099511628211)&MASK
  h=((h^255)*1099511628211)&MASK
c['payload']=h
(out/'expected.json').write_text(json.dumps(c,indent=2)+'\n')
a=[]
for i in range(5):
 t=time.perf_counter_ns()
 try:
  r=subprocess.run([str(exe.resolve()),str((work/'input.pgn').resolve())],capture_output=True,text=True,timeout=90)
  try:v=json.loads(r.stdout)
  except ValueError:v={}
  wall=time.perf_counter_ns()-t
  count=r.returncode==0 and all(v.get(k)==c[k] for k in ('games','plies','fingerprint'))
  a.append(dict(round=i,exit=r.returncode,count_parity=count,payload_parity=count and v.get('payload')==h,wall_ns=wall,output=v,stderr=r.stderr[:1000]))
 except subprocess.TimeoutExpired:a.append(dict(round=i,count_parity=False,payload_parity=False,status='timeout'));break
 (out/'samples.json').write_text(json.dumps(a,indent=2)+'\n')
(out/'samples.json').write_text(json.dumps(a,indent=2)+'\n')
ok=len(a)==5 and all(s['payload_parity'] for s in a)
summary=dict(count_matches=sum(s['count_parity'] for s in a),payload_matches=sum(s['payload_parity'] for s in a),median_wall_MB_s=c['bytes']*1000/statistics.median(s['wall_ns'] for s in a) if ok else None)
(out/'summary.json').write_text(json.dumps(summary,indent=2)+'\n');print(summary)
