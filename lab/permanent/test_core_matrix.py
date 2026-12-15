import copy
import hashlib
import json
import pathlib
import tempfile
import unittest
from core_matrix import check_cell, required, audit

class MatrixTests(unittest.TestCase):
    def test_frozen_matrix(self):
        cells=list(required())
        self.assertEqual(len(cells),62)
        self.assertEqual(len({c['path'] for c in cells}),62)
        self.assertEqual({c['arch'] for c in cells},{'x86_64','aarch64'})
    def test_missing_matrix_fails(self):
        with tempfile.TemporaryDirectory() as d:
            report=audit(pathlib.Path(d),{})
            self.assertFalse(report['passed'])
            self.assertEqual(report['passed_groups'],0)
            self.assertEqual(report['required_groups'],62)
    def test_wrong_epoch_and_arch(self):
        spec=next(iter(required()))
        corpora={spec['tier']:{'sha256':'a'*64}}
        cells=[dict(id=role,role=role,profile=spec['profile'],comparator=spec['comparator'],pin=spec['pin'],rounds=6,corpus_sha256='a'*64,expected_sha256='b'*64) for role in spec['roles']]
        plan={'schema':1,'required':cells}
        r={'schema':1,'timing_epoch':'blocking-wait-v2','environment':{'os':'Linux','cpu':spec['arch'],'affinity':[0]},'plan_sha256':hashlib.sha256(json.dumps(plan,sort_keys=True).encode()).hexdigest(),'errors':[],'order':[spec['roles'] for _ in range(6)],'cells':[dict(c,status='measured',exit=0,actual_sha256='b'*64,executable_sha256='c'*64,raw=[dict(round=i,exit=0,actual_sha256='b'*64,wall_ns=100,user_s=0,system_s=0,rss_kib=1) for i in range(6)]) for c in cells]}
        with tempfile.TemporaryDirectory() as d:
            root=pathlib.Path(d);p=root/spec['path'];p.parent.mkdir(parents=True)
            p.with_name('plan.json').write_text(json.dumps(plan))
            p.write_text(json.dumps(r))
            self.assertEqual(check_cell(root,spec,corpora),[])
            bad=copy.deepcopy(r);bad['environment']['cpu']='other';bad.pop('timing_epoch')
            p.write_text(json.dumps(bad))
            self.assertEqual(set(check_cell(root,spec,corpora)),{'wrong architecture','wrong timing epoch'})
            p.unlink()
            self.assertEqual(check_cell(root,spec,corpora),['missing receipt'])
