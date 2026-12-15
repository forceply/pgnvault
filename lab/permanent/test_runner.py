"""Exercise actual subprocess measurement and failure behavior on Linux."""
import json
import pathlib
import platform
import tempfile
import unittest
from paired import run,sha

@unittest.skipUnless(platform.system()=='Linux' and pathlib.Path('/usr/bin/time').is_file() and pathlib.Path('/usr/bin/timeout').is_file(),'GNU Linux measurement runner required')
class RunnerTests(unittest.TestCase):
    def trial(self,body,expected_success):
        with tempfile.TemporaryDirectory() as tmp:
            d=pathlib.Path(tmp);corpus=d/'input';corpus.write_bytes(b'fixture\n')
            cells=[];commands={}
            for role in ('A','A2','B'):
                exe=d/role
                exe.write_text('#!/bin/sh\n'+(body if role=='B' else 'cat "$1"')+'\n')
                exe.chmod(0o755);commands[role]=[str(exe)]
                cells.append(dict(id=role,role=role,profile='runner-self-test',comparator='original-fixture',pin='self-test-v1',corpus_sha256=sha(corpus),expected_sha256=sha(corpus),rounds=6))
            receipt=d/'receipt.json'
            self.assertEqual(run(dict(schema=1,required=cells),commands,corpus,receipt,timeout=1),expected_success)
            r=json.loads(receipt.read_text())
            self.assertEqual(not r['errors'],expected_success)
            self.assertEqual(len(r['order']),6)
            return r
    def test_success(self):
        r=self.trial('cat "$1"',True)
        self.assertEqual(sum(len(x['raw']) for x in r['cells']),18)
    def test_wrong_output(self):
        r=self.trial('printf "wrong\n"',False)
        self.assertTrue(any('parity' in x for x in r['errors']))
    def test_nonzero_exit(self):
        r=self.trial('cat "$1"; exit 7',False)
        self.assertTrue(any('exit' in x or 'execution failed' in x for x in r['errors']))
    def test_deadline(self):
        r=self.trial('sleep 5',False)
        self.assertTrue(r['errors'])
