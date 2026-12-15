import pathlib,subprocess,sys,json
exe=pathlib.Path(sys.argv[1]); out=pathlib.Path(sys.argv[2]); out.mkdir(exist_ok=True)
cases={
 'ordinary': ('1. e4 e5 2. Nf3 Nc6 1-0',4),
 'clock-comment':('1. e4 {[%clk 0:01:00]} e5 2. Nf3 Nc6 1-0',4),
 'variation':('1. e4 (1. d4 d5) e5 2. Nf3 Nc6 1-0',4),
 'numeric-nag':('1. e4 $1 e5 2. Nf3 Nc6 1-0',4),
 'tab':('1. e4\te5 2. Nf3 Nc6 1-0',4),
 'result-in-comment':('1. e4 {earlier game 1-0}\ne5 2. Nf3 Nc6 1-0',4),
 'asterisk-in-comment':('1. e4 {a * b}\ne5 2. Nf3 Nc6 1-0',4),
 'semicolon':('1. e4 ; comment\ne5 2. Nf3 Nc6 1-0',4),
}
results=[]
for name,(body,n) in cases.items():
 p=out/(name+'.pgn');p.write_text('[Event "Independent synthetic"]\n[Result "1-0"]\n\n'+body+'\n\n')
 try:
  r=subprocess.run([str(exe),str(p)],capture_output=True,text=True,timeout=5)
  results.append(dict(case=name,expected_mainline=n,exit=r.returncode,stdout=r.stdout[:2500],stderr=r.stderr[:1000]))
 except subprocess.TimeoutExpired:results.append(dict(case=name,expected_mainline=n,status='timeout'))
(out/'results.json').write_text(json.dumps(results,indent=2)+'\n')
print(json.dumps(results,indent=2))
