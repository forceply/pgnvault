"""P0 canonical export-only baseline; exact half-open offsets, no arbitrary PGN claim."""
import argparse
import json
import pathlib
import struct
import subprocess
import sys
from paired import sha,write,run
sys.path.insert(0,str(pathlib.Path(__file__).resolve().parents[1]))
CORPORA=json.loads(pathlib.Path(__file__).with_name("corpora.json").read_text())["corpora"]

PIN='1833ee88e2c6ceab53e8ad470e2fe2abadc0e4a9'
def expected(path):
    # Independent canonical source layout: Event first tag, no embedded Event lines.
    start=None
    offset=0
    end=0
    ranges=[]
    with path.open('rb') as f:
        for line in f:
            if line.startswith(b'[Event '):
                if start is not None: ranges.append((start,end))
                start=offset
            if line.strip(): end=offset+len(line.rstrip())
            offset+=len(line)
    if start is not None: ranges.append((start,end))
    return ranges

def main():
    p=argparse.ArgumentParser()
    p.add_argument('name',choices=CORPORA)
    for name in ('corpus','cbvault','work'): p.add_argument(name,type=pathlib.Path)
    a=p.parse_args(); work=a.work.resolve(); work.mkdir(parents=True,exist_ok=True)
    corpus=a.corpus.resolve()
    if sha(corpus)!=CORPORA[a.name]["sha256"]: raise ValueError('unrecognized corpus bytes')
    ranges=expected(corpus)
    if len(ranges)!=CORPORA[a.name]["games"]: raise ValueError('wrong expected count')
    gold=work/'expected.ranges'
    with gold.open('wb') as f:
        for start,end in ranges: f.write(struct.pack('<QQ',start,end))
    plan=dict(schema=1,required=[])
    cmds={}
    src=subprocess.check_output(['git','-C',str(a.cbvault),'show',PIN+':crates/cbvault/src/pgn/split.rs'])
    adapter=pathlib.Path(__file__).with_name('range_adapter.rs').read_bytes()
    for role in ('A','A2'):
        d=work/role; d.mkdir(exist_ok=False)
        (d/'split.rs').write_bytes(src);(d/'main.rs').write_bytes(adapter)
        subprocess.run(['rustc','--edition=2024','-O',str(d/'main.rs'),'-o',str(d/'range')],check=True)
        cmds[role]=[str(d/'range')]
        plan['required'].append(dict(id=role,role=role,profile='P0-canonical-range-u64le',comparator='cbvault-historical',pin=PIN,corpus_sha256=sha(corpus),expected_sha256=sha(gold),rounds=6))
    write(work/'plan.json',plan)
    write(work/'build.json',dict(pin=PIN,compiler=subprocess.check_output(['rustc','-vV'],text=True),flags=['--edition=2024','-O'],source_sha256=sha(work/'A'/'split.rs'),adapter_sha256=sha(work/'A'/'main.rs'),builds=['A','A2']))
    return int(not run(plan,cmds,corpus,work/'receipt.json'))
if __name__=='__main__': raise SystemExit(main())
