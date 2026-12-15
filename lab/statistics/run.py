"""Canonical-export event statistics oracle and same-output benchmark."""
import sys,pathlib,json,re,subprocess,statistics,time,os,shutil
sys.path.insert(0,str(pathlib.Path(__file__).resolve().parents[1]))
from corpus import records,TOK,SAN
d,c,e=map(pathlib.Path,sys.argv[1:4])
m=json.loads((c/'corpus.json').read_text()); p=c/'input.pgn'
keys=('games','tags','sans','nags','comments','variations','outcomes')
expected=dict.fromkeys(keys,0)
# Canonical exported corpora only: lines of tags, then movetext. No general PGN parsing implementation.
with p.open('rb') as f:
 for g in records(f):
  expected['games']+=1
  lines=g.splitlines();expected['tags']+=sum(l.startswith(b'[') for l in lines)
  text=b'\n'.join(l for l in lines if not l.startswith((b'[',b'%')))
  for match in TOK.finditer(text):
   t=match.group()
   if t==b'(':expected['variations']+=1
   elif t.startswith((b'{',b';')):expected['comments']+=1
   elif t.startswith(b'$'):expected['nags']+=1
   elif t in (b'1-0',b'0-1',b'1/2-1/2',b'*'):expected['outcomes']+=1
   elif SAN.fullmatch(t):
    expected['sans']+=1
    if t.endswith((b'!',b'?')):expected['nags']+=1
assert expected['games']==m['games'] and expected['sans']==m['all_plies']
out=dict(corpus=m,expected=expected,cases=[],scope='seven aggregate counters, not exact token contents; five rotated rounds; wall time common, internal time optional; oracle limited to canonical export formats')
def save():(e/'statistics.json').write_text(json.dumps(out,indent=2)+'\n')
save()
cases=[('minipgn',d/'minipgn-bin',[]),('reader-release-resident',d/'reader-release',['resident']),('reader-release-file',d/'reader-release',['file']),('reader-dev-resident',d/'reader-dev',['resident']),('reader-dev-file',d/'reader-dev',['file']),('winapi-mmap',d/'winapi-bin',[])]
cases.extend([(name,d/(name+'-bin'),[]) for name in ('winapi-native','winapi-lto','winapi-parent')])
cases.extend([(name+'-file',d/name,['file']) for name in ('reader-release-native','reader-dev-native')])
cases.extend([(name+'-file',d/name,['file']) for name in ('reader-release-fat','reader-release-thin','reader-release-fat-native','reader-dev-fat','reader-dev-fat-native')])
for name,exe,args in cases:out['cases'].append(dict(name=name,status='pending' if exe.is_file() else 'build-failed',raw=[]))
for r in range(5):
 for i in range(len(cases)):
  j=(i+r)%len(cases);name,exe,args=cases[j];v=out['cases'][j]
  if v['status'] not in ('pending','measured','statistics-mismatch'):continue
  try:
   tf=e/'stats-time.txt';t=time.perf_counter_ns()
   x=subprocess.run(['/usr/bin/time','-f','%U %S %M','-o',str(tf),str(exe),str(p),*args],capture_output=True,text=True,timeout=180)
   wall=time.perf_counter_ns()-t
   if x.returncode:raise RuntimeError(f'exit {x.returncode}')
   if name.startswith('winapi'):
    z=re.search(r'Stats: \{ games: (\d+), tags: (\d+), sans: (\d+), nags: (\d+), comments: (\d+), variations: (\d+), outcomes: (\d+)\}',x.stdout+'\n'+x.stderr)
    a=dict(zip(keys,map(int,z.groups())))
    q=re.search(r'Time = ([0-9.]+)',x.stdout+'\n'+x.stderr)
    if q:a['ns']=round(float(q[1])*1e9)
   else:a=json.loads(x.stdout)
   u,s,rss=tf.read_text().split()
   diff={k:dict(expected=expected[k],actual=a[k]) for k in keys if a[k]!=expected[k]}
   v['raw'].append(dict(round=r,wall_ns=wall,rss_kib=int(rss),user_s=float(u),system_s=float(s),counters=a,differences=diff))
   v['status']='statistics-mismatch' if any(z['differences'] for z in v['raw']) else 'measured'
  except Exception as exc:v.update(status='failed',error=str(exc))
  print(name,r,v['status'],flush=True);save()
for v in out['cases']:
 if v['status']=='measured':
  v['wall_mb_s']=m['bytes']/statistics.median(x['wall_ns'] for x in v['raw'])*1000
  if all('ns' in x['counters'] for x in v['raw']):v['internal_mb_s']=m['bytes']/statistics.median(x['counters']['ns'] for x in v['raw'])*1000
save()
