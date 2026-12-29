#!/usr/bin/env python3
"""Independent raw benchmark and complete per-record proof verification."""
import gzip,hashlib,json,math,pathlib,statistics as st,struct,sys,tomllib
root=pathlib.Path(sys.argv[1]);print(root.name)
for line in (root/'SHA256SUMS').read_text().splitlines():
 h,p=line.split(None,1);f=root/pathlib.Path(p).name
 with f.open('rb') as z:assert hashlib.file_digest(z,'sha256').hexdigest()==h,f
locks={'native':{'gigachess':('0.6.1','5f9ff3718e0c56f3d515cf0902da08e223bf465470cbab7373160b65adad9e7f'),'pgnvault-core':('0.4.1','eead62be2d818474542d0c86118c09c04bcac3e20fcd31df858c07d11d10998a')},'reader':{'pgn-reader':('0.30.0','427d856ad7d7bbf0c7a7acccad5eb644c83cf163e94dda62b21f9ecbc2992777'),'shakmaty':('0.31.0','576772c002a5003dca277a5548d5db0b3bd77efbe00c2f9ec7da87d8435a5ca9')}}
for arm,entries in locks.items():
 ps=tomllib.loads((root/f'{arm}-Cargo.lock').read_text())['package']
 for n,(v,h) in entries.items():
  x=[p for p in ps if p['name']==n];assert len(x)==1 and x[0]['version']==v and x[0]['checksum']==h and x[0]['source'].startswith('registry+')
proofs=json.loads((root/'proof.json').read_text());raw=json.loads((root/'raw.json').read_text());summary=json.loads((root/'summary.json').read_text());keys=['moves','tags','comments','nags','rav'];FNV=14695981039346656037

def agg(buf):
 h=FNV;t=[0]*5;n=0
 for r in struct.iter_unpack('<6Q',buf):
  n+=1;h=((h^r[0])*1099511628211)&0xffffffffffffffff
  for i in range(5):t[i]+=r[i+1]
 return {'games':n,**dict(zip(keys,t)),'digest':h,'errors':0}
proof={}
for p in proofs:
 c,m=p['corpus'],p['mode'];b=gzip.decompress((root/f'proof-{c}-{m}-native-0.bin.gz').read_bytes());assert hashlib.sha256(b).hexdigest()==p['sha256'];assert len(b)==p['record_count']*48;assert agg(b)==p['identity'][0];print(c,m,'all record proofs',p['record_count'],'sha',p['sha256'],'identity',p['identity'][0])
 if p.get('shards_exact'):
  q=len(b)//4;assert q%48==0;assert [agg(b[i*q:(i+1)*q]) for i in range(4)]==p['shard_identity']
 proof[(c,m)]=p
for s in summary:
 c,m,l=s['corpus'],s['mode'],s['lane'];p=proof[(c,m)];wanted=p['shard_identity'] if l.endswith('4w') else p['identity'];r={a:sorted([x for x in raw if (x['corpus'],x['mode'],x['lane'],x['arm'])==(c,m,l,a)],key=lambda x:x['round']) for a in ['native','reader']};assert all(len(a)==s['rounds'] for a in r.values())
 for a,X in r.items():
  assert [z['round'] for z in X]==list(range(s['rounds']))
  for z in X:assert [{k:v for k,v in q.items() if k!='ns'} for q in z['per_shard']]==wanted
  for k,metric,div in [('wall_ms','wall_ns',1e6),('internal_ms','internal_ns',1e6),('cpu_s','cpu_s',1)]:assert abs(s[f'{a}_{k}']-st.median(z[metric] for z in X)/div)<1e-9
  assert s[f'{a}_peak_rss_kib_sum']==max(z['rss_peak_kib_sum'] for z in X)
 for metric in ['wall','internal']:
  logr=[math.log(y[metric+'_ns']/x[metric+'_ns']) for x,y in zip(r['native'],r['reader'])];mu=st.mean(logr);assert abs(s[f'paired_{metric}_speedup']-math.exp(mu))<1e-12
  if metric=='wall' and len(logr)==5:
   se=st.stdev(logr)/math.sqrt(5);assert all(abs(x-y)<1e-12 for x,y in zip(s['paired_wall_ci95'],[math.exp(mu-2.776445*se),math.exp(mu+2.776445*se)]))
assert len(raw)==sum(s['rounds']*2 for s in summary);print('raw trials:',len(raw),'full proof records:',sum(p['record_count'] for p in proofs),'PASS')
