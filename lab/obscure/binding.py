"""Documented Python binding API. Measure preparation separately."""
import sys,time,json,pathlib
sys.path.insert(0,str(pathlib.Path(__file__).resolve().parents[1]))
from corpus import records
from rust_pgn_reader_python_binding import parse_games_from_strings
a=time.perf_counter_ns()
with open(sys.argv[1],'rb') as f:
 games=[g.decode('utf-8') for g in records(f)]
prep=time.perf_counter_ns()-a
t=time.perf_counter_ns()
r=parse_games_from_strings(games,num_threads=int(sys.argv[2]),store_comments=False,store_legal_moves=False)
parsed=time.perf_counter_ns()-t
n=p=0;fp=14695981039346656037
for game in r:
 k=len(game);n+=1;p+=k;fp=((fp^k)*1099511628211)&((1<<64)-1)
print(json.dumps(dict(games=n,plies=p,errors=0,fingerprint=fp,ns=parsed,prepare_ns=prep,enumerate_ns=time.perf_counter_ns()-t-parsed)))
