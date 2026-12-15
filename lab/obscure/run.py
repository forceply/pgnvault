import json,pathlib,subprocess,statistics,sys,time,re,os
d,c,e=map(pathlib.Path,sys.argv[1:4])
m=json.loads((c/'corpus.json').read_text());build=json.loads((e/'obscure-build.json').read_text())
p=str(c/'input.pgn');ref=d.parent/'adapters'
cases=[
 ('ultrachess','owning-full-tree',['tree']),('ultrachess','owning-tree-plus-mainline-replay',['legal']),
 ('shahmat','owning-legal',[]),('rookt','metadata-stream-file',[]),('minipgn','full-lexical',[]),
 ('winapi','upstream-statistics-cli',[]),('pgn-lexer','upstream-count-cli',[]),
 ('rustychess','upstream-check-cli',[]),('chal','upstream-import-cli',[])]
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
  if v['status'] not in ('pending','measured','cli-observed','statistics-count-validated','game-count-validated'):continue
  name=v['name'];mode=v['mode'];exe=ref/name if name.startswith('pgn-reader') else d/(name+'-bin')
  # Upstream examples may require different arguments: inspect help/receipts, no false success.
  if mode.startswith('upstream-') and name not in ('winapi','pgn-lexer') and r>0:continue
  t=time.monotonic_ns();tf=e/'resource.txt'
  try:
   x=subprocess.run(['/usr/bin/time','-f','%U %S %M','-o',str(tf),str(exe),p,*v['args']],capture_output=True,text=True,timeout=120)
   wall=time.monotonic_ns()-t
   if x.returncode:raise RuntimeError(f'exit {x.returncode}; stderr length {len(x.stderr)}')
   u,s,rss=tf.read_text().split()
   sample=dict(round=r,wall_ns=wall,user_s=float(u),system_s=float(s),rss_kib=int(rss))
   if mode.startswith('upstream-'):
    # Capture only short numerical summary lines, never source or raw corpus.
    sample['summary']=[l[:200] for l in (x.stdout+'\n'+x.stderr).splitlines() if len(l)<200 and re.search(r'(?i)games|plies|moves|time|speed|MiB|MB/s|count',l)][-25:]
    v['status']='cli-observed'
    if name=='winapi':
     z=re.search(r'Stats: \{ games: (\d+), tags: (\d+), sans: (\d+), nags: (\d+), comments: (\d+), variations: (\d+), outcomes: (\d+)\}',x.stdout+'\n'+x.stderr)
     if z:
      values=dict(zip(('games','tags','sans','nags','comments','variations','outcomes'),map(int,z.groups())))
      sample['statistics']=values
      good=values['games']==m['games'] and values['outcomes']==m['games'] and values['sans']==m['all_plies']
      v['status']='statistics-count-validated' if good else 'parity-failed'
    elif name=='pgn-lexer':
     z=re.search(r'Games:\s*(\d+)',x.stdout+'\n'+x.stderr)
     if z:
      sample['games']=int(z[1]);v['status']='game-count-validated' if sample['games']==m['games'] else 'parity-failed'
   else:
    a=json.loads(x.stdout);sample.update(a)
    good=a['games']==m['games'] and a['plies']==m['plies'] and a['fingerprint']==m['fingerprint'] and a['errors']==0
    if name=='rookt':
     # next_info documents a metadata result; no SAN count inferred from it.
     good=a['games']==m['games'] and a['errors']==0
     v['validation']='metadata game count only; half_move_count not qualified'
    if 'full' in mode or 'tree' in mode:good=good and a['all_plies']==m['all_plies']
    v['status']='measured' if good else 'parity-failed'
   v['raw'].append(sample)
  except Exception as exc:v.update(status='execution-failed',error=str(exc))
  print(name,mode,r,v['status'],flush=True);save()
for v in out['cases']:
 if v['status'] in ('statistics-count-validated','game-count-validated'):
  v['median_wall_ns']=statistics.median(a['wall_ns'] for a in v['raw']);v['wall_mb_s']=m['bytes']/v['median_wall_ns']*1000
 if v['status']=='measured':
  v['median_ns']=statistics.median(a['ns'] for a in v['raw']);v['mb_s']=m['bytes']/v['median_ns']*1000
save()
