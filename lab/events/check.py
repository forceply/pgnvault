"""Exact ordered lexical payload checks; canonical export oracle plus curated fixtures."""
import pathlib,sys,re,subprocess,struct,hashlib,json
sys.path.insert(0,str(pathlib.Path(__file__).resolve().parents[1]))
from corpus import records,TOK,SAN,sha
exe,c,e=map(pathlib.Path,sys.argv[1:4]);e.mkdir(parents=True,exist_ok=True)
tag=re.compile(rb'^\[([A-Za-z0-9_]+)\s+"((?:\\.|[^"\\])*)"\s*\]\s*$')
def frame(k,v=b''):return k+struct.pack('<I',len(v))+v
def canonical(g):
 # The corpus is a known canonical export, not arbitrary PGN.
 lines=g.splitlines();text=[]
 for l in lines:
  if l.startswith(b'['):
   m=tag.fullmatch(l)
   if not m:raise ValueError('noncanonical tag')
   yield frame(b'T',m[1]);yield frame(b'V',m[2])
  else:text.append(l)
 for m in TOK.finditer(b'\n'.join(text)):
  t=m.group()
  if t in (b'(',b')'):yield frame(t)
  elif t.startswith((b'{',b';')):yield frame(b'C',t)
  elif t.startswith(b'$'):yield frame(b'N',t)
  elif t in (b'1-0',b'0-1',b'1/2-1/2',b'*'):yield frame(b'R',t)
  elif SAN.fullmatch(t):yield frame(b'M',t)
  elif not re.fullmatch(rb'\d+\.+',t):raise ValueError('unrecognized canonical token')
# Curated byte sequences and explicit expected events, including non-UTF8.
fixtures=[
 ('escaped-tag',b'[Event "a\\"b\\\\c"]\n\n1. e4 *\n',[(b'T',b'Event'),(b'V',b'a\\"b\\\\c'),(b'M',b'e4'),(b'R',b'*')]),
 ('nested-rav',b'1. e4! (1. d4 (1. c4) d5) e5 $2 2. Nf3 *',[(b'M',b'e4!'),(b'(',b''),(b'M',b'd4'),(b'(',b''),(b'M',b'c4'),(b')',b''),(b'M',b'd5'),(b')',b''),(b'M',b'e5'),(b'N',b'$2'),(b'M',b'Nf3'),(b'R',b'*')]),
 ('comments',b'1. e4 {a [%clk 0:01:02]} e5 ;line comment\n2. Nf3 *',[(b'M',b'e4'),(b'C',b'{a [%clk 0:01:02]}'),(b'M',b'e5'),(b'C',b';line comment'),(b'M',b'Nf3'),(b'R',b'*')]),
 ('crlf',b'[Event "E"]\r\n\r\n1. e4 e5 *\r\n',[(b'T',b'Event'),(b'V',b'E'),(b'M',b'e4'),(b'M',b'e5'),(b'R',b'*')]),
 ('non-utf8',b'[Event "caf\xe9"]\n\n1. e4 {caf\xe9} *',[(b'T',b'Event'),(b'V',b'caf\xe9'),(b'M',b'e4'),(b'C',b'{caf\xe9}'),(b'R',b'*')]),
 ('long-comment',b'1. e4 {'+b'x'*100000+b'} *',[(b'M',b'e4'),(b'C',b'{'+b'x'*100000+b'}'),(b'R',b'*')]),
 ('promotion-castle',b'1. O-O O-O-O 2. a8=Q+ h1=N *',[(b'M',b'O-O'),(b'M',b'O-O-O'),(b'M',b'a8=Q+'),(b'M',b'h1=N'),(b'R',b'*')]),
 ('two-games',b'1. e4 *\n\n1. d4 *',[(b'M',b'e4'),(b'R',b'*'),(b'M',b'd4'),(b'R',b'*')]),
]
out={'scope':'raw lexical payload contract; not legal replay, general PGN conformance or timing. All mismatches retained. Canonical-export oracle uses known line layout, not arbitrary input.', 'fixtures':[], 'corpus':None}
def save():(e/'events.json').write_text(json.dumps(out,indent=2)+'\n')
for name,data,expected in fixtures:
 p=c/'fixture.pgn';p.write_bytes(data);x=subprocess.run([str(exe),str(p)],capture_output=True,timeout=10)
 b=b''.join(frame(k,v) for k,v in expected)
 out['fixtures'].append(dict(name=name,exit=x.returncode,expected_sha256=hashlib.sha256(b).hexdigest(),actual_sha256=hashlib.sha256(x.stdout).hexdigest(),expected_bytes=len(b),actual_bytes=len(x.stdout),status='exact' if not x.returncode and x.stdout==b else 'mismatch'))
 save()
# Corpus output is streamed into file, then hashed; no huge Python output capture.
h=hashlib.sha256();count=0
with (c/'input.pgn').open('rb') as f:
 for g in records(f):
  for v in canonical(g):h.update(v);count+=len(v)
dest=c/'actual.events'
with dest.open('wb') as f:
 x=subprocess.run([str(exe),str(c/'input.pgn')],stdout=f,stderr=subprocess.DEVNULL,timeout=240)
actual=sha(dest)
out['corpus']=dict(source=json.loads((c/'corpus.json').read_text()),exit=x.returncode,expected_sha256=h.hexdigest(),actual_sha256=actual,expected_bytes=count,actual_bytes=dest.stat().st_size,status='exact' if not x.returncode and actual==h.hexdigest() else 'mismatch')
dest.unlink();save()
print(out['corpus']['status'],[(x['name'],x['status']) for x in out['fixtures']],flush=True)
