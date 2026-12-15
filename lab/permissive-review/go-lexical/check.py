import json,pathlib,subprocess,sys,time,statistics
work,out,exe=map(pathlib.Path,sys.argv[1:]);out.mkdir(exist_ok=True)
expected=json.loads((work/'corpus.json').read_text()); samples=[]
for i in range(5):
 t=time.perf_counter_ns()
 p=subprocess.run(['/usr/bin/time','-f','%M','-o',str(out/'rss.tmp'),str(exe),str(work/'input.pgn')],capture_output=True,text=True,timeout=240)
 wall=time.perf_counter_ns()-t
 try:v=json.loads(p.stdout)
 except ValueError:v={}
 ok=p.returncode==0 and all(v.get(k)==expected[k] for k in ('games','plies','all_plies','fingerprint')) and all(v.get(k)==0 for k in ('errors','undefined','unbalanced'))
 samples.append(dict(round=i,exit=p.returncode,parity=ok,output=v,wall_ns=wall,rss_kib=(out/'rss.tmp').read_text().strip(),stderr=p.stderr[:1000]))
 (out/'samples.json').write_text(json.dumps(samples,indent=2)+'\n')
(out/'rss.tmp').unlink()
ok=all(s['parity'] for s in samples)
summary=dict(parity=ok,median_wall_MB_s=expected['bytes']*1000/statistics.median(s['wall_ns'] for s in samples) if ok else None,median_rss_kib=statistics.median(int(s['rss_kib']) for s in samples) if all(s['rss_kib'].isdigit() for s in samples) else None)
(out/'summary.json').write_text(json.dumps(summary,indent=2)+'\n'); print(summary)
