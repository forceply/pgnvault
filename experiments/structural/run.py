"""Paired same-host boundary comparison; independent synthetic corpora only."""
import argparse, hashlib, json, pathlib, platform, statistics, subprocess, sys, tempfile
ROOT=pathlib.Path(__file__).resolve().parents[2]
sys.path.insert(0,str(ROOT/'scripts/qualification'))
from benchmark_baseline import generate, REV, PATH
from structural_probe import corpus
def long_corpus(data,expected,count):
    h=hashlib.sha256();offset=0
    with data.open('wb') as f,expected.open('w') as e:
        for i in range(count):
            tags=f'[Event "Synthetic {i}"]\n[Site "?"]\n[Date "????.??.??"]\n[Round "?"]\n[White "White"]\n[Black "Black"]\n[Result "*"]\n\n'
            # Repeated legal reversible knight moves, with varied annotation lengths.
            moves=' '.join(f'{j}. '+('Nf3 Nf6' if j%2 else 'Ng1 Ng8') for j in range(1,41))
            note=' { '+('comment text '*((i%9)+1))+'} '
            b=(tags+moves.replace('10.',note+'10.',1)+' *').encode()
            e.write(f'{offset}\t{offset+len(b)}\n');chunk=b+b'\n\n'
            f.write(chunk);h.update(chunk);offset+=len(chunk)
    return dict(sha256=h.hexdigest(),bytes=offset,games=count,plies=count*80,annotated=True)
def main():
    p=argparse.ArgumentParser()
    p.add_argument('--cbvault',required=True,type=pathlib.Path)
    p.add_argument('--output',required=True,type=pathlib.Path)
    p.add_argument('--sizes',nargs='+',type=int,default=[25000,100000,1000000])
    p.add_argument('--repeats',type=int,default=15)
    a=p.parse_args()
    here=pathlib.Path(__file__).resolve().parent
    blob=subprocess.check_output(['git','-C',str(a.cbvault),'show',REV+':'+PATH])
    assert hashlib.sha256(blob).hexdigest()=='bc24e1e190abc6a41e992f412745855541e92bd14049593f20b7143bce992b6d'
    out=dict(baseline=REV,source_sha256=hashlib.sha256(blob).hexdigest(),scanner_sha256=hashlib.sha256((here/'scanner.rs').read_bytes()).hexdigest(),compiler=subprocess.check_output(['rustc','--version','--verbose'],text=True),machine=platform.uname()._asdict(),flags=['--edition=2024','-C','opt-level=3'],scope='shared exact boundary outputs only, warm resident input, one worker, includes allocation and drop; no full semantic parsing or comparative RSS',cases=[],broad_probe=[])
    with tempfile.TemporaryDirectory() as tmp:
        d=pathlib.Path(tmp)
        (d/'split.rs').write_bytes(blob)
        for n in ['scanner.rs','paired.rs']:(d/n).write_bytes((here/n).read_bytes())
        exe=d/'paired'
        subprocess.run(['rustc',*out['flags'],str(d/'paired.rs'),'-o',str(exe)],check=True)
        # Independently check all prior structural fixtures against both new variants.
        (d/'probe.rs').write_text(r'''
#[path="scanner.rs"] mod scanner;
fn main(){for path in std::env::args_os().skip(1){
 let b=std::fs::read(path).unwrap();
 let a=scanner::ranges::<false>(&b).unwrap(); let w=scanner::ranges::<true>(&b).unwrap();
 assert_eq!(a,w); assert_eq!(a,scanner::ranges_bulk(&b).unwrap()); assert_eq!(a,scanner::ranges_simd(&b).unwrap()); for (i,r) in a.iter().enumerate(){if i>0{print!(",")} print!("[{},{}]",r.start,r.end);}println!();
}}
''')
        probe=d/'probe';subprocess.run(['rustc',*out['flags'],str(d/'probe.rs'),'-o',str(probe)],check=True)
        paths=[];expected=[]
        for name,b,ranges in corpus():
            f=d/(name+'.pgn');f.write_bytes(b);paths.append(str(f));expected.append((name,ranges))
        lines=subprocess.check_output([str(probe),*paths],text=True).splitlines()
        assert len(lines)==len(expected)
        for (name,ranges),line in zip(expected,lines):
            actual=json.loads('['+line+']');assert actual==ranges,(name,actual,ranges)
            out['broad_probe'].append(dict(case=name,expected=ranges,actual=actual))
        for n in a.sizes:
            for mode in ['plain','annotated','long']:
                if mode=='long' and n>100000:continue
                data=d/'input.pgn';expectedfile=d/'expected.tsv'
                c=long_corpus(data,expectedfile,n) if mode=='long' else generate(data,expectedfile,n,mode=='annotated')
                raw=subprocess.check_output([str(exe),str(data),str(expectedfile),str(a.repeats)],text=True)
                rounds={}
                for line in raw.splitlines():
                    r,k,ns=line.split('\t');rounds.setdefault(int(r),{})[k]=int(ns)
                assert len(rounds)==a.repeats and all(len(x)==5 for x in rounds.values())
                med={k:statistics.median(x[k] for x in rounds.values()) for k in ['cbvault','scalar','word','bulk','simd']}
                ratios={k:statistics.median(x['cbvault']/x[k] for x in rounds.values()) for k in ['scalar','word','bulk','simd']}
                out['cases'].append(dict(mode=mode,corpus=c,raw_rounds=rounds,median_ns=med,paired_speedup=ratios,exact_output_validation=True))
                print(n,mode,med,ratios,flush=True)
                a.output.parent.mkdir(parents=True,exist_ok=True);a.output.write_text(json.dumps(out,indent=2)+'\n')
if __name__=='__main__':main()
