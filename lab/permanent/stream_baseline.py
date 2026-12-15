"""Disservin selected headers and mainline SAN, file and decompression-pipe profiles."""
import argparse
import hashlib
import json
import pathlib
import shlex
import struct
import subprocess
import time
from paired import sha,write,run
from lexical_oracle import records,tag
from semantic_baseline import historical,prepare
ROOT=pathlib.Path(__file__).resolve().parent
PIN='e6ef6b7a54a38534864f4cdafe8354162cd3e23e'
HEADER='de387ae9e154a46d05416fbb147a05028ac33473d35514dca38a121e25bec6aa'
KEYS={b'Event',b'White',b'Black',b'Result'}

def frame(v):
    return struct.pack('<I',len(v))+v

def selected_digest(corpus):
    h=hashlib.sha256();games=0
    with corpus.open('rb') as f:
        for game in records(f):
            games+=1
            for line in game.splitlines():
                if not line.startswith(b'['): break
                m=tag.fullmatch(line)
                if not m: raise ValueError('noncanonical tag')
                if m[1] in KEYS: h.update(b'T'+frame(m[1])+frame(m[2]))
            h.update(b'E')
    return h.hexdigest(),games

def main():
    p=argparse.ArgumentParser()
    p.add_argument('name',choices=['lichess-25k','lichess-100k','cbvault-rich'])
    for n in ('corpus','disservin','work'):p.add_argument(n,type=pathlib.Path)
    a=p.parse_args();work=a.work.resolve();work.mkdir(parents=True,exist_ok=True)
    corpus=a.corpus.resolve()
    corpus_hash,token_hash,_,games,plies=historical(a.name)
    if sha(corpus)!=corpus_hash:raise ValueError('corpus hash mismatch')
    if subprocess.check_output(['git','-C',str(a.disservin),'rev-parse','HEAD'],text=True).strip()!=PIN or sha(a.disservin/'include/chess.hpp')!=HEADER:raise ValueError('comparator pin mismatch')
    t=time.perf_counter_ns()
    header_hash,n=selected_digest(corpus)
    tokens=work/'san.txt'
    if n!=games or prepare(corpus,tokens)!=(games,plies) or sha(tokens)!=token_hash:raise ValueError('oracle mismatch')
    oracle_ns=time.perf_counter_ns()-t
    archive=work/'input.pgn.zst'
    t=time.perf_counter_ns()
    subprocess.run(['zstd','-q','-3','-f',str(corpus),'-o',str(archive)],check=True)
    compress_ns=time.perf_counter_ns()-t
    h=hashlib.sha256()
    with subprocess.Popen(['zstd','-dc',str(archive)],stdout=subprocess.PIPE) as proc:
        for b in iter(lambda:proc.stdout.read(1048576),b''):h.update(b)
        if proc.wait() or h.hexdigest()!=corpus_hash:raise ValueError('decompression mismatch')
    adapter=ROOT/'adapters/disservin-stream.cpp'
    builds=[];exes={}
    for role in ('A','A2'):
        d=work/role;d.mkdir();exe=d/'parser'
        subprocess.run(['g++','-O3','-std=c++20','-I'+str(a.disservin.resolve()/'include'),str(adapter),'-o',str(exe)],check=True)
        builds.append(dict(role=role,sha256=sha(exe)))
        exes[role]=exe
    write(work/'build.json',dict(pin=PIN,header_sha256=HEADER,adapter_sha256=sha(adapter),compiler=subprocess.check_output(['g++','--version'],text=True),flags=['-O3','-std=c++20'],builds=builds,oracle_ns=oracle_ns,compression_ns=compress_ns,archive_sha256=sha(archive),archive_bytes=archive.stat().st_size,source_sha256=corpus_hash,codec=subprocess.check_output(['zstd','--version'],text=True)))
    failures=[]
    for profile,mode,path,gold in [('P1-selected-raw-headers-skip','headers',corpus,header_hash),('P7-file-mainline-san','san',corpus,token_hash),('P7-zstd-pipe-mainline-san','san',archive,token_hash)]:
        d=work/profile;d.mkdir();plan=dict(schema=1,required=[]);cmds={}
        for role,exe in exes.items():
            if path==archive:
                # No shell interpretation of caller paths; generated wrapper is fixed to this build.
                wrapper=d/role
                wrapper.write_text('#!/bin/bash\nset -euo pipefail\nzstd -dc -- "$1" | '+shlex.quote(str(exe))+' san -\n')
                wrapper.chmod(0o755)
                cmds[role]=[str(wrapper)]
            else:cmds[role]=[str(exe),mode]
            plan['required'].append(dict(id=role,role=role,profile=profile,comparator='disservin',pin=PIN,corpus_sha256=sha(path),expected_sha256=gold,rounds=6))
        write(d/'plan.json',plan)
        if not run(plan,cmds,path,d/'receipt.json'):failures.append(profile)
    write(work/'status.json',dict(errors=failures))
    return int(bool(failures))
if __name__=='__main__':raise SystemExit(main())
