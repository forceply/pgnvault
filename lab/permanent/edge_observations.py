import json, pathlib, subprocess, sys, struct
exe=pathlib.Path(sys.argv[1]).resolve()
work=pathlib.Path(sys.argv[2])
work.mkdir(parents=True,exist_ok=True)
def f(k,v=b''):return k+struct.pack('<I',len(v))+v
cases=[
("duplicate-tags",b'[Event "A"]\n[Event "B"]\n\n1. e4 *', [('T',b'Event'),('V',b'A'),('T',b'Event'),('V',b'B'),('M',b'e4'),('R',b'*')],0),
("fen-chess960-lexical",b'[Variant "Chess960"]\n[FEN "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w HAha - 0 1"]\n[SetUp "1"]\n\n1. e4 *',[('T',b'Variant'),('V',b'Chess960'),('T',b'FEN'),('V',b'rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w HAha - 0 1'),('T',b'SetUp'),('V',b'1'),('M',b'e4'),('R',b'*')],0),
("null-extensions",b'1. -- Z0 *',[('M',b'--'),('M',b'Z0'),('R',b'*')],0),
("escape-line",b'% escape\n1. e4 *',[('E',b'% escape'),('M',b'e4'),('R',b'*')],0),
("tab-whitespace",b'1. e4\te5 *',[('M',b'e4'),('M',b'e5'),('R',b'*')],0),
("bom",b'\xef\xbb\xbf1. e4 *',[('M',b'e4'),('R',b'*')],0),
("embedded-nul",b'1. e4 *\x001. d4 *',None,3),
("truncated-comment",b'1. e4 {unfinished',None,3),
("truncated-tag",b'[Event "unfinished',None,3),
("truncated-variation",b'1. e4 (1. d4',None,3),
("unmatched-close",b'1. e4 ) *',None,2),
("missing-result",b'1. e4 e5 ',None,3),
("nag-out-of-range",b'1. e4 $999 *',None,3),
("terminal-semicolon",b'1. e4 * ;end',[('M',b'e4'),('R',b'*'),('C',b';end')],0),
("terminal-escape",b'1. e4 *\n% end',[('M',b'e4'),('R',b'*'),('E',b'% end')],0),
("recovery",b'1. e4 @ *\n\n1. d4 *',[('M',b'e4'),('R',b'*'),('M',b'd4'),('R',b'*')],None),
("one-megabyte-comment",b'1. e4 {'+b'x'*1048576+b'} *',[('M',b'e4'),('C',b'{'+b'x'*1048576+b'}'),('R',b'*')],0),
]
results=[]
for name,data,expected,rc in cases:
 p=work/'fixture.pgn';p.write_bytes(data)
 x=subprocess.run([str(exe),str(p)],capture_output=True,timeout=10)
 expected_bytes=None if expected is None else b''.join(f(k.encode(),v) for k,v in expected)
 result={'case':name,'exit':x.returncode,'expected_exit':rc,'payload_matches':None if expected_bytes is None else x.stdout==expected_bytes,'output_bytes':len(x.stdout),'stderr':x.stderr.decode(errors='replace')[:150]}
 results.append(result)
print(json.dumps(results,indent=2))
