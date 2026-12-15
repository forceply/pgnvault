"""Independent benchmark partitioning of canonical exports, not a PGN implementation."""
import concurrent.futures as cf, hashlib, json, os, pathlib, statistics, subprocess, sys, time
from corpus import records, counts, sha, MASK
d=pathlib.Path(sys.argv[1]).resolve()
c=pathlib.Path(sys.argv[2]).resolve()
report=pathlib.Path(sys.argv[3]).resolve()
m=json.loads((c/'corpus.json').read_text())
build=json.loads((d/'build.json').read_text())
shards=c/'shards';shards.mkdir()
# Equal game counts, contiguous original order, no parser-specific splitting.
n=8
meta=[dict(games=0,plies=0,all_plies=0,fingerprint=14695981039346656037) for _ in range(n)]
fs=[(shards/f'{i}.pgn').open('wb') for i in range(n)]
h=hashlib.sha256()
try:
 with (c/'input.pgn').open('rb') as src:
  for idx,g in enumerate(records(src)):
   i=min(idx*n//m['games'],n-1);f=fs[i];f.write(g);h.update(g)
   a,b=counts(g);v=meta[i]
   v['games']+=1;v['plies']+=a;v['all_plies']+=b
   v['fingerprint']=((v['fingerprint']^a)*1099511628211)&MASK
finally:
 for f in fs:f.close()
assert h.hexdigest()==m['sha256']
for i,v in enumerate(meta):
 p=shards/f'{i}.pgn';v.update(sha256=sha(p),bytes=p.stat().st_size)
for k in ('games','plies','all_plies','bytes'):assert sum(v[k] for v in meta)==m[k]
affinity=len(os.sched_getaffinity(0))
workers=sorted({1,min(4,affinity),affinity})
out=dict(corpus=m,shards=meta,workers=workers,affinity=affinity,build=build,profiles=[],compressed=[],scope='8 fixed contiguous corpus shards; external process orchestration, wall time includes launch, file read, parser work and collection; excludes shard creation; not native library parallel API. Max per-child RSS and sum of individual peaks are not concurrent aggregate RSS.')
report.parent.mkdir(parents=True,exist_ok=True)
def save():report.write_text(json.dumps(out,indent=2)+'\n')
save()
def one(name,mode,i):
 tf=shards/f'{i}.time';p=shards/f'{i}.pgn'
 cmd=[str(d/name),str(p),mode,'stream'] if name.startswith('pgn-reader') else [str(d/name),str(p),mode] if name=='disservin' else [str(d/name),str(p)]
 x=subprocess.run(['/usr/bin/time','-f','%U %S %M','-o',str(tf),*cmd],capture_output=True,text=True,timeout=180,env={**os.environ,'GOMAXPROCS':'1'})
 if x.returncode:raise RuntimeError(f'{name} shard {i} exit {x.returncode}')
 v=json.loads(x.stdout);e=meta[i]
 for k in ('games','plies','fingerprint'):assert v[k]==e[k],(name,i,k)
 assert v['errors']==0
 if mode.startswith('full'):assert v['all_plies']==e['all_plies']
 u,s,rss=tf.read_text().split()
 return dict(shard=i,**v,user_s=float(u),system_s=float(s),rss_kib=int(rss))
configs=[('pgn-reader','lexical'),('pgn-reader-dev','lexical'),('disservin','lexical'),('pgn-reader','legal'),('pgn-reader-dev','legal'),('disservin','legal'),('freeeve','legal'),('pgn-reader','full'),('pgn-reader-dev','full')]
for name,mode in configs:
 for w in workers:out['profiles'].append(dict(name=name,mode=mode,workers=w,status='pending' if build[name]['status']=='built' else 'build-failed',raw=[]))
for r in range(5):
 ps=out['profiles']
 for j in range(len(ps)):
  v=ps[(j+r)%len(ps)]
  if v['status'] not in ('pending','measured'):continue
  try:
   t=time.perf_counter_ns()
   with cf.ThreadPoolExecutor(max_workers=v['workers']) as pool:
    results=list(pool.map(lambda i:one(v['name'],v['mode'],i),range(n)))
   elapsed=time.perf_counter_ns()-t
   v['raw'].append(dict(round=r,wall_ns=elapsed,mb_s=m['bytes']/elapsed*1000,child_max_rss_kib=max(s['rss_kib'] for s in results),sum_child_peak_rss_kib=sum(s['rss_kib'] for s in results),shards=results))
   v['status']='measured'
  except Exception as e:v.update(status='failed',error=str(e))
  print(v['name'],v['mode'],v['workers'],r,v['status'],flush=True);save()
for v in out['profiles']:
 if v['status']=='measured':
  v['median_wall_ns']=statistics.median(x['wall_ns'] for x in v['raw'])
  v['median_mb_s']=m['bytes']/v['median_wall_ns']*1000
# Same original bytes, public zstd codec, no pre-decompressed memory in pipeline.
archive=c/'same-input.pgn.zst'
subprocess.run(['zstd','-q','-3','-f',str(c/'input.pgn'),'-o',str(archive)],check=True)
out['compressed_source']=dict(bytes=archive.stat().st_size,sha256=sha(archive),codec='zstd -3, single decoder process')
for name in ('pgn-reader','pgn-reader-dev'):
 for mode in ('lexical','full','legal'):
  for kind in ('file','zstd-pipe'):
   out['compressed'].append(dict(name=name,mode=mode,input=kind,status='pending' if build[name]['status']=='built' else 'build-failed',raw=[]))
for r in range(5):
 cases=out['compressed']
 for j in range(len(cases)):
  v=cases[(j+r)%len(cases)]
  if v['status'] not in ('pending','measured'):continue
  tf=c/'parser.time';zt=c/'zstd.time'
  try:
   t=time.perf_counter_ns()
   cmd=['/usr/bin/time','-f','%U %S %M','-o',str(tf),str(d/v['name']),str(c/'input.pgn'),v['mode'],'stream' if v['input']=='file' else 'stdin']
   if v['input']=='file':
    x=subprocess.run(cmd,capture_output=True,text=True,timeout=240);zstats=None
   else:
    z=subprocess.Popen(['/usr/bin/time','-f','%U %S %M','-o',str(zt),'zstd','-dc',str(archive)],stdout=subprocess.PIPE,stderr=subprocess.DEVNULL)
    try:
     x=subprocess.run(cmd,stdin=z.stdout,capture_output=True,text=True,timeout=240)
     z.stdout.close();assert z.wait(timeout=30)==0
    finally:
     if z.poll() is None:z.kill();z.wait()
    zu,zs,zrss=zt.read_text().split();zstats=dict(user_s=float(zu),system_s=float(zs),rss_kib=int(zrss))
   elapsed=time.perf_counter_ns()-t
   assert x.returncode==0
   a=json.loads(x.stdout)
   for k in ('games','plies','fingerprint'):assert a[k]==m[k]
   assert a['errors']==0
   if v['mode']=='full':assert a['all_plies']==m['all_plies']
   u,s,rss=tf.read_text().split()
   v['raw'].append(dict(round=r,wall_ns=elapsed,mb_s=m['bytes']/elapsed*1000,parser=a,parser_user_s=float(u),parser_system_s=float(s),parser_rss_kib=int(rss),decoder=zstats))
   v['status']='measured'
  except Exception as e:v.update(status='failed',error=str(e))
  print(v['name'],v['mode'],v['input'],r,v['status'],flush=True);save()
for v in out['compressed']:
 if v['status']=='measured':v['median_mb_s']=m['bytes']/statistics.median(x['wall_ns'] for x in v['raw'])*1000
save()
