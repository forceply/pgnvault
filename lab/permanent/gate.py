"""Fail-closed receipt validator for an externally frozen required-cell plan."""
import argparse
import hashlib
import json
import math
import pathlib
import re

def digest(x):
    return isinstance(x,str) and re.fullmatch(r'[0-9a-f]{64}',x) is not None

def validate(plan, receipt):
    errors=[]
    if plan.get('schema') != 1 or receipt.get('schema') != 1:
        return ['unsupported schema']
    expected={}
    bound=receipt.get('timing_epoch')=='blocking-wait-v2'
    if bound:
        if receipt.get('plan_sha256')!=hashlib.sha256(json.dumps(plan,sort_keys=True).encode()).hexdigest(): errors.append('plan digest mismatch')
        env=receipt.get('environment',{})
        if not all(env.get(k) for k in ('os','cpu','affinity')): errors.append('missing runner environment')
    for cell in plan['required']:
        key=cell['id']
        if key in expected: errors.append(f'duplicate plan: {key}')
        expected[key]=cell
        n=cell.get('rounds')
        if type(n) is not int or n<5: errors.append(f'{key}: invalid required rounds')
    if not expected: errors.append('empty required plan')
    seen=set()
    for row in receipt['cells']:
        key=row['id']
        if key in seen: errors.append(f'duplicate receipt: {key}')
        seen.add(key)
        if key not in expected:
            errors.append(f'unexpected receipt: {key}');continue
        want=expected[key]
        for field in ('profile','comparator','pin','corpus_sha256','expected_sha256'):
            if row.get(field)!=want.get(field) or not want.get(field):
                errors.append(f'{key}: {field} mismatch or absent')
        for field,value in want.items():
            if field not in ('profile','comparator','pin','corpus_sha256','expected_sha256') and row.get(field)!=value: errors.append(f'{key}: plan field {field} mismatch')
        if bound and not digest(row.get('executable_sha256')): errors.append(f'{key}: missing executable digest')
        for field in ('corpus_sha256','expected_sha256','actual_sha256'):
            if not digest(row.get(field)): errors.append(f'{key}: invalid {field}')
        if row.get('actual_sha256')!=want.get('expected_sha256'):
            errors.append(f'{key}: output parity')
        if row.get('status')!='measured' or (type(row.get('exit')) is not int or row.get('exit')!=0):
            errors.append(f'{key}: required execution failed')
        raw=row.get('raw',[])
        n=want.get('rounds')
        if type(n) is not int or n<5: continue
        if len(raw)!=n: errors.append(f'{key}: incorrect round count')
        rounds=set()
        for sample in raw:
            r=sample.get('round')
            if type(r) is not int or r<0 or r>=n or r in rounds:
                errors.append(f'{key}: invalid or duplicate round')
            rounds.add(r)
            for metric in ('wall_ns','user_s','system_s','rss_kib'):
                v=sample.get(metric)
                if type(v) not in (int,float) or not math.isfinite(v) or v<0 or (metric in ('wall_ns','rss_kib') and v==0):
                    errors.append(f'{key}: invalid {metric}')
            if sample.get('actual_sha256')!=want.get('expected_sha256') or (type(sample.get('exit')) is not int or sample.get('exit')!=0):
                errors.append(f'{key}: per-round parity or exit failure')
        if rounds!=set(range(n)): errors.append(f'{key}: incomplete round identities')
    if bound:
        order=receipt.get('order',[])
        sizes={c.get('rounds') for c in expected.values()}
        if len(sizes)!=1 or len(order)!=next(iter(sizes),None) or any(len(o)!=len(expected) or set(o)!=set(expected) for o in order): errors.append('invalid interleaved execution order')
    errors.extend(f'missing required cell: {k}' for k in sorted(expected.keys()-seen))
    return errors

def main():
    p=argparse.ArgumentParser()
    p.add_argument('plan',type=pathlib.Path);p.add_argument('receipt',type=pathlib.Path)
    a=p.parse_args()
    try:
        errors=validate(json.loads(a.plan.read_text()),json.loads(a.receipt.read_text()))
    except (ValueError,TypeError,KeyError,AttributeError) as e:
        errors=[f'invalid input: {e}']
    print(json.dumps({'passed':not errors,'errors':errors},indent=2))
    return int(bool(errors))

if __name__=='__main__': raise SystemExit(main())
