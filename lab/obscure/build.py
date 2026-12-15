"""Pinned public upstream builds in disposable CI directories; benchmark-only."""
import json,os,pathlib,shutil,subprocess,sys
root=pathlib.Path(__file__).resolve().parent
d=pathlib.Path(sys.argv[1]).resolve();d.mkdir(parents=True,exist_ok=True)
e=pathlib.Path(sys.argv[2]).resolve();e.mkdir(parents=True,exist_ok=True)
pins={
 'ultrachess':('yahorbarkouski/ultrachess','ddc2e95cbf9c401ef9e25534b00481a82fda0448'),
 'shahmat':('HEKPYTO/SHAHMAT','b20b51a7fd32364dc30ba23dbd2e27a5731d50de'),
 'rookt':('andrewyernau/Rookt','70bd483c7fc9ceedc317f55b0d40c1e6f0463e8a'),
 'minipgn':('churchianity/minipgn','aee93c2a915abb5446178aba3a3ee338b5196336'),
 'winapi':('winapiadmin/pgnparser','75edbbe048bd99c2fc2609dc4a7e60a0a3985779'),
 'pgn-lexer':('lakinwecker/pgn-lexer','8971ecdd5a53e2e72caa24abcdc2164f61e80da9'),
 'iron':('sergentbne/iron_pgn_parser','3d5cb0bf5b5d7674a61b43c4e23098b61aa877be'),
 'rustychess':('prescient/RustyChess','62c9a179997cb5be45606db11cded911b9820584'),
 'chal':('ririyad/chal','816ddbb8988374b85b5289cc0d2323764604c40a'),
 'binding':('vladkvit/rust_pgn_reader_python_binding','4eb023750cdca0ca7388c33b24bfc9eb29664ae8'),
}
def run(cmd,cwd=None):
 return subprocess.run(cmd,cwd=cwd,check=True,stdout=subprocess.DEVNULL,stderr=subprocess.PIPE,text=True,timeout=600)
def build(name):
 n,rev=pins[name];p=d/name;p.mkdir();u=p/'upstream'
 run(['git','clone','--quiet','--filter=blob:none','--no-checkout','https://github.com/'+n+'.git',str(u)])
 run(['git','checkout','--quiet',rev],u)
 if name=='ultrachess':
  examples=u/'rust/core/examples';examples.mkdir(exist_ok=True)
  shutil.copy(root/'ultrachess.rs',examples/'pgnvault_lab.rs')
  run(['cargo','build','--release','--manifest-path',str(u/'Cargo.toml'),'-p','ultrachess-core','--example','pgnvault_lab'],u)
  shutil.copy(u/'target/release/examples/pgnvault_lab',d/(name+'-bin'))
 elif name in ('shahmat','rookt'):
  (p/'src').mkdir();shutil.copy(root/(name+'.rs'),p/'src/main.rs')
  dep={'ultrachess':'ultrachess-core={path="upstream/rust/core"}','shahmat':'shahmat={path="upstream"}','rookt':'anyhow="=1.0.102"'}[name]
  (p/'Cargo.toml').write_text('[package]\nname="lab-'+name+'"\nversion="0.0.0"\nedition="2024"\npublish=false\n[workspace]\n[dependencies]\n'+dep+'\n')
  run(['cargo','build','--release'],p);shutil.copy(p/'target/release'/('lab-'+name),d/(name+'-bin'));shutil.copy(p/'Cargo.lock',e/(name+'-Cargo.lock'))
 elif name=='minipgn':
  run(['gcc','-O3','-std=c11','-I'+str(u),str(root/'minipgn.c'),'-o',str(d/(name+'-bin'))])
 elif name=='winapi':
  run(['cmake','-S',str(u),'-B',str(p/'build'),'-DCMAKE_BUILD_TYPE=Release','-DPGNPARSER_BUILD_TESTS=OFF','-DPGNPARSER_BUILD_EXPORT=OFF'])
  run(['cmake','--build',str(p/'build'),'--target','pgnparser_count_games','-j','2'])
  shutil.copy(p/'build/pgnparser_count_games',d/(name+'-bin'))
 elif name=='pgn-lexer':
  run(['cargo','build','--release','--example','count'],u)
  shutil.copy(u/'target/release/examples/count',d/(name+'-bin'))
 elif name=='iron' or name=='binding':
  v=p/'venv';run([sys.executable,'-m','venv',str(v)])
  run([str(v/'bin/pip'),'install',str(u)])
  run([str(v/'bin/pip'),'freeze'])
 elif name=='rustychess':
  run(['cargo','build','--release','-p','rustychess-core','--example','pgn_check'],u)
  shutil.copy(u/'target/release/examples/pgn_check',d/(name+'-bin'))
 elif name=='chal':
  run(['cargo','build','--release','-p','chal-db','--example','import_bench'],u)
  shutil.copy(u/'target/release/examples/import_bench',d/(name+'-bin'))
 if (u/'Cargo.lock').is_file():shutil.copy(u/'Cargo.lock',e/(name+'-upstream-Cargo.lock'))
out={}
for name in os.environ.get('OBSCURE_ONLY',','.join(pins)).split(','):
 try:
  build(name);out[name]=dict(status='built',repository=pins[name][0],revision=pins[name][1])
 except Exception as exc:
  out[name]=dict(status='build-failed',repository=pins[name][0],revision=pins[name][1],error=str(exc),diagnostic=getattr(exc,'stderr','')[-1800:])
 print(name,out[name]['status'],flush=True)
 (e/'obscure-build.json').write_text(json.dumps(out,indent=2)+'\n')
