"""Dataset-specific independent expected ranges for original Lichess exports.
This is deliberately not a general PGN parser or a source of production logic."""
import argparse,hashlib,json,pathlib,platform,re,statistics,subprocess,tempfile
ROOT=pathlib.Path(__file__).resolve().parents[2]
import sys
sys.path.insert(0,str(ROOT/'scripts/qualification'))
from structural_probe import REV,PATH
SOURCES=[
 ('2013-01',121332,17761302,[25000,100000]),
 ('2014-09',1000056,None,[1000000]),
]
BASE='https://database.lichess.org/standard/'
RESULT=re.compile(rb'^\[Result "(1-0|0-1|1/2-1/2|\*)"\]\r?$',re.M)
END=re.compile(rb'(?:^|[\t\r\n ])(1-0|0-1|1/2-1/2|\*)$')
def sha_file(p):
 h=hashlib.sha256()
 with p.open('rb') as f:
  for x in iter(lambda:f.read(1<<20),b''):h.update(x)
 return h.hexdigest()
def prepare(archive,full_count,limits,dir):
 # Anchor each game to the exact Lichess export layout. Validate every
 # segment's unique Result header and final result, plus publisher count.
 files={n:((dir/f'{n}.pgn').open('wb'),(dir/f'{n}.tsv').open('w')) for n in limits}
 hashes={n:hashlib.sha256() for n in limits}
 offsets={n:0 for n in limits};comments={n:0 for n in limits}
 count=0;buf=bytearray()
 def consume():
  nonlocal count
  if not buf:return
  game=bytes(buf);trim=game.rstrip(b' \t\r\n\v\f')
  matches=RESULT.findall(game);end=END.search(trim)
  if len(matches)!=1 or end is None or end.group(1)!=matches[0]:
   raise ValueError(f'export-layout/result validation failed at game {count+1}')
  count+=1
  for n,(data,expected) in files.items():
   if count<=n:
    offset=offsets[n];expected.write(f'{offset}\t{offset+len(trim)}\n')
    data.write(game);hashes[n].update(game);offsets[n]+=len(game)
    comments[n]+=int(b'{' in game)
 p=subprocess.Popen(['zstd','-dc',str(archive)],stdout=subprocess.PIPE)
 try:
  for line in p.stdout:
   if line.startswith(b'[Event '):
    consume();buf.clear()
   elif not buf:
    if line.strip():raise ValueError('non-event leading data')
    continue
   buf.extend(line)
   if len(buf)>64*1024*1024:raise ValueError('game exceeds research safety bound')
  consume()
  if p.wait()!=0:raise RuntimeError('zstd failed')
  if count!=full_count:raise ValueError(f'publisher count mismatch {count} != {full_count}')
 finally:
  if p.poll() is None:p.kill();p.wait()
  for f,e in files.values():f.close();e.close()
 return {n:dict(games=n,bytes=offsets[n],sha256=hashes[n].hexdigest(),games_with_brace=comments[n]) for n in limits}
def main():
 a=argparse.ArgumentParser()
 a.add_argument('--cbvault',type=pathlib.Path,required=True)
 a.add_argument('--output',type=pathlib.Path,required=True)
 a.add_argument('--repeats',type=int,default=15)
 args=a.parse_args();here=pathlib.Path(__file__).resolve().parent
 out=dict(scope='real Lichess export structural common-domain benchmark, one worker warm resident input, exact ranges; no semantic or competitive RSS claim',license='CC0',license_url='https://database.lichess.org/',count_url=BASE+'counts.txt',baseline=REV,compiler=subprocess.check_output(['rustc','--version','--verbose'],text=True),machine=platform.uname()._asdict(),sources=[],cases=[])
 args.output.parent.mkdir(parents=True,exist_ok=True)
 def save():args.output.write_text(json.dumps(out,indent=2)+'\n')
 with tempfile.TemporaryDirectory(prefix='pgnvault-real-') as tmp:
  d=pathlib.Path(tmp)
  blob=subprocess.check_output(['git','-C',str(args.cbvault),'show',REV+':'+PATH])
  assert hashlib.sha256(blob).hexdigest()=='bc24e1e190abc6a41e992f412745855541e92bd14049593f20b7143bce992b6d'
  out['baseline_sha256']=hashlib.sha256(blob).hexdigest()
  out['scanner_sha256']=hashlib.sha256((here/'scanner.rs').read_bytes()).hexdigest()
  (d/'split.rs').write_bytes(blob)
  for name in ['scanner.rs','paired.rs']:(d/name).write_bytes((here/name).read_bytes())
  exe=d/'paired';subprocess.run(['rustc','--edition=2024','-C','opt-level=3',str(d/'paired.rs'),'-o',str(exe)],check=True)
  for month,full_count,size,limits in SOURCES:
   url=BASE+f'lichess_db_standard_rated_{month}.pgn.zst'
   archive=d/'source.zst'
   subprocess.run(['curl','--fail','--location','--retry','3','--max-time','300','--output',str(archive),url],check=True)
   if size is not None:assert archive.stat().st_size==size
   s=dict(month=month,url=url,compressed_bytes=archive.stat().st_size,compressed_sha256=sha_file(archive),publisher_game_count=full_count)
   out['sources'].append(s);save()
   c=prepare(archive,full_count,limits,d)
   s['validated_game_count']=full_count;save()
   for n in limits:
    case=dict(month=month,corpus=c[n]);out['cases'].append(case);save()
    r=subprocess.run([str(exe),str(d/f'{n}.pgn'),str(d/f'{n}.tsv'),str(args.repeats)],capture_output=True,text=True)
    if r.returncode:
     # Do not publish arbitrary PGN game content from diagnostics.
     case['error']='paired executable failed exact validation or execution';case['returncode']=r.returncode;save()
     raise RuntimeError(f'paired validation failed {month} {n}')
    rounds={}
    for line in r.stdout.splitlines():
     i,k,v=line.split('\t');rounds.setdefault(int(i),{})[k]=int(v)
    assert len(rounds)==args.repeats and all(len(x)==5 for x in rounds.values())
    keys=['cbvault','scalar','word','bulk','simd']
    case.update(raw_rounds=rounds,median_ns={k:statistics.median(x[k] for x in rounds.values()) for k in keys},paired_speedup={k:statistics.median(x['cbvault']/x[k] for x in rounds.values()) for k in keys[1:]},exact_output_validation=True)
    print(month,n,case['paired_speedup'],flush=True);save()
    (d/f'{n}.pgn').unlink();(d/f'{n}.tsv').unlink()
   archive.unlink()
if __name__=='__main__':main()
