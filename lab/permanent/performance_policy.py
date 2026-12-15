"""Conservative proposed promotion policy; correctness and provenance are separate gates."""
import argparse
import hashlib
import json
import math
import pathlib
import statistics
from gate import validate

EPOCH='blocking-wait-v2'
FLOOR=math.log(1.05)
MIN_ROUNDS=6
MAX_NOISE=math.log(1.15)

def assess(plan,receipt):
    """Describe a single matched group. Never authorize promotion from one run."""
    errors=validate(plan,receipt)
    if errors or receipt.get('errors')!=[]:
        return dict(status='invalid',errors=errors+list(receipt.get('errors') or []))
    if receipt.get('timing_epoch')!=EPOCH:
        return dict(status='legacy-correctness-only')
    if receipt.get('plan_sha256')!=hashlib.sha256(json.dumps(plan,sort_keys=True).encode()).hexdigest():
        return dict(status='invalid',errors=['plan digest mismatch'])
    roles={c['role']:c for c in receipt['cells']}
    if len(roles)!=len(receipt['cells']) or set(roles) not in ({'A','A2'},{'A','A2','B'}):
        return dict(status='invalid',errors=['role mismatch'])
    for k in ('profile','corpus_sha256','expected_sha256','rounds'):
        if len({c[k] for c in roles.values()})!=1:
            return dict(status='invalid',errors=['unmatched '+k])
    if roles['A']['pin']!=roles['A2']['pin'] or roles['A']['comparator']!=roles['A2']['comparator']:
        return dict(status='invalid',errors=['baseline identity mismatch'])
    n=roles['A']['rounds']
    if n<MIN_ROUNDS:return dict(status='insufficient-rounds')
    ts={k:[s['wall_ns'] for s in sorted(c['raw'],key=lambda s:s['round'])] for k,c in roles.items()}
    noise=[abs(math.log(y/x)) for x,y in zip(ts['A'],ts['A2'])]
    max_noise=max(noise)
    threshold=max(FLOOR,max_noise)
    result=dict(status='calibration-only',rounds=n,maximum_abs_log_noise=max_noise,
                noise_factor=math.exp(max_noise),threshold_factor=math.exp(threshold),
                median_wall_ns={k:statistics.median(v) for k,v in ts.items()})
    if max_noise>MAX_NOISE:
        result['status']='noisy-repeat-required'
    if 'B' not in roles:return result
    # B must beat BOTH independently rebuilt baselines in each paired round.
    ratios=[b/min(a,a2) for a,a2,b in zip(ts['A'],ts['A2'],ts['B'])]
    slower=[b/max(a,a2) for a,a2,b in zip(ts['A'],ts['A2'],ts['B'])]
    result.update(candidate_over_faster_baseline=ratios,candidate_over_slower_baseline=slower,
                  candidate_median_over_a=statistics.median(b/a for a,b in zip(ts['A'],ts['B'])))
    if result['status']=='noisy-repeat-required':return result
    if all(x<math.exp(-threshold) for x in ratios): result['status']='directional-improvement-repeat-required'
    elif all(x>math.exp(threshold) for x in slower):result['status']='directional-regression-repeat-required'
    else:result['status']='inconclusive'
    return result

def main():
    p=argparse.ArgumentParser()
    p.add_argument('plan',type=pathlib.Path);p.add_argument('receipt',type=pathlib.Path)
    a=p.parse_args()
    r=assess(json.loads(a.plan.read_text()),json.loads(a.receipt.read_text()))
    print(json.dumps(r,indent=2))
    return int(r['status']=='invalid')
if __name__=='__main__':raise SystemExit(main())
