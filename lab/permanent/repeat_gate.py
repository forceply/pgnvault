"""Independent repeat review of verified hosted-run bundles, not release authorization."""
import argparse
import json
import pathlib
from performance_policy import assess

def compare(first,second):
    """Bundle run metadata must come from the provider, not the measured program."""
    for b in (first,second):
        m=b['run'];a=assess(b['plan'],b['receipt'])
        if m.get('conclusion')!='success' or type(m.get('id')) is not int or m['id']<=0:
            return {'status':'invalid','reason':'unsuccessful or missing hosted run'}
        if not m.get('head_sha') or not m.get('workflow_id') or not m.get('runner_class'):
            return {'status':'invalid','reason':'missing hosted run identity'}
        if a['status']=='invalid':return {'status':'invalid','reason':'receipt invalid'}
    if first['run']['id']==second['run']['id']:
        return {'status':'invalid','reason':'not independent hosted runs'}
    if first['plan']!=second['plan']:
        return {'status':'incompatible','reason':'different frozen cell plan'}
    for k in ('workflow_id','runner_class'):
        if first['run'][k]!=second['run'][k]:
            return {'status':'incompatible','reason':'different '+k}
    # Wrappers contain runner-local paths; bind their digests within each run,
    # but compare the stable compiler, lock, adapter, binaries and invocation policy.
    for k in ('harness_identity','machine_class'):
        if not first.get(k) or first[k]!=second.get(k):
            return {'status':'incompatible','reason':'different or missing '+k}
    for x in (first,second):
        build=x.get('build',{})
        if not all(build.get(k) for k in ('binary_sha256','wrapper_sha256','invocations','compiler','lock_sha256','adapter_sha256')):
            return {'status':'incompatible','reason':'missing build/wrapper binding'}
        if x.get('status')!={'passed':True}:
            return {'status':'invalid','reason':'missing final input/build integrity check'}
        for c in x['receipt']['cells']:
            role=c['role'];inv=build['invocations'].get(role,{})
            expected_role='A' if role=='B' else role
            if inv!={'binary_role':expected_role,'mode':c.get('mode')} or not build['binary_sha256'].get(expected_role) or build['wrapper_sha256'].get(role)!=c.get('executable_sha256'):
                return {'status':'invalid','reason':'wrapper/invocation binding mismatch'}
    stable=lambda x:{k:v for k,v in x['build'].items() if k!='wrapper_sha256'}
    if stable(first)!=stable(second):
        return {'status':'incompatible','reason':'different stable build identity'}
    a,b=[assess(x['plan'],x['receipt']) for x in (first,second)]
    status='repeat-inconclusive'
    if a['status']==b['status']=='directional-improvement-repeat-required':status='repeat-supported-improvement-review-required'
    elif a['status']==b['status']=='directional-regression-repeat-required':status='repeat-supported-regression-review-required'
    return dict(status=status,single_run_status=[a['status'],b['status']],run_ids=[first['run']['id'],second['run']['id']])

def main():
    p=argparse.ArgumentParser()
    for x in ('first','second'):p.add_argument(x,type=pathlib.Path)
    a=p.parse_args();r=compare(json.loads(a.first.read_text()),json.loads(a.second.read_text()))
    print(json.dumps(r,indent=2))
    return int(r['status'] in ('invalid','incompatible'))
if __name__=='__main__':raise SystemExit(main())
