"""Q3 root continuation statistics and first two ID pages, exact projection."""
import argparse
from collections import defaultdict
import hashlib
import json
import pathlib
import re
import shlex
import subprocess
import time
from paired import sha,write,run
from writer_baseline import PIN,member_snapshot
from lexical_oracle import tag,records
from semantic_baseline import prepare
ROOT=pathlib.Path(__file__).resolve().parent

def root_word(san):
    # At the standard initial position only a pawn push or knight move is legal.
    # This oracle does not use the candidate's chess engine or search code.
    if re.fullmatch(rb'[a-h][34]',san):
        file=san[0]-97; rank=san[1]-49
        return (8+file)|((8*rank+file)<<6)
    table={b'Na3':(1,16),b'Nc3':(1,18),b'Nf3':(6,21),b'Nh3':(6,23)}
    if san not in table:raise ValueError('invalid standard first SAN: '+repr(san))
    f,t=table[san]
    return f|(t<<6)

def expected(pgn,tokens):
    buckets=defaultdict(lambda:[0]*7);rows=[];count=0
    score={b'1-0':1,b'0-1':2,b'1/2-1/2':3,b'*':5}
    with pgn.open('rb') as f,tokens.open('rb') as t:
        for count,g in enumerate(records(f),1):
            line=t.readline()
            if not line:raise ValueError('missing token game')
            sans=line.split()
            word=root_word(sans[0]) if sans else None
            headers={}
            for h in g.splitlines():
                if not h.startswith(b'['):break
                m=tag.fullmatch(h)
                if not m:raise ValueError('invalid header')
                headers[m[1]]=m[2]
            if b'FEN' in headers:raise ValueError('nonstandard start')
            b=buckets[word];b[0]+=1;b[score[headers[b'Result']]]+=1
            if count<=50:rows.append((1 if count<=25 else 2,count,0,word))
        if t.readline():raise ValueError('extra token games')
    def label(x):return 'terminal' if x is None else f'{x:04x}'
    lines=[f'total\t{count}']
    for word,b in sorted(buckets.items(),key=lambda kv:-1 if kv[0] is None else kv[0]):
        lines.append('\t'.join(['bucket',label(word),*map(str,b)]))
    lines += [f'row\t{page}\t{i}\t{ply}\t{label(w)}' for page,i,ply,w in rows]
    return ('\n'.join(lines)+'\n').encode()

def main():
    p=argparse.ArgumentParser()
    p.add_argument('tier',choices=['smoke','rich'])
    for n in ('cbvault','work'):p.add_argument(n,type=pathlib.Path)
    a=p.parse_args();cb=a.cbvault.resolve();work=a.work.resolve();work.mkdir(parents=True,exist_ok=True)
    if subprocess.check_output(['git','-C',str(cb),'rev-parse','HEAD'],text=True).strip()!=PIN:raise ValueError('revision')
    tier=json.loads((cb/'scripts/bench-corpus/native-manifest.json').read_text())['tiers'][a.tier]
    archive=work/'source.tar.zst';native=work/'native'
    subprocess.run(['curl','-fsSL','--retry','3','-o',str(archive),tier['url']],check=True)
    if sha(archive)!=tier['sha256']:raise ValueError('archive hash')
    extracted=json.loads(subprocess.check_output(['python3',str(cb/'scripts/bench-corpus/native-fixtures.py'),str(archive),tier['sha256'],tier['stem'],str(native)],text=True))
    snapshot=member_snapshot(native)
    if snapshot!=extracted or snapshot!=tier['members']:raise ValueError('members')
    if tier['slots']['cbh']!=tier['games']:raise ValueError('dense classic scope')
    db=native/(tier['stem']+'.cbh')
    desc=work/'input.json';write(desc,dict(archive_sha256=tier['sha256'],members=snapshot))
    # Add only our original example, not modify any existing source.
    example=cb/'crates/cbvault/examples/pgnvault_lab_opening.rs'
    if example.exists():raise ValueError('example already exists')
    example.write_bytes((ROOT/'adapters/opening.rs').read_bytes())
    exes={}
    for role in ('A','A2'):
        d=work/role;d.mkdir()
        subprocess.run(['cargo','build','--release','--locked','--manifest-path',str(cb/'Cargo.toml'),'-p','cbvault','--example','pgnvault_lab_opening','--target-dir',str(d/'target')],check=True)
        exes[role]=d/'target/release/examples/pgnvault_lab_opening'
    subprocess.run(['cargo','build','--release','--locked','--manifest-path',str(cb/'Cargo.toml'),'-p','cbvault-cli','--target-dir',str(work/'A/target')],check=True)
    pgn=work/'oracle.pgn'
    with pgn.open('wb') as f:subprocess.run([str(work/'A/target/release/cbvault'),'pgn',str(db),'--threads','1'],stdout=f,check=True)
    if sha(pgn)!=tier['export_sha256']['cbh']:raise ValueError('oracle export')
    tokens=work/'san.txt'
    if prepare(pgn,tokens)[0]!=tier['games']:raise ValueError('game count')
    gold=expected(pgn,tokens);(work/'expected.txt').write_bytes(gold)
    digest=hashlib.sha256(gold).hexdigest()
    plan=dict(schema=1,required=[]);cmds={}
    for role,exe in [('A',exes['A']),('A2',exes['A2']),('B',exes['A'])]:
        mode='prepared' if role=='B' else 'ordinary'
        wrapper=work/('run-'+role);wrapper.write_text('#!/bin/bash\nset -euo pipefail\nexec '+shlex.join([str(exe),mode,str(db)])+'\n');wrapper.chmod(0o755)
        cmds[role]=[str(wrapper)]
        plan['required'].append(dict(id=role,role=role,profile='Q3-root-count-score-buckets-two-id-pages',comparator='cbvault-historical',pin=PIN,mode=mode,corpus_sha256=sha(desc),expected_sha256=digest,rounds=6))
    # Untimed correctness preflight, retaining separately reported preparation
    # and retained-byte diagnostics. Never substitute this for paired timing.
    preflight=[]
    for mode in ('ordinary','prepared'):
        proc=subprocess.run([str(exes['A']),mode,str(db)],capture_output=True,timeout=300)
        preflight.append(dict(mode=mode,exit=proc.returncode,exact=proc.stdout==gold,diagnostics=proc.stderr.decode(errors='replace')[:1000]))
    write(work/'preflight.json',preflight)
    if not all(x['exit']==0 and x['exact'] for x in preflight):raise ValueError('opening preflight parity failed')
    hashes={k:sha(v) for k,v in exes.items()}
    wrapper_hashes={k:sha(v[0]) for k,v in cmds.items()}
    write(work/'plan.json',plan)
    write(work/'build.json',dict(pin=PIN,lock_sha256=sha(cb/'Cargo.lock'),adapter_sha256=sha(example),binary_sha256=hashes,wrapper_sha256=wrapper_hashes,invocations={r:dict(binary_role='A' if r=='B' else r,mode='prepared' if r=='B' else 'ordinary') for r in cmds},compiler=subprocess.check_output(['rustc','-vV'],text=True),oracle_pgn_sha256=sha(pgn),token_sha256=sha(tokens)))
    ok=run(plan,cmds,desc,work/'receipt.json',timeout=300)
    ok=ok and snapshot==member_snapshot(native) and all(sha(v)==hashes[k] for k,v in exes.items()) and all(sha(v[0])==wrapper_hashes[k] for k,v in cmds.items())
    write(work/'status.json',dict(passed=ok))
    return int(not ok)
if __name__=='__main__':raise SystemExit(main())
