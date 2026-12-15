import hashlib,pathlib,tempfile,unittest
from tree_baseline import framed_identity

class FramingTests(unittest.TestCase):
    def decode(self,data):
        with tempfile.TemporaryDirectory() as d:
            p=pathlib.Path(d)/'frames';p.write_bytes(data)
            return framed_identity(p)
    def test_projection(self):
        raw=bytes.fromhex('000c070100cb060200340903')
        legacy=bytes.fromhex('0c07fdffcb06feff3409ffff')
        self.assertEqual(self.decode(raw),dict(legacy_sha256=hashlib.sha256(legacy).hexdigest(),games=1,plies=3,branches=1))
    def test_bad_frames(self):
        for bad in ('00','000c','00ffff03','01','0203','0103','04','000c07'):
            with self.subTest(bad=bad),self.assertRaises(ValueError):self.decode(bytes.fromhex(bad))
