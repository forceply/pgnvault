"""Target low-star and performance-oriented public repo metadata; no implementation source."""
import json,subprocess,datetime,pathlib
out=pathlib.Path('docs/research/obscure-discovery')
queries=[
 'pgn language:Rust stars:0..10 chess in:name,description,readme',
 'pgn parser language:Rust stars:0..20 in:readme',
 'pgn fast language:Rust stars:0..30 in:readme',
 'pgn benchmark language:Rust stars:0..30 in:readme',
 'pgn SIMD language:Rust stars:0..50 in:readme',
 'pgn "zero-copy" language:Rust stars:0..50 in:readme',
 'pgn chess database language:Rust stars:0..20 in:readme',
 'pgn "throughput" language:Rust stars:0..50 in:readme',
 'pgn "parallel" language:Rust stars:0..20 in:readme',
 'pgn chess language:Rust stars:0..5 fork:true',
 'pgn parser stars:0..10 "fast" in:readme language:C++',
 'pgn parser stars:0..10 "fast" in:readme language:C',
 'pgn parser stars:0..10 "fast" in:readme language:Go',
 'pgn parser stars:0..10 "fast" in:readme language:Zig',
 'pgn parser language:Rust license:mit stars:0..50 in:readme',
 'pgn parser language:Rust license:apache-2.0 stars:0..50 in:readme',
 'pgn lexer language:Rust stars:0..50 in:readme',
 'pgn "memmap" language:Rust stars:0..50 in:readme',
 'pgn "memchr" language:Rust stars:0..50 in:readme',
 'pgn "games/sec" language:Rust stars:0..50 in:readme',
 'pgn "million" "import" language:Rust stars:0..30 in:readme',
]
# 8 queries per invocation to respect search endpoint rate limit.
import sys
start=int(sys.argv[1]) if len(sys.argv)>1 else 0
rows=[]
for q in queries[start:start+7]:
 p=subprocess.run(['gh','api','-X','GET','search/repositories','-f','q='+q,'-f','sort=updated','-F','per_page=100'],capture_output=True,text=True,timeout=20)
 row=dict(query=q,date=datetime.datetime.now(datetime.timezone.utc).isoformat(),exit=p.returncode)
 if not p.returncode:
  d=json.loads(p.stdout);row.update(total=d['total_count'],incomplete=d['incomplete_results'],items=[{k:x.get(k) for k in ['full_name','description','language','license','stargazers_count','fork','archived','pushed_at','default_branch']} for x in d['items']])
 else:row['error']=p.stderr[:1000]
 rows.append(row);print(q,row.get('total'),len(row.get('items',[])),row.get('error',''),flush=True)
(out/f'search-{start}.json').write_text(json.dumps(rows,indent=2)+'\n')
