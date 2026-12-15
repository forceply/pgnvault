"""Pinned permissive comparator calibration. Canonical exports only; no production imports."""
import argparse
import hashlib
import json
import pathlib
import subprocess
from paired import sha,write,run
from lexical_oracle import canonical,records,statistics,fixtures,frame
CORPORA=json.loads(pathlib.Path(__file__).with_name("corpora.json").read_text())["corpora"]

PIN='aee93c2a915abb5446178aba3a3ee338b5196336'
HEADER='95e96a05463c30d7326d6594ce730a6c6942a9d9c576645cc1d2aece14908982'
def main():
    p=argparse.ArgumentParser()
    p.add_argument('name',choices=CORPORA)
    for name in ('corpus','minipgn','work'): p.add_argument(name,type=pathlib.Path)
    a=p.parse_args(); corpus=a.corpus.resolve(); work=a.work.resolve(); work.mkdir(parents=True,exist_ok=True)
    if sha(corpus)!=CORPORA[a.name]["sha256"]: raise ValueError('corpus mismatch')
    if subprocess.check_output(['git','-C',str(a.minipgn),'rev-parse','HEAD'],text=True).strip()!=PIN or sha(a.minipgn/'mpgn.h')!=HEADER:
        raise ValueError('comparator pin mismatch')
    counters=statistics(corpus)
    if counters['games']!=CORPORA[a.name]['games'] or counters['sans']!=CORPORA[a.name]['all_plies']: raise ValueError('wrong expected count')
    expected_stats=(json.dumps(counters,separators=(',',':'))+'\n').encode()
    h=hashlib.sha256()
    with corpus.open('rb') as f:
        for game in records(f):
            for event in canonical(game): h.update(event)
    expected={'P2':hashlib.sha256(expected_stats).hexdigest(),'P3':h.hexdigest()}
    write(work/'expected.json',dict(counters=counters,digests=expected))
    failures=[]
    builds=[]
    for profile,source in [('P2','minipgn-statistics.c'),('P3','minipgn-events.c')]:
        d=work/profile; d.mkdir()
        plan=dict(schema=1,required=[]);commands={}
        adapter=pathlib.Path(__file__).parent/'adapters'/source
        for role in ('A','A2'):
            b=d/role;b.mkdir();exe=b/'parser'
            subprocess.run(['gcc','-O3','-std=c11','-I'+str(a.minipgn.resolve()),str(adapter),'-o',str(exe)],check=True)
            builds.append(dict(profile=profile,role=role,adapter_sha256=sha(adapter),binary_sha256=sha(exe)))
            commands[role]=[str(exe)]
            plan['required'].append(dict(id=role,role=role,profile=profile+'-canonical-resident',comparator='minipgn',pin=PIN,corpus_sha256=sha(corpus),expected_sha256=expected[profile],rounds=6))
        if profile=='P3':
            observations=[]
            for name,data,events in fixtures:
                f=d/'fixture.pgn';f.write_bytes(data)
                gold=b''.join(frame(k,v) for k,v in events)
                for role,cmd in commands.items():
                    x=subprocess.run([*cmd,str(f)],capture_output=True,timeout=15)
                    exact=x.returncode==0 and x.stdout==gold
                    observations.append(dict(name=name,role=role,exit=x.returncode,expected_sha256=hashlib.sha256(gold).hexdigest(),actual_sha256=hashlib.sha256(x.stdout).hexdigest(),exact=exact))
                    if not exact: failures.append('fixture:'+name+':'+role)
            write(d/'fixtures.json',observations)
        write(d/'plan.json',plan)
        if not run(plan,commands,corpus,d/'receipt.json'): failures.append(profile)
    write(work/'build.json',dict(pin=PIN,header_sha256=HEADER,compiler=subprocess.check_output(['gcc','--version'],text=True),flags=['-O3','-std=c11'],builds=builds))
    write(work/'status.json',dict(errors=failures))
    return int(bool(failures))
if __name__=='__main__': raise SystemExit(main())
