import json,pathlib,subprocess,statistics,sys,time,re,os
d,c,e=map(pathlib.Path,sys.argv[1:4])
m=json.loads((c/'corpus.json').read_text());build=json.loads((e/'obscure-build.json').read_text())
p=str(c/'input.pgn');ref=d.parent/'adapters'
cases=[
 ('ultrachess','owning-full-tree',['tree']),('ultrachess','owning-tree-plus-mainline-replay',['legal']),
 ('shahmat','owning-legal',[]),('rookt','metadata-stream-file',[]),('minipgn','full-lexical',[]),
 ('winapi','upstream-statistics-cli',[]),('pgn-lexer','upstream-count-cli',[]),
 ('rustychess','upstream-check-cli',[]),('chal','upstream-import-cli',[]),('binding','pre-split-owning-1-worker',['1']),('binding','pre-split-owning-4-workers',['4']),('iron','unchecked-python-visitor',[])]
out=dict(corpus=m,build=build,cases=[],protocol='resident adapter timers or separately labeled upstream CLI wall; count parity screening, full tree/visitor/metadata/CLI outputs not interchangeable')
def save():(e/'obscure-results.json').write_text(json.dumps(out,indent=2)+'\n')
for name,mode,args in cases:
 if name not in build:continue
 out['cases'].append(dict(name=name,mode=mode,args=args,status='pending' if build[name]['status']=='built' else 'build-failed',raw=[]))
# Same-job visitor references, with explicit workload differences.
for name in ['pgn-reader','pgn-reader-dev']:
 if (ref/name).is_file():
  for mode in ['lexical','full','legal']:
   out['cases'].append(dict(name=name,mode=mode,args=[mode],status='pending',raw=[]))
save()
for r in range(5):
 for i in range(len(out['cases'])):
  v=out['cases'][(i+r)%len(out['cases'])]
  if v['status'] not in ('pending','measured','cli-observed'):continue
  name=v['name'];mode=v['mode'];exe=ref/name if name.startswith('pgn-reader') else d/(name+'-bin')
  # Upstream examples may require different arguments: inspect help/receipts, no false success.
  if mode.startswith('upstream-') and r>0:continue
  if name in ('binding','iron') and r>=3:continue
  t=time.monotonic_ns();tf=e/'resource.txt'
  try:
   cmd=[str(exe),p,*v['args']]
   if name in ('binding','iron'):cmd=[str(d/name/'venv/bin/python'),str(pathlib.Path(__file__).with_name(name+'.py')),p,*v['args']]
   x=subprocess.run(['/usr/bin/time','-f','%U %S %M','-o',str(tf),*cmd],capture_output=True,text=True,timeout=180)
   wall=time.monotonic_ns()-t
   if x.returncode:raise RuntimeError(f'exit {x.returncode}; stderr length {len(x.stderr)}')
   u,s,rss=tf.read_text().split()
   sample=dict(round=r,wall_ns=wall,user_s=float(u),system_s=float(s),rss_kib=int(rss))
   if mode.startswith('upstream-'):
    # Capture only short numerical summary lines, never source or raw corpus.
    sample['summary']=[l[:200] for l in (x.stdout+'\n'+x.stderr).splitlines() if len(l)<200 and re.search(r'(?i)games|plies|moves|time|speed|MiB|MB/s|count',l)][-25:]
    v['status']='cli-observed'
   else:
    a=json.loads(x.stdout);sample.update(a)
    good=a['games']==m['games'] and a['plies']==m['plies'] and a['fingerprint']==m['fingerprint'] and a['errors']==0
    if 'full' in mode or 'tree' in mode:good=good and a['all_plies']==m['all_plies']
    v['status']='measured' if good else 'parity-failed'
   v['raw'].append(sample)
  except Exception as exc:v.update(status='execution-failed',error=str(exc))
  print(name,mode,r,v['status'],flush=True);save()
for v in out['cases']:
 if v['status']=='measured':
  v['median_ns']=statistics.median(a['ns'] for a in v['raw']);v['mb_s']=m['bytes']/v['median_ns']*1000
  if v['name']=='binding':v['median_prepare_ns']=statistics.median(a['prepare_ns'] for a in v['raw']);v['median_enumerate_ns']=statistics.median(a['enumerate_ns'] for a in v['raw'])
save()
