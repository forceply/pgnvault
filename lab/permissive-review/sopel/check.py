import pathlib,sys,subprocess,json,statistics,time
work,out,exe=map(pathlib.Path,sys.argv[1:]);out.mkdir(exist_ok=True)
c=json.loads((work/'corpus.json').read_text()); samples=[]
for i in range(5):
 t=time.perf_counter_ns()
 try:
  r=subprocess.run([str(exe.resolve()),str((work/'input.pgn').resolve())],capture_output=True,text=True,timeout=120)
  try:v=json.loads(r.stdout)
  except ValueError:v={}
  wall=time.perf_counter_ns()-t
  ok=r.returncode==0 and all(v.get(k)==c[k] for k in ('games','plies','fingerprint'))
  samples.append(dict(round=i,exit=r.returncode,parity=ok,wall_ns=wall,output=v,stderr=r.stderr[:1000]))
 except subprocess.TimeoutExpired: samples.append(dict(round=i,parity=False,status='timeout'))
 (out/'samples.json').write_text(json.dumps(samples,indent=2)+'\n')
 if samples[-1].get('status')=='timeout':break
ok=len(samples)==5 and all(s['parity'] for s in samples)
summary=dict(parity=ok,median_wall_MB_s=c['bytes']*1000/statistics.median(s['wall_ns'] for s in samples) if ok else None,median_rss_kib=statistics.median(s['output']['peak_rss_kib'] for s in samples) if ok else None)
(out/'summary.json').write_text(json.dumps(summary,indent=2)+'\n');print(summary)
