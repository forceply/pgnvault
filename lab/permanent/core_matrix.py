"""Fixed checkpoint subprofile matrix; not full OpenSpec admission.

Expected groups are enumerated independently of the available receipt files.
Missing groups fail, even when every remaining receipt passes validation.
"""
import argparse
import json
import pathlib
from gate import validate
from performance_policy import EPOCH

RUNNERS={'ubuntu-24.04':'x86_64','ubuntu-24.04-arm':'aarch64'}
SMALL=('lichess-25k','lichess-100k')
SCALE=('cbvault-rich','cbvault-extreme','lichess-1m')
GIGA='gigachess=0.5.1;crate-sha256=22c969da2e614fc4d78290ac210ccd406aa9c7d739896bdca9e9d16819118c5c'
CB='1833ee88e2c6ceab53e8ad470e2fe2abadc0e4a9'
MINI='aee93c2a915abb5446178aba3a3ee338b5196336'
DISS='e6ef6b7a54a38534864f4cdafe8354162cd3e23e'

def required():
    for runner,arch in RUNNERS.items():
        def cell(run,path,tier,profile,comparator,pin,roles=('A','A2')):
            return dict(path=f'{run}/{path}/receipt.json',tier=tier,arch=arch,profile=profile,comparator=comparator,pin=pin,roles=list(roles))
        for tier in SMALL+SCALE:
            scale=tier in SCALE
            base=f'scale-{runner}-{tier}'
            yield cell(49551410658 if scale else 49535951028,base+'/range' if scale else f'range-{runner}-{tier}',tier,'P0-canonical-range-u64le','cbvault-historical',CB)
            for p in ('P2','P3'):
                path=base+'/lexical' if scale else f'lexical-{runner}-{tier}'
                yield cell(49551410658 if scale else 49535951201,path+'/'+p,tier,p+'-canonical-resident','minipgn',MINI)
        for tier in SMALL:
            for p in ('P1-selected-raw-headers-skip','P7-file-mainline-san','P7-zstd-pipe-mainline-san'):
                yield cell(49538783581,f'streaming-{runner}-{tier}/{p}',tier,p,'disservin',DISS)
        for tier in SMALL+('cbvault-rich',):
            yield cell(49539206598,f'semantic-{runner}-{tier}',tier,'P4-pretokenized-standard-moves2','gigachess-historical',GIGA)
        for tier in ('lichess-100k','cbvault-rich','cbvault-extreme'):
            yield cell(49539211048,f'tree-{runner}-{tier}',tier,'P5-pretokenized-standard-variation-moves2','gigachess-historical',GIGA)
        for tier in ('smoke','rich'):
            for fmt in ('cbh','2cbh'):
                yield cell(49551416210,f'writer-{runner}-{tier}/{fmt}',tier,'P6-P8-native-export-'+fmt,'cbvault-historical',CB,('A','A2','B'))

def check_cell(root, spec, corpora):
    p=root/spec['path']
    if not p.is_file():return ['missing receipt']
    try:
        r=json.loads(p.read_text());plan=json.loads(p.with_name('plan.json').read_text())
        errors=validate(plan,r)
        if r.get('errors')!=[]:errors.append('run integrity errors')
        if r.get('timing_epoch')!=EPOCH:errors.append('wrong timing epoch')
        if r.get('environment',{}).get('cpu')!=spec['arch']:errors.append('wrong architecture')
        rows=plan['required']
        if sorted(x['role'] for x in rows)!=sorted(spec['roles']):errors.append('wrong required roles')
        for x in rows:
            for k in ('profile','comparator','pin'):
                if x.get(k)!=spec[k]:errors.append('wrong '+k)
            if x.get('rounds')!=6:errors.append('wrong round count')
            if spec['profile'].startswith(('P0-','P1-','P2-','P3-','P7-file-')):
                if x.get('corpus_sha256')!=corpora[spec['tier']]['sha256']:errors.append('wrong canonical corpus digest')
            if spec['profile'].startswith('P6-P8-') and x.get('workers')!=(4 if x['role']=='B' else 1):errors.append('wrong writer worker count')
        if spec['profile'].startswith(('P4-','P5-')):
            b=json.loads(p.with_name('build.json').read_text())
            if b.get('source_corpus_sha256')!=corpora[spec['tier']]['sha256']:errors.append('wrong source PGN digest')
        if spec['profile'].startswith('P7-zstd-'):
            b=json.loads((p.parent.parent/'build.json').read_text())
            if b.get('source_sha256')!=corpora[spec['tier']]['sha256'] or any(x['corpus_sha256']!=b.get('archive_sha256') for x in rows):errors.append('wrong compressed input binding')
        return errors
    except (OSError,ValueError,KeyError,TypeError,AttributeError) as exc:return ['invalid evidence: '+str(exc)]

def audit(root,corpora):
    groups=[]
    for spec in required():
        errors=check_cell(root,spec,corpora)
        groups.append(dict(spec,errors=errors))
    return dict(schema=1,scope='fixed partial baseline matrix; no panel admission or release authorization',passed=all(not g['errors'] for g in groups),groups=groups,required_groups=len(groups),passed_groups=sum(not g['errors'] for g in groups))

def main():
    p=argparse.ArgumentParser()
    p.add_argument('evidence',type=pathlib.Path)
    p.add_argument('--corpora',type=pathlib.Path,default=pathlib.Path(__file__).with_name('corpora.json'))
    a=p.parse_args()
    r=audit(a.evidence,json.loads(a.corpora.read_text())['corpora'])
    print(json.dumps(r,indent=2))
    return int(not r['passed'])
if __name__=='__main__':raise SystemExit(main())
