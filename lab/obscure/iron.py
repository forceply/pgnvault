"""Exercise upstream NativeUncheckedVisitor with python-chess reader, not standalone Rust."""
import sys,io,time,json
import chess.pgn
from iron_pgn_parser.classes import NativeUncheckedVisitor
class Counter(NativeUncheckedVisitor):
 def __init__(self):super().__init__();self.n=0
 def begin_game(self):self.n=0;return super().begin_game()
 def begin_variation(self):return chess.pgn.SKIP
 def visit_move(self,board,move):super().visit_move(board,move);self.n+=1
 def handle_error(self,error):raise error
 def result(self):return self.n
with open(sys.argv[1],encoding='utf-8') as f: data=f.read()
f=io.StringIO(data);g=p=0;fp=14695981039346656037;t=time.perf_counter_ns()
while (n:=chess.pgn.read_game(f,Visitor=Counter)) is not None:
 g+=1;p+=n;fp=((fp^n)*1099511628211)&((1<<64)-1)
print(json.dumps(dict(games=g,plies=p,errors=0,fingerprint=fp,ns=time.perf_counter_ns()-t)))
