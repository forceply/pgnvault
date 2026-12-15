"""Build independent adapters. Failures are reported, never hidden by omission."""
import json,os,pathlib,shutil,subprocess,sys
root=pathlib.Path(__file__).resolve().parent.parent
d=pathlib.Path(sys.argv[1]).resolve();d.mkdir(parents=True,exist_ok=True)
cb=pathlib.Path(sys.argv[2]).resolve();out={}
def run(args,cwd=None):
 return subprocess.run(args,cwd=cwd,check=True,stdout=subprocess.DEVNULL,stderr=subprocess.PIPE,text=True,timeout=600)
def build(name,fn):
 try:fn();out[name]={'status':'built'}
 except Exception as e:
  out[name]={'status':'failed','error':str(e),'diagnostic':getattr(e,'stderr','')[-3500:]}
 print(name,out[name]['status'],flush=True)
 (d/'build.json').write_text(json.dumps(out,indent=2)+'\n')
def rust():
 p=root/'lab/oracles/rust'
 run(['cargo','build','--release','--manifest-path',str(p/'Cargo.toml')])
 shutil.copy(p/'target/release/pgnvault-oracle-lab',d/'pgn-reader')
 shutil.copy(p/'Cargo.lock',d/'oracle-Cargo.lock')
def cpp():
 p=d/'disservin-src'
 run(['git','clone','--quiet','https://github.com/Disservin/chess-library.git',str(p)])
 run(['git','checkout','--quiet','e6ef6b7a54a38534864f4cdafe8354162cd3e23e'],p)
 run(['g++','-std=c++20','-O3','-DNDEBUG','-I'+str(p/'include'),str(root/'lab/adapters/disservin.cpp'),'-o',str(d/'disservin')])
def go():
 p=d/'go';p.mkdir()
 shutil.copy(root/'lab/adapters/freeeve.go',p/'main.go')
 run(['go','mod','init','pgnvault-lab'],p)
 run(['go','get','github.com/freeeve/pgn/v3@0f6e390609683ceab8da7d0dcadc62aa8ffad38b'],p)
 run(['go','build','-o',str(d/'freeeve'),'.'],p)
 for name in ('go.mod','go.sum'):shutil.copy(p/name,d/name)
def py():
 run([sys.executable,'-m','venv',str(d/'venv')])
 run([str(d/'venv/bin/python'),'-m','pip','install','chess==1.11.2'])
def extract():
 p=d/'extract-src';p.mkdir()
 arc=d/'pgn-extract-26-08.tgz'
 run(['curl','-fsSL','--retry','3','-o',str(arc),'https://www.cs.kent.ac.uk/people/staff/djb/pgn-extract/pgn-extract-26-08.tgz'])
 import hashlib
 (d/'pgn-extract-sha256.txt').write_text(hashlib.sha256(arc.read_bytes()).hexdigest()+'\n')
 assert hashlib.sha256(arc.read_bytes()).hexdigest()=='fe68878e1ae1cf93e7f6f2716b648b4adb89390babeb96c2749867b9a8c06412'
 run(['tar','--warning=no-unknown-keyword','-xzf',str(arc),'-C',str(p)])
 makefile=p/'pgn-extract-26-08/Makefile'
 run(['make','-j2','all'],makefile.parent)
 exe=makefile.parent/'build/bin/pgn-extract'
 assert exe.is_file() and os.access(exe,os.X_OK)
 shutil.copy(exe,d/'pgn-extract')
 (d/'pgn-extract-version.txt').write_text(subprocess.check_output([str(d/'pgn-extract'),'--version'],stderr=subprocess.STDOUT,text=True))
def cbv():
 p=d/'cb';p.mkdir()
 b=subprocess.check_output(['git','-C',str(cb),'show','1833ee88e2c6ceab53e8ad470e2fe2abadc0e4a9:crates/cbvault/src/pgn/split.rs'])
 (p/'split.rs').write_bytes(b);shutil.copy(root/'lab/adapters/cbvault.rs',p/'main.rs')
 run(['rustc','--edition=2024','-O',str(p/'main.rs'),'-o',str(d/'cbvault')])
