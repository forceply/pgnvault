"""Corpus selection and independent canonical-export count oracle, not production parser."""
import argparse,hashlib,json,pathlib,re,subprocess
MASK=(1<<64)-1
SOURCES={
 'lichess-25k':('2013-01',25000,121332,'aa40b3671fa3cf1072eb182892cd90b0e1e003a4a5943492f64b77e7f3fd1635','faed'),
 'lichess-100k':('2013-01',100000,121332,'aa40b3671fa3cf1072eb182892cd90b0e1e003a4a5943492f64b77e7f3fd1635','ff6a03c8e83a3727babc5064979edbee395502b14347f37922e97dbf62f42e3a'),
 'lichess-1m':('2014-09',1000000,1000056,'238085acf009cff4d3c31a2e3bfd4f5a544edd8b1b5dd247a974943c0168176b','b863999f07032466ad3e2c58145a4925199075e0a67e32a5df4eb343705d869f'),
}
SOURCES['lichess-25k']=SOURCES['lichess-25k'][:-1]+('faedd63d0ab81187c32216e5095e1d9f448fdd4af98931d76db8c7e2b3ad16ea',)
TOK=re.compile(rb'\{[^}]*\}|;[^\r\n]*|\([^)]*\)|[()]|\d+\.+|\$\d+|1/2-1/2|1-0|0-1|\*|[A-Za-z0-9][A-Za-z0-9=+#\-!?]*',re.S)
# Use single-token parentheses, not a flat variation matcher (nested variations).
TOK=re.compile(rb'\{[^}]*\}|;[^\r\n]*|[()]|\d+\.+|\$\d+|1/2-1/2|1-0|0-1|\*|[A-Za-z0-9][A-Za-z0-9=+#\-!?]*',re.S)
SAN=re.compile(rb'(?:[KQRBN]?[a-h]?[1-8]?x?[a-h][1-8](?:=[QRBN])?|O-O(?:-O)?|0-0(?:-0)?)(?:[+#])?[!?]*$')
def sha(p):
 h=hashlib.sha256()
 with p.open('rb') as f:
  for b in iter(lambda:f.read(1<<20),b''):h.update(b)
 return h.hexdigest()
def records(lines):
 buf=[]
 for line in lines:
  if line.startswith(b'[Event ') and buf:
   yield b''.join(buf);buf=[]
  if not buf and not line.strip():continue
  buf.append(line)
 if buf:yield b''.join(buf)
def counts(g):
 lines=g.splitlines()
 text=b'\n'.join(x for x in lines if not x.startswith(b'[') and not x.startswith(b'%'))
 depth=n=alln=0;result=None
 for m in TOK.finditer(text):
  t=m.group()
  if t==b'(':depth+=1
  elif t==b')':depth-=1;assert depth>=0
  elif t in (b'1-0',b'0-1',b'1/2-1/2',b'*'):
   if depth==0:result=t
  elif SAN.fullmatch(t):
   alln+=1;n+=depth==0
  elif t[:1] not in (b'{',b';',b'$') and not re.fullmatch(rb'\d+\.+',t):
   raise ValueError('unrecognized export token')
 assert depth==0 and result is not None
 tag=re.search(rb'^\[Result "([^"]+)"\]',g,re.M)
 assert tag and result==tag.group(1)
 return n,alln
def main():
 a=argparse.ArgumentParser();a.add_argument('name');a.add_argument('--work',type=pathlib.Path,required=True);a.add_argument('--cbvault',type=pathlib.Path,required=True);a.add_argument('--cli',type=pathlib.Path);x=a.parse_args()
 d=x.work;d.mkdir(parents=True,exist_ok=True);p=d/'input.pgn';arc=d/'source.zst'
 if x.name in SOURCES:
  month,n,total,digest,expected=SOURCES[x.name];url=f'https://database.lichess.org/standard/lichess_db_standard_rated_{month}.pgn.zst'
  subprocess.run(['curl','-fsSL','--retry','3','-o',str(arc),url],check=True)
  assert sha(arc)==digest
  proc=subprocess.Popen(['zstd','-dc',str(arc)],stdout=subprocess.PIPE)
  count=0
  with p.open('wb') as f:
   for g in records(proc.stdout):
    count+=1
    if count<=n:f.write(g)
  assert proc.wait()==0 and count==total and sha(p)==expected
  source=dict(url=url,archive_sha256=digest,publisher_games=total)
 else:
  tier=x.name.removeprefix('cbvault-');m=json.loads((x.cbvault/'scripts/bench-corpus/native-manifest.json').read_text())['tiers'][tier]
  url=m['url'];digest=m['sha256'];n=m['games']
  subprocess.run(['curl','-fsSL','--retry','3','-o',str(arc),url],check=True);assert sha(arc)==digest
  native=d/'native'
  subprocess.run(['python3',str(x.cbvault/'scripts/bench-corpus/native-fixtures.py'),str(arc),digest,m['stem'],str(native)],check=True,stdout=subprocess.DEVNULL)
  db=list(native.rglob(m['stem']+'.cbh'));assert len(db)==1
  subprocess.run([str(x.cli),'pgn',str(db[0]),str(p),'--threads','1'],check=True)
  # Current exact release output can differ from earlier frozen export hashes.
  # Require match before treating it as the previously qualified corpus.
  assert sha(p)==m['export_sha256']['cbh'], 'CBVault export hash mismatch'
  source=dict(url=url,archive_sha256=digest,publisher_games=n,manifest_mainline=m['mainline_plies'],manifest_all=m['all_plies'])
 count=plies=allp=0;fp=14695981039346656037
 with p.open('rb') as f:
  for g in records(f):
   z,allz=counts(g);count+=1;plies+=z;allp+=allz;fp=((fp^z)*1099511628211)&MASK
 assert count==n
 if 'manifest_mainline' in source:assert plies==source['manifest_mainline'] and allp==source['manifest_all']
 out=dict(name=x.name,source=source,sha256=sha(p),bytes=p.stat().st_size,games=count,plies=plies,all_plies=allp,fingerprint=fp)
 (d/'corpus.json').write_text(json.dumps(out,indent=2)+'\n');print(out)
if __name__=='__main__':main()
