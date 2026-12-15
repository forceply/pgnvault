import hashlib
import pathlib
import tempfile
import unittest
from query_baseline import oracle,ids_hash

class QueryOracleTests(unittest.TestCase):
    def test_ordered_results_and_retrieval(self):
        games=[b'[Event "A"]\n[Date "2013.01.01"]\n[Result "1/2-1/2"]\n\n1. e4 1/2-1/2\n\n',b'[Event "B"]\n[Date "2014.01.01"]\n[Result "1-0"]\n\n1. d4 1-0\n\n',b'[Event "C"]\n[Date "2014.01.01"]\n[Result "0-1"]\n\n1. c4 0-1\n\n']
        with tempfile.TemporaryDirectory() as d:
            p=pathlib.Path(d)/'test.pgn';p.write_bytes(b''.join(games))
            count,ids,digest=oracle(p)
            self.assertEqual(count,3)
            self.assertEqual(ids,{'white-wins':[2],'draws':[1],'black-wins':[3],'draws-2013':[1]})
            self.assertEqual(digest,hashlib.sha256(b''.join(games)).hexdigest())
            self.assertEqual(ids_hash([2,3]),hashlib.sha256(b'2\n3\n').hexdigest())

    def test_main_does_not_shadow_oracle(self):
        from query_baseline import main
        self.assertNotIn('oracle',main.__code__.co_varnames)
