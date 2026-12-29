import csv, json, math, pathlib, statistics, sys
root=pathlib.Path(sys.argv[1]);cells={};arms=['baseline','control','giga_only','combined_old','candidate'];identity={}
for block in range(1,5):
    for arm in arms:
        for c,l,n,b,ns in csv.reader((root/f'{block}-{arm}.csv').open()):
            k=f'{c}/{l}';assert identity.setdefault(k,(n,b))==(n,b)
            cells.setdefault(k,{a:[] for a in arms})[arm].append(int(ns))
        for mode in ['replay-compact','replay-compact-par']:
            for r in [1,2]:
                p=json.loads((root/f'{block}-{arm}-{mode}-{r}.json').read_text())
                # All non-time payload fields are exact semantic identity.
                ns=p.pop('ns');assert identity.setdefault(mode,p)==p,(mode,arm,p,identity[mode]);cells.setdefault(mode,{a:[] for a in arms})[arm].append(ns)
summary={}
for lane,c in cells.items():
    n=2 if lane.startswith('replay-compact') else 4
    a=c['baseline'];assert len(a)==4*n
    results={}
    for arm in arms:
        b=c[arm];assert len(b)==len(a)
        pairs=[statistics.median(b[i:i+n])/statistics.median(a[i:i+n]) for i in range(0,len(a),n)]
        p95=lambda x:sorted(x)[math.ceil(.95*len(x))-1]
        results[arm]=dict(median_ns=statistics.median(b),paired_ratio=math.exp(statistics.mean(map(math.log,pairs))),p95_ratio=p95(b)/p95(a),pairs=pairs)
    summary[lane]={'raw':c,'outcomes':results,'identity':identity[lane]}
print(json.dumps(summary,indent=2))
