"""Exercise the public operator interface against committed frozen evidence."""
import json,pathlib,subprocess,sys,tempfile,unittest
HERE=pathlib.Path(__file__).resolve().parent
class OperatorTests(unittest.TestCase):
    def cli(self,*args):
        return subprocess.run([sys.executable,'-B',str(HERE/'lab.py'),*map(str,args)],capture_output=True,text=True)
    def test_audit(self):
        r=self.cli('audit')
        self.assertEqual(r.returncode,0,r.stderr)
        self.assertEqual(json.loads(r.stdout)['passed_groups'],62)
    def test_missing_evidence(self):
        with tempfile.TemporaryDirectory() as d:
            r=self.cli('audit','--evidence',d)
            self.assertNotEqual(r.returncode,0)
            self.assertFalse(json.loads(r.stdout)['passed'])
    def test_candidate_plan(self):
        with tempfile.TemporaryDirectory() as d:
            p=pathlib.Path(d)/'plan.json'
            r=self.cli('candidate-plan',1,'test-candidate','test-pin',p)
            self.assertEqual(r.returncode,0,r.stderr)
            rows=json.loads(p.read_text())['required']
            self.assertEqual([c['role'] for c in rows],['A','A2','B'])
            self.assertEqual(rows[-1]['pin'],'test-pin')
            for k in ('profile','corpus_sha256','expected_sha256','rounds'):
                self.assertEqual(len({x[k] for x in rows}),1)
            self.assertNotEqual(self.cli('candidate-plan',999,'test','test-pin',p).returncode,0)
