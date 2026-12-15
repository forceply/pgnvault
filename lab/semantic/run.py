"""Common pretokenized SAN stream; no PGN traversal in timed comparison."""
import hashlib,json,pathlib,subprocess,sys,statistics,os
sys.path.insert(0,str(pathlib.Path(__file__).resolve().parents[1]))
from corpus import records,TOK,SAN,sha
root=pathlib.Path(__file__).resolve().parent
d=pathlib.Path(sys.argv[1]);report=pathlib.Path(sys.argv[2]);report.parent.mkdir(parents=True,exist_ok=True)
meta=json.loads((d/'corpus.json').read_text())
tokens=d/'san.txt'
games=plies=branches=0
with (d/'input.pgn').open('rb') as f,tokens.open('wb') as o:
 for g in records(f):
  if b'\n[FEN ' in g:raise ValueError('nonstandard start')
  depth=0;ss=[]
  text=b'\n'.join(x for x in g.splitlines() if not x.startswith((b'[',b'%')))
  for m in TOK.finditer(text):
   t=m.group()
   if t==b'(':depth+=1;ss.append(t);branches+=1
   elif t==b')':depth-=1;ss.append(t)
   elif SAN.fullmatch(t):ss.append(t.rstrip(b'!?'))
  assert depth==0
  o.write(b' '.join(ss)+b'\n');games+=1;plies+=sum(t not in (b'(',b')') for t in ss)
assert games==meta['games'] and plies==meta['all_plies']
out=dict(corpus=meta,token_sha256=sha(tokens),branches=branches,scope='pretokenized SAN and variation markers to canonical little-endian moves2 words plus fffd/fffe variation markers and ffff game separators; legal resolution and forward transition; output write and input tokenization excluded',raw=[],status='running')
def save():report.write_text(json.dumps(out,indent=2)+'\n')
save()
names=['gigachess','shakmaty']
for n in names:
 p=root/n
 subprocess.run(['cargo','build','--release','--manifest-path',str(p/'Cargo.toml')],check=True)
 (report.parent/(n+'-Cargo.lock')).write_bytes((p/'Cargo.lock').read_bytes())
for r in range(6):
 for n in names[r%2:]+names[:r%2]:
  dest=d/(n+'.words');tf=d/'time.txt'
  x=subprocess.run(['/usr/bin/time','-f','%U %S %M','-o',str(tf),str(root/n/'target/release'/(n+'-san-lab')),str(tokens),str(dest)],capture_output=True,text=True)
  if x.returncode:
   out.update(status='adapter-failed',failed=n,exit=x.returncode);save();raise SystemExit(1)
  v=json.loads(x.stdout);assert v['games']==games and v['plies']==plies and v['branches']==branches
  assert dest.stat().st_size==(games+plies+2*branches)*2
  u,s,rss=tf.read_text().split()
  v.update(name=n,round=r,sha256=sha(dest),peak_rss_kib=int(rss),user_s=float(u),system_s=float(s))
  out['raw'].append(v);save()
 if out['raw'][-1]['sha256']!=out['raw'][-2]['sha256']:
  out['status']='move-parity-failed';save();raise SystemExit(2)
out['status']='exact-move-stream-parity'
assert len({v['sha256'] for v in out['raw']})==1
out['median_ns']={n:statistics.median(v['ns'] for v in out['raw'] if v['name']==n) for n in names}
save()
print(out['status'],out['median_ns'],flush=True)
