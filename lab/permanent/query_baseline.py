"""Q0 historical CBH metadata and range retrieval; independent canonical PGN oracle."""
import argparse
import hashlib
import json
import pathlib
import re
import shlex
import subprocess
import sys
import time
from paired import sha,write,run
from writer_baseline import member_snapshot,PIN
sys.path.insert(0,str(pathlib.Path(__file__).resolve().parents[1]))
from corpus import records
from lexical_oracle import tag

def oracle(path):
    out={k:[] for k in ('white-wins','draws','black-wins','draws-2013')}
    digest=hashlib.sha256(); count=0
    with path.open('rb') as f:
        for count,g in enumerate(records(f),1):
            headers={}
            for line in g.splitlines():
                if not line.startswith(b'['):break
                m=tag.fullmatch(line)
                if not m:raise ValueError('noncanonical header')
                headers[m[1]]=m[2]
            result=headers[b'Result']
            for name,value in [('white-wins',b'1-0'),('draws',b'1/2-1/2'),('black-wins',b'0-1')]:
                if result==value:out[name].append(count)
            if result==b'1/2-1/2' and headers[b'Date'].startswith(b'2013.'):out['draws-2013'].append(count)
            if count<=16:digest.update(g)
    return count,out,digest.hexdigest()

def ids_hash(ids):
    return hashlib.sha256(b''.join(str(i).encode()+b'\n' for i in ids)).hexdigest()

