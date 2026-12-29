import hashlib,json,os,random,statistics,subprocess,sys,pathlib,math,platform
out=pathlib.Path('evidence');out.mkdir(exist_ok=True)
lanes=[
 ('endpoint-200','bench.mjs',['pv','giga','ops','chessjs','echecs','mliebelt','pgnparser','cm'],'b23fe4b16a6c63f0a402d37ce1d2e0170f8c7919f9a749d90a8697056a9d8f5f'),
 ('board96-moves2-1000','batch-import.mjs',['pv','giga','ops','echecs','mliebelt','pgnparser'],'e2f2a0c57721f6ecc7d9428b01d52ca886701e51dc6cd8a1078f8d03ed60ed93'),
 ('checked-roundtrip-193','checked-write.mjs',['pv','giga','ops','echecs','cm','chessjs'],'ccdb7fb519a10d392676350be48e0fca26707ce4f5372f19c220c9222270aaaa'),
]
def verify_fixture(p,sha,n):
 games=json.load(open(p));assert len(games)==n
 assert hashlib.sha256(''.join(games).encode()).hexdigest()==sha
verify_fixture('games.json','88c27951eb8b14103c8de319e6251bd7b40f2c30ef8c184d83535108947e4c24',200)
verify_fixture('games-1000.json','48151cb729ac01cb28db52f4b4d59a50dc9bd2ebb814019a68e78ada4120cfe7',1000)
meta={'node':subprocess.check_output(['node','--version'],text=True).strip(),'npm':subprocess.check_output(['npm','--version'],text=True).strip(),'platform':platform.platform(),'machine':platform.machine(),'cpu':subprocess.check_output(['lscpu'],text=True),'packages':json.loads(subprocess.check_output(['npm','ls','--all','--json'],text=True)),'package_lock_sha256':hashlib.sha256(pathlib.Path('package-lock.json').read_bytes()).hexdigest(),'blocks':5,'seed':712945}
(out/'environment.json').write_text(json.dumps(meta,indent=2))
rng=random.Random(meta['seed']);summary={}
for lane,script,arms,digest in lanes:
 rows=[]
 for block in range(5):
  order=arms[:];rng.shuffle(order)
  for arm in order:
   env=os.environ.copy()
   if lane=='board96-moves2-1000':env['CORPUS']='games-1000.json'
   r=subprocess.run(['node',script,arm],env=env,text=True,capture_output=True,check=True)
   x=json.loads(r.stdout);x.update(block=block,order=order,lane=lane)
   if script=='bench.mjs': assert x['digest']==digest and x['stable'] and not x['errors'],x
   else:
    for z in [x['first'],*x['warm']]:assert z['digest']==digest and z.get('equal',True) and z.get('games',1000)==1000,x
   with (out/'raw.jsonl').open('a') as f:f.write(json.dumps(x)+'\n')
   rows.append(x)
 def median(row):return statistics.median([z if isinstance(z,(int,float)) else z['ms'] for z in row['warm']])
 by={arm:{x['block']:x for x in rows if x['arm']==arm} for arm in arms};p=by['pv']
 summary[lane]={}
 for arm,v in by.items():
  logs=[math.log(median(v[i])/median(p[i])) for i in range(5)]
  m=statistics.mean(logs);d=2.776445*statistics.stdev(logs)/math.sqrt(5)
  summary[lane][arm]={'warm_ms':statistics.median(median(x) for x in v.values()),'first_ms':statistics.median(x.get('firstMs',x.get('first',{}).get('ms')) for x in v.values()),'cold_ms':statistics.median(x.get('coldMs',x.get('cold')) for x in v.values()),'rss_kib':statistics.median(x['rss'] for x in v.values()),'peer_over_pv':math.exp(m),'ci95':[math.exp(m-d),math.exp(m+d)]}
 (out/'summary.json').write_text(json.dumps(summary,indent=2))
r=subprocess.run(['node','rich.mjs'],capture_output=True,text=True,check=True)
(out/'rich.jsonl').write_text(r.stdout)
assert len([x for x in map(json.loads,r.stdout.splitlines()) if x['arm']=='pv' and x.get('exact')])==4
with (out/'SHA256SUMS').open('w') as f:
 for p in sorted(out.iterdir()):
  if p.name!='SHA256SUMS':f.write(hashlib.sha256(p.read_bytes()).hexdigest()+'  '+p.name+'\n')
print(json.dumps(summary,indent=2))
