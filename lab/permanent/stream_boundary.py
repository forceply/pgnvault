"""Original refill-capacity challenge fixtures, not a general arbitrary-feed API."""
import argparse,hashlib,json,pathlib,struct,subprocess
from paired import write,sha

def frame(v):return struct.pack('<I',len(v))+v
def headers(name):return b'T'+frame(b'Event')+frame(name)+b'T'+frame(b'Result')+frame(b'*')+b'E'

def cases():
    for size in (256,1024,4096):
        for offset in (-3,-2,-1,0,1,2,3):
            # Place closing brace around a known input-capacity boundary.
            prefix=b'[Event "A"]\r\n[Result "*"]\r\n\r\n1. e4 {'
            n=size+offset-len(prefix)
            data=prefix+b'x'*n+b'} e5 (1... c5) 2. Nf3 *\r\n\r\n[Event "B"]\n[Result "*"]\n\n1. d4 d5 *\n'
            yield size,offset,data,{'headers':headers(b'A')+headers(b'B'),'san':b'e4 e5 Nf3\nd4 d5\n'}

def main():
    p=argparse.ArgumentParser()
    p.add_argument('exe',type=pathlib.Path);p.add_argument('receipt',type=pathlib.Path)
    a=p.parse_args();out=[]
    for size,offset,data,modes in cases():
        for mode,gold in modes.items():
            x=subprocess.run([str(a.exe.resolve()),mode,'-',str(size)],input=data,capture_output=True,timeout=15)
            out.append(dict(capacity=size,offset=offset,mode=mode,input_sha256=hashlib.sha256(data).hexdigest(),expected_sha256=hashlib.sha256(gold).hexdigest(),actual_sha256=hashlib.sha256(x.stdout).hexdigest(),exit=x.returncode,exact=x.returncode==0 and x.stdout==gold))
    report=dict(executable_sha256=sha(a.exe),scope='templated parser refill capacities, stdin input; not arbitrary push-chunk API',cases=out,passed=all(r['exact'] for r in out))
    write(a.receipt,report)
    print(sum(r['exact'] for r in out),'/',len(out))
    return int(not report['passed'])
if __name__=='__main__':raise SystemExit(main())