def main():
    p=argparse.ArgumentParser()
    p.add_argument('tier',choices=['smoke','rich'])
    for n in ('cbvault','work'):p.add_argument(n,type=pathlib.Path)
    p.add_argument('--advanced-oracle',type=pathlib.Path)
    a=p.parse_args();work=a.work.resolve();work.mkdir(parents=True,exist_ok=True);cb=a.cbvault.resolve()
    if subprocess.check_output(['git','-C',str(cb),'rev-parse','HEAD'],text=True).strip()!=PIN:raise ValueError('wrong source revision')
    tier=json.loads((cb/'scripts/bench-corpus/native-manifest.json').read_text())['tiers'][a.tier]
    archive=work/'source.tar.zst';native=work/'native';t=time.perf_counter_ns()
    subprocess.run(['curl','-fsSL','--retry','3','-o',str(archive),tier['url']],check=True)
    if sha(archive)!=tier['sha256']:raise ValueError('archive hash')
    extracted=json.loads(subprocess.check_output(['python3',str(cb/'scripts/bench-corpus/native-fixtures.py'),str(archive),tier['sha256'],tier['stem'],str(native)],text=True))
    snapshot=member_snapshot(native)
    if extracted!=snapshot or any(snapshot.get(k)!=v for k,v in tier['members'].items()):raise ValueError('native input mismatch')
    prep=time.perf_counter_ns()-t
    # Classic slots are dense, with one game per slot. Do not infer 2CBH ID mapping.
    if tier['slots']['cbh']!=tier['games']:raise ValueError('classic dense-ID contract not met')
    db=native/(tier['stem']+'.cbh')
    descriptor=work/'input.json';write(descriptor,dict(archive_sha256=tier['sha256'],members=snapshot,games=tier['games'],format='cbh'))
    exes={}
    for role in ('A','A2'):
        d=work/role;d.mkdir()
        subprocess.run(['cargo','build','--release','--locked','--manifest-path',str(cb/'Cargo.toml'),'-p','cbvault-cli','--target-dir',str(d/'target')],check=True)
        exes[role]=d/'target/release/cbvault'
    hashes={k:sha(v) for k,v in exes.items()}
    pgn=work/'oracle.pgn'
    # Historical manifest, not the candidate, determines whether canonical export is admissible.
    with pgn.open('wb') as f:
        subprocess.run([str(exes['A']),'pgn',str(db),'--threads','1'],stdout=f,check=True)
    if sha(pgn)!=tier['export_sha256']['cbh']:raise ValueError('oracle PGN mismatch')
    count,ids,retrieval=oracle(pgn)
    if count!=tier['games']:raise ValueError('oracle count mismatch')
    specs=[(name,['search',str(db),'--threads','1','--ids-only','--limit','0','--result',result],ids_hash(ids[name])) for name,result in [('white-wins','1-0'),('draws','1/2'),('black-wins','0-1')]]
    specs.append(('draws-2013',['search',str(db),'--threads','1','--ids-only','--limit','0','--result','1/2','--year','2013-2013'],ids_hash(ids['draws-2013'])))
    specs.append(('white-wins-page32',['search',str(db),'--threads','1','--ids-only','--limit','32','--result','1-0'],ids_hash(ids['white-wins'][:32])))
    specs.append(('retrieve-first16',['pgn',str(db),'--threads','1','--from','1','--to','16'],retrieval))
    if a.advanced_oracle:
        from semantic_baseline import prepare
        tokens=work/'san.txt'
        if prepare(pgn,tokens)[0]!=count:raise ValueError('semantic token count mismatch')
        advanced={
            'Q1-bh7':['--look-for','Bh7'],
            'Q1-nf3-pe5-persist':['--look-for','Nf3 pe5','--length','2'],
            'Q2-queenless':['--white-material','Q0','--black-material','Q0'],
            'Q2-white-doubled':['--white-pawns','doubled'],
            'Q2-queenless-and-nf3':['--white-material','Q0','--black-material','Q0','--look-for','Nf3'],
        }
        memberships={k:[] for k in advanced}
        oracle_exe=a.advanced_oracle.resolve()
        with subprocess.Popen([str(oracle_exe),str(tokens)],stdout=subprocess.PIPE,text=True) as proc:
            for line in proc.stdout:
                key,i=line.rstrip('\n').split('\t');i=int(i)
                if not 1<=i<=count or memberships[key] and memberships[key][-1]>=i:raise ValueError('invalid independent membership')
                memberships[key].append(i)
            if proc.wait():raise ValueError('independent replay failed')
        specs=[(k,['search',str(db),'--threads','1','--ids-only','--limit','0',*args],ids_hash(memberships[k])) for k,args in advanced.items()]
        write(work/'semantic-oracle.json',dict(sha256=sha(oracle_exe),token_sha256=sha(tokens),counts={k:len(v) for k,v in memberships.items()},scope='independent Disservin board replay; standard mainline only; fragment, persistence and material predicates'))
        ids=memberships
    write(work/'expected.json',dict(counts={k:len(v) for k,v in ids.items()},digests={n:h for n,_,h in specs},scope='dense classic CBH IDs; mainline predicate membership' if a.advanced_oracle else 'dense classic CBH IDs; first-page IDs only; byte-exact first16 canonical export'))
    write(work/'build.json',dict(pin=PIN,lock_sha256=sha(cb/'Cargo.lock'),compiler=subprocess.check_output(['rustc','-vV'],text=True),binary_sha256=hashes,verified_input_preparation_ns=prep))
    failures=[]
    for name,args,gold in specs:
        d=work/name;d.mkdir();plan=dict(schema=1,required=[]);cmds={}
        for role,exe in exes.items():
            wrapper=d/role;wrapper.write_text('#!/bin/bash\nset -euo pipefail\nexec '+shlex.join([str(exe),*args])+'\n');wrapper.chmod(0o755)
            cmds[role]=[str(wrapper)]
            plan['required'].append(dict(id=role,role=role,profile=name if a.advanced_oracle else 'Q0-'+name,comparator='cbvault-historical',pin=PIN,corpus_sha256=sha(descriptor),expected_sha256=gold,rounds=6))
        write(d/'plan.json',plan)
        if not run(plan,cmds,descriptor,d/'receipt.json'):failures.append(name)
    if member_snapshot(native)!=snapshot or any(sha(v)!=hashes[k] for k,v in exes.items()):failures.append('input-or-executable-mutated')
    write(work/'status.json',dict(errors=failures))
    return int(bool(failures))
if __name__=='__main__':raise SystemExit(main())
