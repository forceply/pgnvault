"""Synthetic CBVault baseline; no performance comparison or external corpora.
Timing excludes input read, expected-output validation and output destruction.
Whole-process RSS/CPU includes validation and setup and is labeled accordingly."""
import argparse, hashlib, json, os, pathlib, platform, statistics, subprocess, tempfile
from structural_probe import REV, PATH
MOVES = [
    '1. e4 e5 2. Nf3 Nc6 3. Bb5 a6 *',
    '1. d4 d5 2. c4 e6 3. Nc3 Nf6 *',
    '1. c4 e5 2. Nc3 Nf6 3. g3 d5 *',
    '1. Nf3 d5 2. g3 c5 3. Bg2 Nc6 *',
]
def generate(data, expected, count, annotated):
    h=hashlib.sha256(); offset=0
    with data.open('wb') as f, expected.open('w') as e:
        for i in range(count):
            tags=(f'[Event "Synthetic {i}"]\n[Site "?"]\n[Date "????.??.??"]\n[Round "?"]\n'
                  f'[White "White {i%991}"]\n[Black "Black {i%997}"]\n[Result "*"]\n\n')
            moves=MOVES[i%len(MOVES)]
            if annotated:
                moves=moves.replace('2.', '{ synthetic annotation [%clk 0:05:00] } 2.',1)
                moves=moves.replace(' *',' $1 *',1)
            b=(tags+moves).encode()
            e.write(f'{offset}\t{offset+len(b)}\n')
            chunk=b+b'\n\n';f.write(chunk);h.update(chunk);offset+=len(chunk)
    return {'sha256':h.hexdigest(),'bytes':offset,'games':count,'plies':count*6,'annotated':annotated}
def main():
    p=argparse.ArgumentParser()
    p.add_argument('--cbvault',type=pathlib.Path,required=True)
    p.add_argument('--output',type=pathlib.Path,required=True)
    p.add_argument('--sizes',nargs='+',type=int,default=[25000,100000,1000000])
    p.add_argument('--repeats',type=int,default=7)
    a=p.parse_args()
    blob=subprocess.check_output(['git','-C',str(a.cbvault),'show',REV+':'+PATH])
    assert hashlib.sha256(blob).hexdigest()=='bc24e1e190abc6a41e992f412745855541e92bd14049593f20b7143bce992b6d'
    info=dict(revision=REV,source_sha256=hashlib.sha256(blob).hexdigest(),compiler=subprocess.check_output(['rustc','--version','--verbose'],text=True),machine=platform.uname()._asdict(),cpu_count=os.cpu_count(),flags=['--edition=2024','-C','opt-level=3'],workers=1,scope='synthetic warm in-memory CBVault baseline; read timing cache state unspecified; whole-process resource metrics include validation/setup',results=[])
    if pathlib.Path('/proc/cpuinfo').exists():
        info['cpu_model']=next((l.split(':',1)[1].strip() for l in pathlib.Path('/proc/cpuinfo').read_text().splitlines() if l.startswith('model name')),None)
    with tempfile.TemporaryDirectory(prefix='pgnvault-baseline-') as t:
        d=pathlib.Path(t);(d/'split.rs').write_bytes(blob)
        (d/'bench.rs').write_bytes(pathlib.Path(__file__).with_name('baseline_bench.rs').read_bytes())
        exe=d/'bench'
        subprocess.run(['rustc',*info['flags'],str(d/'bench.rs'),'-o',str(exe)],check=True)
        for count in a.sizes:
            for annotated in (False,True):
                corpus=generate(d/'input.pgn',d/'expected.tsv',count,annotated)
                for mode in ('ranges','owned'):
                    cmd=[str(exe),str(d/'input.pgn'),str(d/'expected.tsv'),mode,str(a.repeats)]
                    timefile=d/'time.tsv'
                    have_time=pathlib.Path('/usr/bin/time').is_file()
                    if have_time:cmd=['/usr/bin/time','-f','%U\t%S\t%M','-o',str(timefile),*cmd]
                    x=subprocess.run(cmd,text=True,capture_output=True,check=True)
                    read_ns=None;samples=[]
                    for l in x.stdout.splitlines():
                        cols=l.split('\t')
                        if cols[0]=='read_ns':read_ns=int(cols[1])
                        elif cols[0]=='sample_ns':samples.append(int(cols[2]))
                    assert len(samples)==a.repeats
                    user,sys,rss=timefile.read_text().strip().split('\t') if have_time else (None,None,None)
                    med=statistics.median(samples)
                    r=dict(corpus=corpus,mode=mode,read_ns=read_ns,raw_ns=samples,median_ns=med,mb_s=corpus['bytes']/med*1000,whole_process_user_s=float(user) if user is not None else None,whole_process_system_s=float(sys) if sys is not None else None,whole_process_peak_rss_kib=int(rss) if rss is not None else None,exact_output_validation=True)
                    info['results'].append(r)
                    print(count,annotated,mode,round(r['mb_s'],2),'MB/s',flush=True)
                    a.output.parent.mkdir(parents=True,exist_ok=True)
                    a.output.write_text(json.dumps(info,indent=2)+'\n')
if __name__=='__main__':main()
