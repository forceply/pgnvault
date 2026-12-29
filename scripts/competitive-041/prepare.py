import hashlib,pathlib,subprocess,sys
root=pathlib.Path(sys.argv[1]);tier=sys.argv[2];n=100000 if tier=='100k' else 1000000
name='2013-01' if tier=='100k' else '2014-09';arc=root/'source.zst'
expected_arc={'100k':'aa40b3671fa3cf1072eb182892cd90b0e1e003a4a5943492f64b77e7f3fd1635','1m':'238085acf009cff4d3c31a2e3bfd4f5a544edd8b1b5dd247a974943c0168176b'}[tier]
expected_pgn={'100k':'ff6a03c8e83a3727babc5064979edbee395502b14347f37922e97dbf62f42e3a','1m':'b863999f07032466ad3e2c58145a4925199075e0a67e32a5df4eb343705d869f'}[tier]
subprocess.run(['curl','-fsSL','--retry','3','-o',str(arc),f'https://database.lichess.org/standard/lichess_db_standard_rated_{name}.pgn.zst'],check=True)
def sha(p):
 with p.open('rb') as f:return hashlib.file_digest(f,'sha256').hexdigest()
assert sha(arc)==expected_arc
p=subprocess.Popen(['zstd','-dc',str(arc)],stdout=subprocess.PIPE);count=0;buf=[];parts=[(root/f'real-{i}.pgn').open('wb') for i in range(4)]
with (root/'real.pgn').open('wb') as whole:
 def record():
  global count
  count+=1
  if count<=n:
   raw=b''.join(buf);whole.write(raw);parts[(count-1)//(n//4)].write(raw)
 for line in p.stdout:
  if line.startswith(b'[Event ') and buf:record();buf=[]
  if not buf and not line.strip():continue
  buf.append(line)
 if buf:record()
assert p.wait()==0 and count==({'100k':121332,'1m':1000056}[tier]);[f.close() for f in parts];assert sha(root/'real.pgn')==expected_pgn
arc.unlink()
# Independent synthetic annotated RAV / NAG workload; separately labeled, not real corpus.
# Same total annotated geometry repeated, but changing all names and comments. Standard NAGs only.
with (root/'rich.pgn').open('wb') as f:
 for i in range(25000):
  f.write((f'[Event "Dense {i}"]\n[Site "QualLab"]\n[Date "2026.12.29"]\n[Round "{i}"]\n[White "DenseW{i}"]\n[Black "DenseB{i}"]\n[Result "1-0"]\n\n{{Intro comment line 1\nline 2 for game {i}}} 1. e4! {{Strong center}} (1. d4 $2 {{Queen pawn}} (1. c4?! e5 2. Nc3 Nf6) 1... d5 2. c4 e6) 1... c5 $14 2. Nf3 d6 3. d4 cxd4 4. Nxd4 Nf6 5. Nc3 a6 {{Najdorf {i}}} 1-0\n\n').encode())
import json
(root/'corpus.json').write_text(json.dumps({'tier':tier,'game_count':n,'source':name,'archive_sha256':expected_arc,'files':{x.name:{'sha256':sha(x),'bytes':x.stat().st_size} for x in sorted(root.glob('*.pgn'))},'rich_games':25000},indent=2))
