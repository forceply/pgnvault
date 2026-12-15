"""Stable local entry point for the permanent laboratory."""
import argparse
import json
import pathlib
import subprocess
import sys
from core_matrix import audit
from performance_policy import assess
from paired import run,write

HERE=pathlib.Path(__file__).resolve().parent
REPO=HERE.parents[1]

def load(path):return json.loads(path.read_text())

def main():
    p=argparse.ArgumentParser(description=__doc__)
    sp=p.add_subparsers(dest='action',required=True)
    sp.add_parser('check',help='Run unit tests and the fixed retained-evidence matrix')
    a=sp.add_parser('audit',help='Revalidate retained baseline evidence')
    a.add_argument('--evidence',type=pathlib.Path,default=REPO/'docs/qualification/evidence')
    a.add_argument('--out',type=pathlib.Path)
    a=sp.add_parser('candidate-plan',help='Derive a matched B plan from an audited baseline group')
    a.add_argument('group',type=int,help='1-based group number from list')
    a.add_argument('candidate')
    a.add_argument('pin')
    a.add_argument('output',type=pathlib.Path)
    sp.add_parser('list',help='List audited baseline group IDs')
    a=sp.add_parser('compare',help='Run an independently frozen A/A2/B plan on Linux')
    for k in ('plan','commands','corpus','receipt'):a.add_argument(k,type=pathlib.Path)
    a.add_argument('--timeout',type=int,default=180)
    a=sp.add_parser('review',help='Validate and describe an existing paired receipt')
    for k in ('plan','receipt'):a.add_argument(k,type=pathlib.Path)
    a=p.parse_args()
    try:
        if a.action=='check':
            rc=subprocess.call([sys.executable,'-B','-m','unittest','discover','-s',str(HERE),'-v'])
            if rc:return rc
        if a.action in ('check','audit'):
            report=audit(getattr(a,'evidence',REPO/'docs/qualification/evidence'),load(HERE/'corpora.json')['corpora'])
            if getattr(a,'out',None):write(a.out,report)
            print(json.dumps(dict(passed=report['passed'],required_groups=report['required_groups'],passed_groups=report['passed_groups'],cross_architecture_errors=report['cross_architecture_errors'],platform_errors=report['platform_errors'])))
            return int(not report['passed'])
        if a.action in ('list','candidate-plan'):
            root=REPO/'docs/qualification/evidence'
            report=audit(root,load(HERE/'corpora.json')['corpora'])
            if not report['passed']:raise ValueError('retained baseline audit failed')
            groups=report['groups']
            if a.action=='list':
                for i,g in enumerate(groups,1):
                    print(f"{i:2} {g['profile']} | {g['tier']} | {g['arch']} | {g['comparator']}")
                return 0
            if not 1<=a.group<=len(groups):raise ValueError('invalid group number')
            if not a.candidate.strip() or not a.pin.strip():raise ValueError('candidate name and immutable pin required')
            g=groups[a.group-1]
            source=root/g['path']
            plan=load(source.with_name('plan.json'))
            if sorted(c['role'] for c in plan['required'])!=['A','A2']:
                raise ValueError('candidate-plan supports A/A2 calibration groups only; writer scaling already has B')
            baseline=next(c for c in plan['required'] if c['role']=='A')
            plan['required'].append(dict(baseline,id='B',role='B',comparator=a.candidate,pin=a.pin))
            write(a.output,plan)
            print(json.dumps({'source':g['path'],'profile':g['profile'],'plan':str(a.output),'scope':'matched output projection; not provenance or candidate build approval'}))
            return 0
        if a.action=='compare':
            if a.timeout<1:raise ValueError('positive timeout required')
            return int(not run(load(a.plan),load(a.commands),a.corpus.resolve(),a.receipt.resolve(),timeout=a.timeout))
        r=assess(load(a.plan),load(a.receipt))
        print(json.dumps(r,indent=2))
        return int(r['status']=='invalid')
    except (OSError,ValueError,KeyError,TypeError,AttributeError) as exc:
        print('lab: '+str(exc),file=sys.stderr);return 1
if __name__=='__main__':raise SystemExit(main())
