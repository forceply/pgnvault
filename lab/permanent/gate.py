"""Fail-closed receipt validator for an externally frozen required-cell plan."""
import argparse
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
    for cell in plan['required']:
        key=cell['id']
        if key in expected: errors.append(f'duplicate plan: {key}')
        expected[key]=cell
    if not expected: errors.append('empty required plan')
    seen=set()
    for row in receipt['cells']:
        key=row['id']
        if key in seen: errors.append(f'duplicate receipt: {key}')
        seen.add(key)
        if key not in expected: continue
        want=expected[key]
        for field in ('profile','comparator','pin','corpus_sha256','expected_sha256'):
            if row.get(field)!=want.get(field) or not want.get(field):
                errors.append(f'{key}: {field} mismatch or absent')
        for field in ('corpus_sha256','expected_sha256','actual_sha256'):
            if not digest(row.get(field)): errors.append(f'{key}: invalid {field}')
        if row.get('actual_sha256')!=want.get('expected_sha256'):
            errors.append(f'{key}: output parity')
        if row.get('status')!='measured' or row.get('exit')!=0:
            errors.append(f'{key}: required execution failed')
        raw=row.get('raw',[])
        if len(raw)<want.get('rounds',5): errors.append(f'{key}: insufficient rounds')
        rounds=set()
        for sample in raw:
            r=sample.get('round')
            if type(r) is not int or r<0 or r in rounds:
                errors.append(f'{key}: invalid or duplicate round')
            rounds.add(r)
            for metric in ('wall_ns','user_s','system_s','rss_kib'):
                v=sample.get(metric)
                if type(v) not in (int,float) or not math.isfinite(v) or v<0 or (metric in ('wall_ns','rss_kib') and v==0):
                    errors.append(f'{key}: invalid {metric}')
            if sample.get('actual_sha256')!=want.get('expected_sha256') or sample.get('exit')!=0:
                errors.append(f'{key}: per-round parity or exit failure')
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
