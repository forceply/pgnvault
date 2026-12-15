import copy
import unittest
from repeat_gate import compare
import test_performance_policy

class RepeatTests(unittest.TestCase):
    def bundles(self):
        p,r=test_performance_policy.PolicyTests().data(b=80)
        import hashlib,json
        for c,row in zip(p['required'],r['cells']):
            c['mode']=row['mode']='prepared' if c['role']=='B' else 'ordinary'
        r['plan_sha256']=hashlib.sha256(json.dumps(p,sort_keys=True).encode()).hexdigest()
        a=dict(plan=p,receipt=r,run=dict(id=1,conclusion='success',head_sha='a',workflow_id=1,runner_class='ubuntu-24.04'),
               build=dict(binary_sha256={k:'d'*64 for k in ('A','A2')},wrapper_sha256={k:'c'*64 for k in ('A','A2','B')},invocations={k:dict(binary_role='A' if k=='B' else k,mode='prepared' if k=='B' else 'ordinary') for k in ('A','A2','B')},compiler='rustc',lock_sha256='e'*64,adapter_sha256='f'*64),status={'passed':True},harness_identity={'runner':'sha'},machine_class={'cpu':'test'})
        b=copy.deepcopy(a);b['run']['id']=2
        return a,b
    def test_repeat(self):self.assertEqual(compare(*self.bundles())['status'],'repeat-supported-improvement-review-required')
    def test_same_run(self):
        a,b=self.bundles();b['run']['id']=1;self.assertEqual(compare(a,b)['status'],'invalid')
    def test_different_build(self):
        a,b=self.bundles();b['build']['compiler']='other';self.assertEqual(compare(a,b)['status'],'incompatible')
    def test_different_harness(self):
        a,b=self.bundles();b['harness_identity']['runner']='other';self.assertEqual(compare(a,b)['status'],'incompatible')
    def test_inconclusive(self):
        a,b=self.bundles();b['receipt']['cells'][2]['raw'][0]['wall_ns']=100
        self.assertEqual(compare(a,b)['status'],'repeat-inconclusive')
    def test_binary_binding(self):
        a,b=self.bundles();a['build']['wrapper_sha256']['B']=b['build']['wrapper_sha256']['B']='d'*64
        self.assertEqual(compare(a,b)['status'],'invalid')
    def test_legacy_wrapper(self):
        a,b=self.bundles();a['build'].pop('wrapper_sha256');self.assertEqual(compare(a,b)['status'],'incompatible')
    def test_runner_local_wrapper(self):
        a,b=self.bundles();b['build']['wrapper_sha256']['B']=b['receipt']['cells'][2]['executable_sha256']='f'*64
        self.assertEqual(compare(a,b)['status'],'repeat-supported-improvement-review-required')
