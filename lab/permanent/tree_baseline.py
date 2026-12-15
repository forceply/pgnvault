"""Pretokenized branch replay; frozen independent historical cross-engine digests."""
import argparse
import hashlib
import json
import pathlib
import subprocess
import time
from paired import sha,write,run
from semantic_baseline import ROOT,PIN,records,TOK,SAN
HIST=ROOT.parents[1]/'docs/qualification/evidence/49497072618'

def historical(name):
    rows=[]
    for path in HIST.glob('*/semantic.json'):
        r=json.loads(path.read_text())
        if r['corpus']['name']!=name: continue
        assert r['status']=='exact-move-stream-parity'
        digests={v['sha256'] for v in r['raw']}
        assert len(digests)==1
        rows.append((r['corpus']['sha256'],r['token_sha256'],digests.pop(),r['corpus']['games'],r['corpus']['all_plies'],r['branches']))
    assert len(rows)==2 and len(set(rows))==1
    return rows[0]

def prepare(corpus,tokens):
    games=plies=branches=0
    with corpus.open('rb') as f,tokens.open('wb') as o:
        for g in records(f):
            if b'\n[FEN ' in g: raise ValueError('nonstandard start')
            depth=0; ss=[]
            text=b'\n'.join(x for x in g.splitlines() if not x.startswith((b'[',b'%')))
            for m in TOK.finditer(text):
                t=m.group()
                if t==b'(': depth+=1; branches+=1;ss.append(t)
                elif t==b')': depth-=1;ss.append(t)
                elif SAN.fullmatch(t): ss.append(t.rstrip(b'!?'));plies+=1
                if depth<0: raise ValueError('unmatched variation')
            if depth: raise ValueError('unclosed variation')
            o.write(b' '.join(ss)+b'\n');games+=1
    return games,plies,branches

def fixtures(exe,work):
    cases=json.loads((ROOT/'tree_fixtures.json').read_text())
    observations=[]
    for c in cases:
        p=work/'fixture.txt';p.write_text(('\t'.join(c[k] for k in ('variant','fen','san')) if c['mode']=='tree-fen-fixture' else c['san'])+'\n')
        x=subprocess.run([str(exe),c['mode'],str(p)],capture_output=True,timeout=15)
        if 'expected_hex' in c:
            actual=x.stdout.hex();expected=c['expected_hex']
        else:
            actual=x.stdout.decode().splitlines();expected=c['expected']
        observations.append(dict(name=c['name'],exit=x.returncode,actual=actual,expected=expected,exact=x.returncode==0 and actual==expected))
    write(work/'fixtures.json',observations)
    return all(x['exact'] for x in observations)

def framed_identity(path):
    """Decode tagged output and project to the frozen null-free historical stream."""
    h=hashlib.sha256();games=plies=branches=depth=0;last=None
    with path.open('rb') as f:
        while tag:=f.read(1):
            last=tag
            if tag==b'\x00':
                word=f.read(2)
                if len(word)!=2 or word in (b'\xfd\xff',b'\xfe\xff',b'\xff\xff'):
                    raise ValueError('invalid historical-profile move word')
                h.update(word);plies+=1
            elif tag==b'\x01':
                h.update(b'\xfd\xff');branches+=1;depth+=1
            elif tag==b'\x02':
                depth-=1
                if depth<0:raise ValueError('unmatched branch close')
                h.update(b'\xfe\xff')
            elif tag==b'\x03':
                if depth:raise ValueError('game ended within branch')
                h.update(b'\xff\xff');games+=1
            else:raise ValueError('unknown event tag')
        if depth or last not in (None,b'\x03'):raise ValueError('unterminated game')
    return dict(legacy_sha256=h.hexdigest(),games=games,plies=plies,branches=branches)

def framed_check(exe,tokens,work,gold,games,plies,branches):
    dest=work/'framed.bin'
    with dest.open('wb') as f:
        x=subprocess.run([str(exe),'tree-framed',str(tokens)],stdout=f,timeout=300)
    observed=framed_identity(dest)
    expected=dict(legacy_sha256=gold,games=games,plies=plies,branches=branches)
    result=dict(exit=x.returncode,observed=observed,expected=expected,framed_sha256=sha(dest),framed_bytes=dest.stat().st_size,exact=x.returncode==0 and observed==expected and dest.stat().st_size==3*plies+2*branches+games)
    write(work/'framed.json',result)
    dest.unlink()
    return result['exact']

def main():
    p=argparse.ArgumentParser()
    p.add_argument('name',choices=['lichess-100k','cbvault-rich','cbvault-extreme'])
    for name in ('corpus','work'):p.add_argument(name,type=pathlib.Path)
    a=p.parse_args();work=a.work.resolve();work.mkdir(parents=True,exist_ok=True)
    corpus_hash,token_hash,gold,games,plies,branches=historical(a.name)
    if sha(a.corpus)!=corpus_hash: raise ValueError('corpus hash mismatch')
    tokens=work/'san.txt';start=time.perf_counter_ns()
    if prepare(a.corpus,tokens)!=(games,plies,branches) or sha(tokens)!=token_hash: raise ValueError('token oracle mismatch')
    prep=time.perf_counter_ns()-start
    plan=dict(schema=1,required=[]);cmds={};builds=[];ok=True
    for role in ('A','A2'):
        d=work/role;d.mkdir()
        subprocess.run(['cargo','build','--release','--locked','--manifest-path',str(ROOT/'semantic/Cargo.toml'),'--target-dir',str(d/'target')],check=True)
        exe=d/'target/release/gigachess-san-lab'
        ok=fixtures(exe,d) and ok
        ok=framed_check(exe,tokens,d,gold,games,plies,branches) and ok
        cmds[role]=[str(exe),'tree']
        plan['required'].append(dict(id=role,role=role,profile='P5-pretokenized-standard-variation-moves2',comparator='gigachess-historical',pin=PIN,corpus_sha256=token_hash,expected_sha256=gold,rounds=6))
        builds.append(dict(role=role,executable_sha256=sha(exe)))
    write(work/'plan.json',plan)
    write(work/'build.json',dict(pin=PIN,builds=builds,toolchain=subprocess.check_output(['rustc','-vV'],text=True),lock_sha256=sha(ROOT/'semantic/Cargo.lock'),source_corpus_sha256=corpus_hash,token_preparation_ns=prep,token_bytes=tokens.stat().st_size,branches=branches,expected_source='historical cross-engine receipts 49497072618'))
    return int(not (run(plan,cmds,tokens,work/'receipt.json') and ok))
if __name__=='__main__':raise SystemExit(main())
