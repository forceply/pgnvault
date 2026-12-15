# SPDX-License-Identifier: GPL-3.0-or-later
# Oracle adapter, not a production dependency.
import io,json,sys,time
import chess.pgn
class Counter(chess.pgn.BaseVisitor):
    def __init__(self):self.n=0
    def visit_move(self,board,move):self.n+=1
    def begin_variation(self):return chess.pgn.SKIP
    def handle_error(self,error):raise error
    def result(self):return self.n
with open(sys.argv[1],encoding='utf-8') as f: data=f.read()
f=io.StringIO(data);g=p=0;fp=14695981039346656037
t=time.perf_counter_ns()
while (n:=chess.pgn.read_game(f,Visitor=Counter)) is not None:
    g+=1;p+=n;fp=((fp^n)*1099511628211)&((1<<64)-1)
print(json.dumps(dict(games=g,plies=p,errors=0,fingerprint=fp,ns=time.perf_counter_ns()-t)))
