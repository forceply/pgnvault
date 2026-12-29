import csv, json, math, pathlib, statistics, sys
root = pathlib.Path(sys.argv[1]); cells = {}
for block in range(1,5):
    for arm in ['baseline','candidate']:
        with (root / f'{block}-{arm}.csv').open() as f:
            for corpus,lane,count,bytes_,ns in csv.reader(f):
                cell = cells.setdefault(f'{corpus}/{lane}', {'counts':int(count),'bytes':int(bytes_),'baseline':[],'candidate':[]})
                assert cell['counts']==int(count) and cell['bytes']==int(bytes_)
                cell[arm].append(int(ns))
for name, cell in cells.items():
    a,b=cell['baseline'],cell['candidate']; assert len(a)==len(b)==16
    pairs=[statistics.median(b[i:i+4])/statistics.median(a[i:i+4]) for i in range(0,16,4)]
    p95=lambda x:sorted(x)[math.ceil(.95*len(x))-1]
    cell.update(baseline_median_ns=statistics.median(a),candidate_median_ns=statistics.median(b),paired_ratio=math.exp(statistics.mean(math.log(x) for x in pairs)),p95_ratio=p95(b)/p95(a))
print(json.dumps(cells,indent=2))
