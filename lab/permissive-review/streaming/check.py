import json, pathlib, subprocess, sys, time, statistics
work=pathlib.Path(sys.argv[1]); out=pathlib.Path(sys.argv[2]); out.mkdir(exist_ok=True)
expected=json.loads((work/'corpus.json').read_text())
exe=dict(a.split('=',1) for a in sys.argv[3:]) if all('=' in a for a in sys.argv[3:]) else dict(zip(('bragd','disservin'),sys.argv[3:5]))
samples=[]
for n in range(5):
 for name in (list(exe) if n%2==0 else list(reversed(exe))):
  t=time.perf_counter_ns()
  p=subprocess.run(['/usr/bin/time','-f','%M','-o',str(out/'rss.tmp'),exe[name],str(work/'input.pgn')],capture_output=True,text=True,timeout=240)
  wall=time.perf_counter_ns()-t
  try: value=json.loads(p.stdout.strip())
  except (ValueError,TypeError):value={}
  match=p.returncode==0 and all(value.get(k)==expected[k] for k in ('games','plies','fingerprint'))
  rss=(out/'rss.tmp').read_text().strip()
  samples.append(dict(candidate=name,round=n,exit=p.returncode,parity=match,output=value,wall_ns=wall,rss_kib=rss,stderr=p.stderr[:500]))
  (out/'samples.json').write_text(json.dumps(samples,indent=2)+'\n')
(out/'rss.tmp').unlink()
summary=[]
for name in exe:
 rows=[x for x in samples if x['candidate']==name]
 ok=all(x['parity'] for x in rows)
 summary.append(dict(candidate=name,parity=ok,median_wall_MB_s=expected['bytes']*1000/statistics.median(x['wall_ns'] for x in rows) if ok else None,median_rss_kib=statistics.median(int(x['rss_kib']) for x in rows if x['rss_kib'].isdigit()) if all(x['rss_kib'].isdigit() for x in rows) else None))
(out/'summary.json').write_text(json.dumps(summary,indent=2)+'\n')
print(summary)
