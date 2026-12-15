import hashlib,json,unittest
from performance_policy import assess

class PolicyTests(unittest.TestCase):
    def data(self,b=None,a2=100):
        roles={'A':100,'A2':a2}
        if b is not None:roles['B']=b
        plan={'schema':1,'required':[]}
        r={'schema':1,'timing_epoch':'blocking-wait-v2','environment':{'os':'Linux','cpu':'x86_64','affinity':[0]},'cells':[],'order':[list(roles) for _ in range(6)],'errors':[]}
        for role,t in roles.items():
            c=dict(id=role,role=role,profile='P0',comparator='test',pin='pin',corpus_sha256='a'*64,expected_sha256='b'*64,rounds=6)
            plan['required'].append(c)
            r['cells'].append(dict(c,status='measured',exit=0,actual_sha256='b'*64,executable_sha256='c'*64,raw=[dict(round=i,exit=0,actual_sha256='b'*64,wall_ns=t,user_s=0,system_s=0,rss_kib=1) for i in range(6)]))
        r['plan_sha256']=hashlib.sha256(json.dumps(plan,sort_keys=True).encode()).hexdigest()
        return plan,r
    def check(self,expected,**kw):
        self.assertEqual(assess(*self.data(**kw))['status'],expected)
    def test_calibration(self):self.check('calibration-only')
    def test_improvement(self):self.check('directional-improvement-repeat-required',b=80)
    def test_regression(self):self.check('directional-regression-repeat-required',b=120)
    def test_small_difference(self):self.check('inconclusive',b=98)
    def test_noise(self):self.check('noisy-repeat-required',b=50,a2=120)
    def test_both_baselines(self):self.check('inconclusive',b=90,a2=92)
    def test_legacy(self):
        p,r=self.data();r.pop('timing_epoch');self.assertEqual(assess(p,r)['status'],'legacy-correctness-only')
    def test_error(self):
        p,r=self.data();r['errors']=['corpus changed'];self.assertEqual(assess(p,r)['status'],'invalid')
    def test_inconsistent_sample(self):
        p,r=self.data(b=80);r['cells'][2]['raw'][3]['wall_ns']=100
        self.assertEqual(assess(p,r)['status'],'inconclusive')
