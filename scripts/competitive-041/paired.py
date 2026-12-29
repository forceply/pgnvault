import hashlib, json, math, os, pathlib, statistics as st, subprocess, sys,time
root=pathlib.Path(sys.argv[1]);bindir=pathlib.Path(sys.argv[2]);out=pathlib.Path(sys.argv[3]);out.mkdir(parents=True,exist_ok=True)
A=['native','reader'];M=['headers','legal','rich'];summary=[];raw=[];proof=[]
# One process per shard. Exact same split and all four cores on each side.
def run(arm,paths,mode,io,proof_name=None):
 ps=[];start=time.monotonic_ns()
 for i,p in enumerate(paths):
  d=out/f'time-{i}.tmp';f=out/f'{proof_name}-{i}.bin' if proof_name else '-';cmd=['/usr/bin/time','-f','%e %U %S %M','-o',str(d),str(bindir/f'cmp-{arm}'),str(p),mode,io,str(f)];ps.append((subprocess.Popen(cmd,stdout=subprocess.PIPE,stderr=subprocess.PIPE),d))
 vals=[];resources=[]
 for p,d in ps:
  o,e=p.communicate();assert p.returncode==0,(arm,mode,io,e.decode());x=json.loads(o);assert x['errors']==0,(arm,mode,io,x);vals.append(x);resources.append(list(map(float,d.read_text().split())))
 wall=time.monotonic_ns()-start
 return {'wall_ns':wall,'internal_ns':max(x['ns'] for x in vals),'cpu_s':sum(r[1]+r[2] for r in resources),'rss_peak_kib_sum':sum(r[3] for r in resources),'per_shard':vals}
def identity(x):return [{k:v for k,v in a.items() if k!='ns'} for a in x['per_shard']]
def sha(p):
 with p.open('rb') as f:return hashlib.file_digest(f,'sha256').hexdigest()
def warm(paths):
 for p in paths:
  with p.open('rb') as f:
   while f.read(8*1024*1024):pass
 defnoop=0
# Prove every individual record hash and event counts in full and shard partition before timing.
for corpus in (['real','rich'] if json.loads((root/'corpus.json').read_text())['tier']=='100k' else ['real']):
 for mode in (M if corpus=='real' else ['rich']):
  p=[root/f'{corpus}.pgn'];r={a:run(a,p,mode,'file',f'proof-{corpus}-{mode}-{a}') for a in A};assert identity(r['native'])==identity(r['reader']),(corpus,mode,r)
  a=out/f'proof-{corpus}-{mode}-native-0.bin';b=out/f'proof-{corpus}-{mode}-reader-0.bin';assert sha(a)==sha(b);assert a.stat().st_size==r['native']['per_shard'][0]['games']*48
  proof.append({'corpus':corpus,'mode':mode,'record_count':a.stat().st_size//48,'sha256':sha(a),'identity':identity(r['native'])})
  b.unlink()
  psh=[root/f'real-{i}.pgn' for i in range(4)] if corpus=='real' else []
  if psh:
   rr={arm:run(arm,psh,mode,'file',f'shard-{corpus}-{mode}-{arm}') for arm in A};assert identity(rr['native'])==identity(rr['reader'])
   for arm in A:
    h=hashlib.sha256()
    for i in range(4):
     z=out/f'shard-{corpus}-{mode}-{arm}-{i}.bin'
     with z.open('rb') as f:
      while bts:=f.read(1024*1024):h.update(bts)
     z.unlink()
    assert h.hexdigest()==sha(a)
   proof[-1]['shards_exact']=True;proof[-1]['shard_identity']=identity(rr['native'])
  # Full per-record evidence compressed separately (retained one arm per lane).
  subprocess.run(['gzip','-n','-1',str(a)],check=True)
  lanes=[('file-warm',p,'file',5),('resident',p,'resident',5)]
  if psh:lanes.append(('file-warm-4w',psh,'file',5))
  # Cold OS page-cache comparison, isolated hosted runner. Only legal lane; 2 pairs indicative, not statistical.
  if corpus=='real' and mode=='legal':lanes.append(('file-page-cache-cleared',p,'file',2))
  for lane,paths,io,rounds in lanes:
   samples={a:[] for a in A};expected=proof[-1]['shard_identity'] if len(paths)==4 else proof[-1]['identity']
   for rno in range(rounds):
    for arm in (A if rno%2==0 else A[::-1]):
     if 'cleared' in lane:subprocess.run(['sudo','sh','-c','sync; echo 3 > /proc/sys/vm/drop_caches'],check=True)
     else:warm(paths)
     x=run(arm,paths,mode,io);assert identity(x)==expected,(corpus,mode,lane,arm,x,expected)
     raw.append({'corpus':corpus,'mode':mode,'lane':lane,'arm':arm,'round':rno,**x});samples[arm].append(x)
   med=lambda a,k:st.median(x[k] for x in samples[a]);gm=lambda x:math.exp(st.mean(map(math.log,x)));ratio=lambda k:gm([b[k]/a[k] for a,b in zip(samples['native'],samples['reader'])]);summary.append({'corpus':corpus,'mode':mode,'lane':lane,'rounds':rounds,'native_wall_ms':med('native','wall_ns')/1e6,'reader_wall_ms':med('reader','wall_ns')/1e6,'native_internal_ms':med('native','internal_ns')/1e6,'reader_internal_ms':med('reader','internal_ns')/1e6,'paired_wall_speedup':ratio('wall_ns'),'paired_internal_speedup':ratio('internal_ns'),'native_cpu_s':med('native','cpu_s'),'reader_cpu_s':med('reader','cpu_s'),'native_peak_rss_kib_sum':max(x['rss_peak_kib_sum'] for x in samples['native']),'reader_peak_rss_kib_sum':max(x['rss_peak_kib_sum'] for x in samples['reader'])})
   logs=[math.log(b['wall_ns']/a['wall_ns']) for a,b in zip(samples['native'],samples['reader'])]
   if rounds==5:
    se=st.stdev(logs)/math.sqrt(rounds);mu=st.mean(logs);summary[-1]['paired_wall_ci95']=[math.exp(mu-2.776445*se),math.exp(mu+2.776445*se)]
   print(json.dumps(summary[-1]),flush=True)
   (out/'raw.json').write_text(json.dumps(raw,indent=2));(out/'summary.json').write_text(json.dumps(summary,indent=2));(out/'proof.json').write_text(json.dumps(proof,indent=2))
(out/'raw.json').write_text(json.dumps(raw,indent=2));(out/'summary.json').write_text(json.dumps(summary,indent=2));(out/'proof.json').write_text(json.dumps(proof,indent=2))
