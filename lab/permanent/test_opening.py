import pathlib,tempfile,unittest
from opening_baseline import root_word,expected
class OpeningOracleTests(unittest.TestCase):
    def test_first_moves(self):
        self.assertEqual(root_word(b'e4'),12|(28<<6))
        self.assertEqual(root_word(b'Nf3'),6|(21<<6))
        with self.assertRaises(ValueError):root_word(b'Qh5')
    def test_root_statistics(self):
        with tempfile.TemporaryDirectory() as d:
            d=pathlib.Path(d);p=d/'pgn';t=d/'tokens'
            p.write_bytes(b'[Event "A"]\n[Result "1-0"]\n\n1. e4 1-0\n\n[Event "B"]\n[Result "1/2-1/2"]\n\n1. e4 1/2-1/2\n')
            t.write_bytes(b'e4\ne4\n')
            self.assertEqual(expected(p,t),b'total\t2\nbucket\t070c\t2\t1\t0\t1\t0\t0\t0\nrow\t1\t1\t0\t070c\nrow\t1\t2\t0\t070c\n')
