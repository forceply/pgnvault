"""Historical cross-engine move digest replay, plus independent final-FEN fixtures."""
import argparse
import hashlib
import json
import pathlib
import subprocess
import sys
from paired import sha,write,run
sys.path.insert(0,str(pathlib.Path(__file__).resolve().parents[1]))
from corpus import records,TOK,SAN
ROOT=pathlib.Path(__file__).resolve().parent
PIN='gigachess=0.5.1;crate-sha256=22c969da2e614fc4d78290ac210ccd406aa9c7d739896bdca9e9d16819118c5c'
HISTORICAL=ROOT.parents[1]/'docs/research/competitive-evidence/49429740501'
def historical(name):
    matches=[]
    for f in HISTORICAL.glob('*/semantic.json'):
        r=json.loads(f.read_text())
        if r['corpus']['name']==name:
            assert r['status']=='exact-move-stream-parity'
            hashes={s['sha256'] for s in r['raw']}
            assert len(hashes)==1
            matches.append((r['corpus']['sha256'],r['token_sha256'],hashes.pop(),r['corpus']['games'],r['corpus']['plies']))
    assert len(matches)>=2 and len(set(matches))==1
    return matches[0]
def prepare(corpus,tokens):
    games=plies=0
    with corpus.open('rb') as f,tokens.open('wb') as o:
        for g in records(f):
            if b'\n[FEN ' in g: raise ValueError('nonstandard start')
            depth=0;ss=[]
            text=b'\n'.join(x for x in g.splitlines() if not x.startswith((b'[',b'%')))
            for m in TOK.finditer(text):
                t=m.group()
                if t==b'(':depth+=1
                elif t==b')':depth-=1
                elif depth==0 and SAN.fullmatch(t):ss.append(t.rstrip(b'!?'))
            assert depth==0
            o.write(b' '.join(ss)+b'\n');games+=1;plies+=len(ss)
    return games,plies
def fixtures(exe,work):
    cases=json.loads((ROOT/'semantic_fixtures.json').read_text())
    observations=[]
    for c in cases:
        path=work/'fixture.txt'
        path.write_text('\t'.join(c[k] for k in ('variant','fen','san'))+'\n')
        x=subprocess.run([str(exe),'fixture',str(path)],capture_output=True,timeout=15)
        actual=x.stdout.decode().rstrip('\n')
        observations.append(dict(name=c['name'],exit=x.returncode,actual=actual,expected=c['expected'],exact=x.returncode==0 and actual==c['expected']))
    write(work/'fixtures.json',observations)
    return all(x['exact'] for x in observations)
def main():
    p=argparse.ArgumentParser()
    p.add_argument('name',choices=['lichess-25k','lichess-100k','cbvault-rich'])
    for name in ('corpus','work'):p.add_argument(name,type=pathlib.Path)
    a=p.parse_args(); work=a.work.resolve();work.mkdir(parents=True,exist_ok=True)
    corpus_hash,token_hash,gold,games,plies=historical(a.name)
    if sha(a.corpus)!=corpus_hash: raise ValueError('corpus hash mismatch')
    tokens=work/'san.txt'
    import time
    start=time.perf_counter_ns()
    if prepare(a.corpus,tokens)!=(games,plies) or sha(tokens)!=token_hash: raise ValueError('token oracle mismatch')
    prep=time.perf_counter_ns()-start
    plan=dict(schema=1,required=[]);cmds={};builds=[];ok=True
    for role in ('A','A2'):
        d=work/role;d.mkdir()
        subprocess.run(['cargo','build','--release','--locked','--manifest-path',str(ROOT/'semantic/Cargo.toml'),'--target-dir',str(d/'target')],check=True)
        exe=d/'target/release/gigachess-san-lab'
        ok=fixtures(exe,d) and ok
        cmds[role]=[str(exe),'moves']
        plan['required'].append(dict(id=role,role=role,profile='P4-pretokenized-standard-moves2',comparator='gigachess-historical',pin=PIN,corpus_sha256=token_hash,expected_sha256=gold,rounds=6))
        builds.append(dict(role=role,executable_sha256=sha(exe)))
    write(work/'plan.json',plan)
    write(work/'build.json',dict(pin=PIN,builds=builds,toolchain=subprocess.check_output(['rustc','-vV'],text=True),lock_sha256=sha(ROOT/'semantic/Cargo.lock'),source_corpus_sha256=corpus_hash,token_preparation_ns=prep,token_bytes=tokens.stat().st_size,expected_source='historical cross-engine receipts 49429740501'))
    return int(not (run(plan,cmds,tokens,work/'receipt.json') and ok))
if __name__=='__main__': raise SystemExit(main())
