"""Linux same-runner paired executable measurement; no restricted builds."""
import argparse
import hashlib
import json
import os
import pathlib
import platform
import statistics
import subprocess
import tempfile
import time
from gate import validate

def sha(path):
    h=hashlib.sha256()
    with open(path,'rb') as f:
        for b in iter(lambda:f.read(1048576),b''): h.update(b)
    return h.hexdigest()

def write(path,obj):
    tmp=path.with_suffix('.tmp')
    tmp.write_text(json.dumps(obj,indent=2)+'\n')
    tmp.replace(path)

def run(plan,commands,corpus,receipt,timeout=180):
    if platform.system()!='Linux' or not all(pathlib.Path(p).is_file() for p in ('/usr/bin/time','/usr/bin/timeout')):
        raise ValueError('GNU time runner requires Linux, GNU time and GNU timeout')
    cells=plan['required']
    ids=[c['id'] for c in cells]
    if len(ids)!=len(set(ids)) or set(ids)!=set(commands): raise ValueError('command coverage mismatch')
    roles={c['id']:c['role'] for c in cells}
    if sorted(roles.values()) not in (['A','A2'],['A','A2','B']): raise ValueError('expected A/A2 or A/A2/B')
    a,a2=[next(c for c in cells if c['role']==r) for r in ('A','A2')]
    if a['pin']!=a2['pin']: raise ValueError('A and A2 source pins differ')
    for k in ('profile','corpus_sha256','expected_sha256','rounds'):
        if len({c[k] for c in cells})!=1: raise ValueError('unmatched workload: '+k)
    rounds=a['rounds']
    if type(rounds)!=int or rounds<5: raise ValueError('at least five rounds')
    if sha(corpus)!=a['corpus_sha256']: raise ValueError('corpus hash mismatch')
    executables={k:pathlib.Path(v[0]).resolve(strict=True) for k,v in commands.items()}
    if len(set(executables.values()))!=len(ids): raise ValueError('distinct executable paths required')
    rows={c['id']:dict(c,status='pending',raw=[],executable_sha256=sha(executables[c['id']])) for c in cells}
    out=dict(schema=1,timing_epoch='blocking-wait-v2',environment=dict(os=platform.platform(),cpu=platform.machine(),affinity=sorted(os.sched_getaffinity(0))),plan_sha256=hashlib.sha256(json.dumps(plan,sort_keys=True).encode()).hexdigest(),cells=list(rows.values()),order=[],scope='whole process wall including input, output and GNU timeout/time supervision; blocking wait; GNU time per-process peak RSS; not process-tree aggregate')
    write(receipt,out)
    with tempfile.TemporaryDirectory() as d:
        d=pathlib.Path(d)
        for r in range(rounds):
            order=ids[r%len(ids):]+ids[:r%len(ids)]
            if (r//len(ids))%2: order=order[::-1]
            out['order'].append(order)
            for key in order:
                row=rows[key]; output=d/'output'; metrics=d/'metrics'
                metrics.unlink(missing_ok=True)
                try:
                    with output.open('wb') as f:
                        start=time.perf_counter_ns()
                        proc=subprocess.run(['/usr/bin/timeout','--kill-after=2s',str(timeout)+'s','/usr/bin/time','-f','%U %S %M','-o',str(metrics),str(executables[key]),*commands[key][1:],str(corpus)],stdout=f,stderr=subprocess.DEVNULL)
                        elapsed=time.perf_counter_ns()-start
                    u,s,rss=metrics.read_text().split()
                    actual=sha(output)
                    row['raw'].append(dict(round=r,exit=proc.returncode,actual_sha256=actual,wall_ns=elapsed,user_s=float(u),system_s=float(s),rss_kib=int(rss)))
                    row.update(exit=proc.returncode,actual_sha256=actual)
                    row['status']='measured' if all(v['exit']==0 and v['actual_sha256']==row['expected_sha256'] for v in row['raw']) else 'mismatch'
                except (OSError,ValueError,subprocess.TimeoutExpired) as e:
                    row.update(status='failed',error=type(e).__name__,exit=-1)
                write(receipt,out)
    errors=validate(plan,out)
    if sha(corpus)!=a['corpus_sha256']: errors.append('corpus changed during run')
    for key,path in executables.items():
        if sha(path)!=rows[key]['executable_sha256']: errors.append('executable changed: '+key)
    if not errors:
        times={v['role']:{s['round']:s['wall_ns'] for s in v['raw']} for v in rows.values()}
        # Descriptive observed noise only; no promotion from this sample alone.
        ratios=[times['A2'][i]/times['A'][i] for i in range(rounds)]
        out['repeatability']=dict(a2_over_a=ratios,median=statistics.median(ratios),max_abs_log_ratio=max(abs(__import__('math').log(x)) for x in ratios),disposition='descriptive; independent calibration required')
        if 'B' in times: out['candidate_over_a']=[times['B'][i]/times['A'][i] for i in range(rounds)]
    out['errors']=errors
    write(receipt,out)
    return not errors

def main():
    p=argparse.ArgumentParser()
    for name in ('plan','commands','corpus','receipt'): p.add_argument(name,type=pathlib.Path)
    a=p.parse_args()
    return int(not run(json.loads(a.plan.read_text()),json.loads(a.commands.read_text()),a.corpus.resolve(),a.receipt))
if __name__=='__main__': raise SystemExit(main())
