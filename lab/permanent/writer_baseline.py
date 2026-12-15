"""Native CBVault export calibration: P6 and P8 writer scaling, not parallel PGN parsing."""
import argparse
import json
import os
import pathlib
import shlex
import subprocess
import time
from paired import sha,write,run
from range_baseline import PIN

def member_snapshot(root):
    return {p.name:dict(bytes=p.stat().st_size,sha256=sha(p)) for p in sorted(root.iterdir()) if p.is_file()}

def main():
    p=argparse.ArgumentParser()
    p.add_argument('tier',choices=['smoke','rich','extreme','standard'])
    for n in ('cbvault','work'):p.add_argument(n,type=pathlib.Path)
    a=p.parse_args();work=a.work.resolve();work.mkdir(parents=True,exist_ok=True)
    cb=a.cbvault.resolve()
    if subprocess.check_output(['git','-C',str(cb),'rev-parse','HEAD'],text=True).strip()!=PIN:raise ValueError('CBVault revision mismatch')
    manifest=cb/'scripts/bench-corpus/native-manifest.json'
    tier=json.loads(manifest.read_text())['tiers'][a.tier]
    archive=work/'source.tar.zst'
    t=time.perf_counter_ns()
    subprocess.run(['curl','-fsSL','--retry','3','-o',str(archive),tier['url']],check=True)
    if sha(archive)!=tier['sha256']:raise ValueError('archive hash mismatch')
    download_ns=time.perf_counter_ns()-t
    native=work/'native'
    t=time.perf_counter_ns()
    extracted=json.loads(subprocess.check_output(['python3',str(cb/'scripts/bench-corpus/native-fixtures.py'),str(archive),tier['sha256'],tier['stem'],str(native)],text=True))
    snapshot=member_snapshot(native)
    if extracted!=snapshot or any(snapshot.get(k)!=v for k,v in tier['members'].items()):raise ValueError('native member hash mismatch')
    extract_ns=time.perf_counter_ns()-t
    descriptor=work/'input.json'
    write(descriptor,dict(archive_sha256=tier['sha256'],members=snapshot,games=tier['games']))
    workers=min(4,len(os.sched_getaffinity(0)))
    if workers<2:raise ValueError('parallel runner needs at least two available CPUs')
    exes={}
    for role in ('A','A2'):
        d=work/role;d.mkdir()
        subprocess.run(['cargo','build','--release','--locked','--manifest-path',str(cb/'Cargo.toml'),'-p','cbvault-cli','--target-dir',str(d/'target')],check=True)
        exes[role]=d/'target/release/cbvault'
    # B reuses A's exact binary; worker count is the only experimental variable.
    exes['B']=exes['A']
    hashes={k:sha(v) for k,v in exes.items()}
    write(work/'build.json',dict(pin=PIN,lock_sha256=sha(cb/'Cargo.lock'),manifest_sha256=sha(manifest),compiler=subprocess.check_output(['rustc','-vV'],text=True),binary_sha256=hashes,download_and_archive_verification_ns=download_ns,extraction_and_member_verification_ns=extract_ns,workers=workers,worker_setting_only=True))
    failures=[]
    for fmt in ('cbh','2cbh'):
        d=work/fmt;d.mkdir()
        db=native/(tier['stem']+'.'+fmt)
        plan=dict(schema=1,required=[]);commands={}
        for role,exe in exes.items():
            n=workers if role=='B' else 1
            wrapper=d/role
            # Descriptor identifies all native members; the wrapper opens the verified database.
            wrapper.write_text('#!/bin/bash\nset -euo pipefail\nexec '+shlex.quote(str(exe))+' pgn '+shlex.quote(str(db))+' --threads '+str(n)+' --json\n')
            wrapper.chmod(0o755)
            commands[role]=[str(wrapper)]
            plan['required'].append(dict(id=role,role=role,profile='P6-P8-native-export-'+fmt,comparator='cbvault-historical',pin=PIN,workers=n,corpus_sha256=sha(descriptor),expected_sha256=tier['export_sha256'][fmt],rounds=6))
        write(d/'plan.json',plan)
        if not run(plan,commands,descriptor,d/'receipt.json',timeout=300):failures.append(fmt)
    if snapshot!=member_snapshot(native):failures.append('native-input-mutated')
    if any(sha(v)!=hashes[k] for k,v in exes.items()):failures.append('binary-mutated')
    write(work/'status.json',dict(errors=failures))
    return int(bool(failures))
if __name__=='__main__':raise SystemExit(main())
