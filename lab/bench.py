"""Rotated paired screening, preserve all failures and raw receipts."""
import json,os,pathlib,platform,statistics,subprocess,sys,time
d=pathlib.Path(sys.argv[1]).resolve();c=pathlib.Path(sys.argv[2]).resolve();report=pathlib.Path(sys.argv[3])
m=json.loads((c/'corpus.json').read_text());build=json.loads((d/'build.json').read_text());p=str(c/'input.pgn')
root=pathlib.Path(__file__).resolve().parent
configs=[
 ('cbvault','B0-ranges',[str(d/'cbvault'),p]),
 ('pgn-reader','B0-skip',[str(d/'pgn-reader'),p,'skip']),
 ('pgn-reader','B1-lexical',[str(d/'pgn-reader'),p,'lexical']),
 ('disservin','B1-lexical',[str(d/'disservin'),p,'lexical']),
 ('pgn-reader','B2-legal',[str(d/'pgn-reader'),p,'legal']),
 ('disservin','B2-legal',[str(d/'disservin'),p,'legal']),
 ('freeeve','B2-owning',[str(d/'freeeve'),p]),
 ('python-chess','B2-legal',[str(d/'venv/bin/python'),str(root/'oracles/python_chess.py'),p]),
 ('pgn-reader-dev','B0-skip',[str(d/'pgn-reader-dev'),p,'skip']),
 ('pgn-reader-dev','B1-lexical',[str(d/'pgn-reader-dev'),p,'lexical']),
 ('pgn-reader-dev','B2-legal',[str(d/'pgn-reader-dev'),p,'legal']),
 ('openpgn','B1-bounded-lexical',[str(d/'openpgn'),p]),
 ('chessnote','B1-owning-tree',[str(d/'chessnote'),p]),
 ('js','B1-owning-echecs',["node",str(d/'js/main.mjs'),p,'echecs']),
 ('js','B1-owning-mliebelt',["node",str(d/'js/main.mjs'),p,'mliebelt']),
 ('js','B1-owning-chessops',["node",str(d/'js/main.mjs'),p,'chessops']),
 ('pgn-reader','B3-full-lexical',[str(d/'pgn-reader'),p,'full']),
 ('pgn-reader','B3-full-legal',[str(d/'pgn-reader'),p,'full-legal']),
 ('pgn-reader-dev','B3-full-lexical',[str(d/'pgn-reader-dev'),p,'full']),
 ('pgn-reader-dev','B3-full-legal',[str(d/'pgn-reader-dev'),p,'full-legal']),
 ('hyvok','B2-owning-stream-file',[str(d/'hyvok'),p]),
 ('libpgn','B4-owning-tree',[str(d/'libpgn'),p]),
 ('esca','B4-owning-tree',[str(d/'esca'),p]),
 ('history09','B1-lexical',[str(d/'history09'),p,'lexical']),
 ('history09','B3-full-lexical',[str(d/'history09'),p,'full']),
 ('history26','B1-lexical',[str(d/'history26'),p,'lexical']),
 ('history26','B3-full-lexical',[str(d/'history26'),p,'full']),
 ('pgn-reader','B1-stream-file',[str(d/'pgn-reader'),p,'lexical','stream']),
 ('pgn-reader-dev','B1-stream-file',[str(d/'pgn-reader-dev'),p,'lexical','stream']),
 ('pgn-reader','B3-full-lexical-chunk64',[str(d/'pgn-reader'),p,'full','chunk64']),
 ('pgn-reader-dev','B3-full-lexical-chunk64',[str(d/'pgn-reader-dev'),p,'full','chunk64']),
 ('pgn-extract','CLI-check',[str(d/'pgn-extract'),'-r','--quiet','--summary',p]),
]
out=dict(corpus=m,environment=platform.uname()._asdict(),build=build,workers=1,protocol='count/fingerprint screening; not full semantic equivalence; adapter resident timers and whole process separately',cases=[])
for name,mode,cmd in configs:
 rec=dict(name=name,mode=mode,status='pending',raw=[])
 if build[name]['status']=='not-in-wave':rec['status']='not-in-wave'
 elif build[name]['status']!='built':rec['status']='build-failed'
 elif name in ('python-chess','js','chessnote') and m['games']>25000:rec['status']='deferred-slow-scale'
 elif mode=='CLI-check' and m['games']>100000:rec['status']='deferred-slow-scale'
 out['cases'].append(rec)
def save():report.write_text(json.dumps(out,indent=2)+'\n')
save()
for round in range(5):
 for i in range(len(configs)):
  idx=(i+round)%len(configs);name,mode,cmd=configs[idx];r=out['cases'][idx]
  if r['status'] not in ('pending','measured'):continue
  if name in ('python-chess','pgn-extract','js','chessnote') and round>=3:continue
  env={**os.environ,'GOMAXPROCS':'1'}
  tf=d/'time.txt';t=time.monotonic_ns()
  try:
   proc=subprocess.run(['/usr/bin/time','-f','%U %S %M','-o',str(tf),*cmd],capture_output=True,text=True,env=env,timeout=240)
   wall=time.monotonic_ns()-t
   if proc.returncode:
    r['exit_code']=proc.returncode; r['stderr_bytes']=len(proc.stderr.encode());r['stdout_bytes']=len(proc.stdout.encode());raise RuntimeError(f'exit {proc.returncode}')
   user,system,rss=tf.read_text().split()
   sample=dict(round=round,wall_ns=wall,user_s=float(user),system_s=float(system),peak_rss_kib=int(rss))
   if mode=='CLI-check':
    sample['diagnostics_lines']=len(proc.stderr.splitlines())
    sample['summary_tail']=[x for x in proc.stderr.splitlines()[-3:] if 'games' in x.lower() and len(x)<120]
    # CLI does not return canonical fingerprint: no equivalence or ranking.
    sample['validation']='exit-only; no count/semantic fingerprint'
   else:
    lines=[line for line in proc.stdout.splitlines() if line.startswith('{"games":')]
    assert len(lines)==1, 'missing or multiple adapter result records'
    v=json.loads(lines[0]);sample.update(v)
    good=v['games']==m['games'] and v['errors']==0
    if not mode.startswith('B0'):good=good and v['plies']==m['plies'] and v['fingerprint']==m['fingerprint']
    if mode.startswith(('B3','B4')):good=good and v['all_plies']==m['all_plies']
    if not good:r['status']='parity-failed';r['raw'].append(sample);save();continue
   r['raw'].append(sample);r['status']='measured'
  except Exception as e:r['status']='execution-failed';r['error']=str(e)
  print(name,mode,round,r['status'],flush=True);save()
for r in out['cases']:
 if r['status']=='measured':
  r['median_wall_ns']=statistics.median(x['wall_ns'] for x in r['raw'])
  if r['mode']!='CLI-check':
   r['median_ns']=statistics.median(x['ns'] for x in r['raw']);r['mb_s']=m['bytes']/r['median_ns']*1000
save()