def dev():
 p=d/'rust-dev';(p/'src').mkdir(parents=True)
 shutil.copy(root/'lab/oracles/rust/src/main.rs',p/'src/main.rs')
 manifest=(root/'lab/oracles/rust/Cargo.toml').read_text()
 for name,version in [('pgn-reader','0.29.2'),('shakmaty','0.30.3')]:
  manifest=manifest.replace(f'{name} = "={version}"',f'{name} = {{ git = "https://github.com/niklasf/shakmaty.git", rev = "a5e14dd26c20d95bf41be0bb5e9165400e345fe6" }}')
 (p/'Cargo.toml').write_text(manifest)
 run(['cargo','build','--release','--manifest-path',str(p/'Cargo.toml')])
 shutil.copy(p/'target/release/pgnvault-oracle-lab',d/'pgn-reader-dev')
 shutil.copy(p/'Cargo.lock',d/'dev-Cargo.lock')
def op():
 p=d/'openpgn-src'
 run(['git','clone','--quiet','https://github.com/openpgn/openpgn.git',str(p)])
 run(['git','checkout','--quiet','c732eec3a16dfedc45b8982e1a6d3e2f8b6acad5'],p)
 run(['gcc','-std=c99','-O3','-I'+str(p/'include'),str(root/'lab/adapters/openpgn.c'),*[str(x) for x in sorted((p/'lib').glob('*.c'))],'-o',str(d/'openpgn')])
def cn():
 p=d/'chessnote-src';p.mkdir()
 shutil.copy(root/'lab/adapters/chessnote.go',p/'main.go')
 run(['go','mod','init','pgnvault-chessnote'],p)
 run(['go','get','github.com/YashBhalodi/chessnote@1c40214a24a6788e9e2fb619d7185a79cafb8405'],p)
 run(['go','build','-o',str(d/'chessnote'),'.'],p)
 for n in ['go.mod','go.sum']:shutil.copy(p/n,d/('chessnote-'+n))
def js():
 p=d/'js';p.mkdir()
 shutil.copy(root/'lab/adapters/js.mjs',p/'main.mjs')
 run(['npm','init','-y'],p)
 run(['npm','install','--ignore-scripts','--save-exact','@echecs/pgn@5.0.0','@mliebelt/pgn-parser@1.5.0','chessops@0.15.2'],p)
 shutil.copy(p/'package-lock.json',d/'js-package-lock.json')
def esca():
 p=root/'lab/adapters/esca'
 run(['cargo','build','--release','--manifest-path',str(p/'Cargo.toml')])
 shutil.copy(p/'target/release/pgnvault-esca-lab',d/'esca')
 shutil.copy(p/'Cargo.lock',d/'esca-Cargo.lock')
def hyvok():
 p=d/'hyvok-src'
 run(['git','clone','--quiet','https://github.com/Hyvok/chessparser.git',str(p)])
 run(['git','checkout','--quiet','21ccccb3940eb576af01e715c636c4b0b3545c60'],p)
 run(['g++','-std=c++17','-O3','-DNDEBUG','-I'+str(p),'-I'+str(p/'inc'),str(root/'lab/adapters/hyvok.cpp'),str(p/'src/PgnParser.cpp'),str(p/'src/Bitboard.cpp'),'-lspdlog','-lfmt','-pthread','-o',str(d/'hyvok')])
def libpgn():
 p=d/'libpgn-src'
 run(['git','clone','--quiet','https://github.com/fwttnnn/libpgn.git',str(p)])
 run(['git','checkout','--quiet','502bc02905161d54f2705ac1be05d8f4466004e1'],p)
 sources=sorted(p.glob('*.c'))+sorted((p/'utils').glob('*.c'))
 run(['gcc','-std=c99','-O3','-DNDEBUG','-D_POSIX_C_SOURCE=200809L','-I'+str(p),str(root/'lab/adapters/libpgn.c'),*[str(x) for x in sources],'-o',str(d/'libpgn')])
def history(name):
 p=root/'lab/oracles'/name
 run(['cargo','build','--release','--manifest-path',str(p/'Cargo.toml')])
 shutil.copy(p/'target/release'/name,d/name)
 shutil.copy(p/'Cargo.lock',d/(name+'-Cargo.lock'))
for name,f in [('pgn-reader',rust),('disservin',cpp),('freeeve',go),('python-chess',py),('pgn-extract',extract),('cbvault',cbv),('pgn-reader-dev',dev),('openpgn',op),('chessnote',cn),('js',js),('esca',esca),('hyvok',hyvok),('libpgn',libpgn),('history09',lambda:history('history09')),('history26',lambda:history('history26'))]:
 if not os.environ.get('LAB_ONLY') or name in os.environ['LAB_ONLY'].split(','):build(name,f)
 else:out[name]={'status':'not-in-wave'}
(d/'build.json').write_text(json.dumps(out,indent=2)+'\n')
