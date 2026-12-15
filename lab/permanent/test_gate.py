import copy
import unittest
from gate import validate

class GateTests(unittest.TestCase):
    def setUp(self):
        self.cell=dict(id='p2-minipgn',profile='P2',comparator='minipgn',pin='frozen',corpus_sha256='a'*64,expected_sha256='b'*64,rounds=5)
        self.plan=dict(schema=1,required=[self.cell])
        self.row=dict(self.cell,status='measured',exit=0,actual_sha256='b'*64,raw=[dict(round=i,wall_ns=10,user_s=0,system_s=0,rss_kib=1,actual_sha256='b'*64,exit=0) for i in range(5)])
        self.receipt=dict(schema=1,cells=[self.row])
    def test_pass(self): self.assertEqual(validate(self.plan,self.receipt),[])
    def test_missing(self): self.assertTrue(validate(self.plan,dict(schema=1,cells=[])))
    def test_failure(self):
        for status in ('failed','build-failed','unsupported','statistics-mismatch','pending'):
            with self.subTest(status=status):
                r=copy.deepcopy(self.receipt);r['cells'][0]['status']=status
                self.assertTrue(validate(self.plan,r))
    def test_wrong_pin(self):
        self.row['pin']='other';self.assertTrue(validate(self.plan,self.receipt))
    def test_bad_round(self):
        self.row['raw'][2]['actual_sha256']='c'*64;self.assertTrue(validate(self.plan,self.receipt))
    def test_duplicate(self):
        self.receipt['cells'].append(self.row);self.assertTrue(validate(self.plan,self.receipt))
    def test_missing_metric(self):
        del self.row['raw'][0]['rss_kib'];self.assertTrue(validate(self.plan,self.receipt))
    def test_short(self):
        self.row['raw'].pop();self.assertTrue(validate(self.plan,self.receipt))

if __name__=='__main__': unittest.main()

class StrictGateTests(GateTests):
    def test_wrong_round_identity(self):
        self.row['raw'][0]['round']=5;self.assertTrue(validate(self.plan,self.receipt))
    def test_short_plan(self):
        self.cell['rounds']=1;self.row['rounds']=1;self.row['raw']=self.row['raw'][:1]
        self.assertTrue(validate(self.plan,self.receipt))
    def test_extra_row(self):
        self.receipt['cells'].append(dict(self.row,id='unplanned'));self.assertTrue(validate(self.plan,self.receipt))
    def test_false_exit(self):
        self.row['raw'][0]['exit']=False;self.assertTrue(validate(self.plan,self.receipt))
    def test_wrong_plan_field(self):
        self.cell['workers']=4;self.row['workers']=1;self.assertTrue(validate(self.plan,self.receipt))
    def test_bound_receipt(self):
        import hashlib,json
        self.receipt.update(timing_epoch='blocking-wait-v2',plan_sha256=hashlib.sha256(json.dumps(self.plan,sort_keys=True).encode()).hexdigest(),environment=dict(os='Linux',cpu='x86_64',affinity=[0]),order=[[self.cell['id']] for _ in range(5)])
        self.row['executable_sha256']='d'*64
        self.assertEqual(validate(self.plan,self.receipt),[])
        self.receipt['order'][0]=['other'];self.assertTrue(validate(self.plan,self.receipt))
        self.receipt['order'][0]=[self.cell['id']]
        self.receipt['plan_sha256']='e'*64;self.assertTrue(validate(self.plan,self.receipt))
