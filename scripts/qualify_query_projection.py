"""Exact output strings and paired raw query timings, no baseline substitution."""
import json, math, os, pathlib, statistics, subprocess, sys, tempfile

a, b, corpus, output = sys.argv[1:]
rows = []
identity = {}
for block in range(6):
    order = "ABBA" if block % 2 == 0 else "BAAB"
    for arm in order:
        with tempfile.TemporaryDirectory() as tmp:
            time_file = pathlib.Path(tmp) / "time"
            proc = subprocess.run(
                ["/usr/bin/time", "-f", "%e %U %S %M", "-o", str(time_file),
                 a if arm == "A" else b, corpus],
                text=True, capture_output=True, check=True,
            )
            wall, user, system, rss = map(float, time_file.read_text().split())
        lanes = {}
        for line in proc.stdout.splitlines():
            label, ns, digest, length, actual = line.split("\t", 4)
            assert len(actual.encode()) == int(length), (label, length)
            assert label not in lanes
            assert identity.setdefault(label, actual) == actual, (label, arm, block)
            lanes[label] = {"ns": int(ns), "digest": digest, "length": int(length)}
        assert len(lanes) == 7 and set(lanes) == set(identity)
        row = dict(arm=arm, block=block, order=order, wall_s=wall, user_s=user,
                   system_s=system, peak_rss_kib=rss, lanes=lanes)
        rows.append(row)
        # Preserve actual progress and complete raw rows on any failure.
        pathlib.Path(output).write_text(json.dumps(dict(
            baseline="9e63e018fe5be55bae7132c815b9a9462a278155",
            candidate=os.environ["GITHUB_SHA"], corpus_sha=os.environ["BENCH_CORPUS_SHA256"],
            identity=identity, raw=rows), indent=2))
        print(arm, block, lanes, flush=True)
        print("resources", arm, block, wall, user, system, rss, flush=True)
def interval(vals):
    m=statistics.mean(vals)
    h=2.5705818356*statistics.stdev(vals)/math.sqrt(len(vals))
    return [math.exp(x) for x in (m,m-h,m+h)]
summary={}
for lane in identity:
    paired=[]
    aa=[]
    bb=[]
    for block in range(6):
        av=[r["lanes"][lane]["ns"] for r in rows if r["block"]==block and r["arm"]=="A"]
        bv=[r["lanes"][lane]["ns"] for r in rows if r["block"]==block and r["arm"]=="B"]
        paired.append(statistics.mean(map(math.log,av))-statistics.mean(map(math.log,bv)))
        aa.append(math.log(av[0]/av[1]))
        bb.append(math.log(bv[0]/bv[1]))
    summary[lane]={"A_over_B":interval(paired),"A_over_A":interval(aa),"B_over_B":interval(bb)}
print(json.dumps(summary,indent=2))
