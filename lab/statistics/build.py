import pathlib,sys,subprocess,os,shutil,json
root=pathlib.Path(__file__).resolve().parent;d,e=map(pathlib.Path,sys.argv[1:3]);d=d.resolve();e=e.resolve()
d.mkdir(parents=True,exist_ok=True)
out={}
def run(name,fn):
 try:fn();out[name]={'status':'built'}
 except Exception as exc:out[name]={'status':'failed','error':str(exc)}
 (e/'statistics-build.json').write_text(json.dumps(out,indent=2)+'\n')
def reader(name,manifest,flags=None,profile=None):
 p=d/name;p.mkdir();(p/'src').mkdir()
 shutil.copy(root/'reader.rs',p/'src/main.rs')
 (p/'Cargo.toml').write_text(manifest + (profile or ''))
 subprocess.run(['cargo','build','--release'],cwd=p,check=True,env={**os.environ,**({'RUSTFLAGS':flags} if flags else {})})
 shutil.copy(p/'target/release'/'pgnvault-oracle-lab',d/('reader-'+name))
 shutil.copy(p/'Cargo.lock',e/(name+'-stats-Cargo.lock'))
m=(root.parent/'oracles/rust/Cargo.toml').read_text()
run('reader-release',lambda:reader('release',m))
run('reader-release-native',lambda:reader('release-native',m,'-C target-cpu=native'))
fat='\n[profile.release]\nlto = "fat"\ncodegen-units = 1\n'
thin='\n[profile.release]\nlto = "thin"\ncodegen-units = 1\n'
run('reader-release-fat',lambda:reader('release-fat',m,profile=fat))
run('reader-release-thin',lambda:reader('release-thin',m,profile=thin))
run('reader-release-fat-native',lambda:reader('release-fat-native',m,'-C target-cpu=native',fat))
for n,v in [('pgn-reader','0.29.2'),('shakmaty','0.30.3')]:
 m=m.replace(f'{n} = "={v}"',f'{n} = {{ git = "https://github.com/niklasf/shakmaty.git", rev = "a5e14dd26c20d95bf41be0bb5e9165400e345fe6" }}')
run('reader-dev',lambda:reader('dev',m))
run('reader-dev-native',lambda:reader('dev-native',m,'-C target-cpu=native'))
run('reader-dev-fat',lambda:reader('dev-fat',m,profile=fat))
run('reader-dev-fat-native',lambda:reader('dev-fat-native',m,'-C target-cpu=native',fat))
def mini():
 u=d/'minipgn'
 subprocess.run(['git','clone','--quiet','https://github.com/churchianity/minipgn.git',str(u)],check=True)
 subprocess.run(['git','checkout','--quiet','aee93c2a915abb5446178aba3a3ee338b5196336'],cwd=u,check=True)
 subprocess.run(['gcc','-O3','-std=c11','-I'+str(u),str(root/'minipgn.c'),'-o',str(d/'minipgn-bin')],check=True)
run('minipgn',mini)
def winapi(name='winapi',revision='75edbbe048bd99c2fc2609dc4a7e60a0a3985779',flags=''):
 u=d/name
 subprocess.run(['git','clone','--quiet','https://github.com/winapiadmin/pgnparser.git',str(u)],check=True)
 subprocess.run(['git','checkout','--quiet',revision],cwd=u,check=True)
 subprocess.run(['cmake','-S',str(u),'-B',str(u/'build'),'-DCMAKE_BUILD_TYPE=Release','-DPGNPARSER_BUILD_TESTS=OFF','-DPGNPARSER_BUILD_EXPORT=OFF','-DCMAKE_CXX_FLAGS='+flags],check=True)
 subprocess.run(['cmake','--build',str(u/'build'),'--target','pgnparser_count_games','-j','2'],check=True)
 shutil.copy(u/'build/pgnparser_count_games',d/(name+'-bin'))
run('winapi',winapi)

run('winapi-native',lambda:winapi('winapi-native',flags='-march=native'))
run('winapi-lto',lambda:winapi('winapi-lto',flags='-flto'))
run('winapi-parent',lambda:winapi('winapi-parent',revision='2eeda2d'))
