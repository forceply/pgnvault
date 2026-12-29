#!/usr/bin/env python3
"""Bounded direct current-release regression control; both exact immutable sources."""
import hashlib, json, math, os, pathlib, statistics, subprocess, sys, tempfile, time
corpus, a, b, output = map(pathlib.Path,sys.argv[1:5])
sha=hashlib.sha256(corpus.read_bytes()).hexdigest()
assert sha=="ff6a03c8e83a3727babc5064979edbee395502b14347f37922e97dbf62f42e3a"
orders=["ABBA","BAAB"]*3
report={"baseline":"9e63e018fe5be55bae7132c815b9a9462a278155","candidate":"da53c8c96bc90d39bca754d9810fcb736ae459f7","sha":sha,"workers":4,"modes":{}}
env=dict(os.environ,PGNVAULT_WORKERS="4")
with tempfile.TemporaryDirectory() as tmp:
    perf=pathlib.Path(tmp)/"perf"
    for mode in ("stats-par","replay-compact","replay-compact-par"):
        raw=[]; pairs=[]; expected=None
        for block, order in enumerate(orders):
            for arm in order:
                start=time.perf_counter_ns()
                x=subprocess.check_output(["/usr/bin/time","-f","%U %S %M","-o",str(perf),str({"A":a,"B":b}[arm]),str(corpus),mode],text=True,env=env)
                wall=time.perf_counter_ns()-start
                data=json.loads(x); u,s,rss=perf.read_text().split()
                assert data["games"]==100000 and data["errors"]==0 and data["diag_count"]==0
                identity={k:v for k,v in data.items() if k!="ns"}
                if expected is None:expected=identity
                assert expected==identity,(mode,expected,identity)
                raw.append(dict(**data,arm=arm,block=block,order=order,wall_ns=wall,user_cpu_s=float(u),system_cpu_s=float(s),rss_kib=int(rss)))
            rr=[x for x in raw if x["block"]==block]
            metrics={}
            for key in ("ns","wall_ns","rss_kib"):
                old=[x[key] for x in rr if x["arm"]=="A"];new=[x[key] for x in rr if x["arm"]=="B"]
                metrics[key]={"speedup":statistics.median(old)/statistics.median(new),"same_A":old[0]/old[1],"same_B":new[0]/new[1]}
            pairs.append(metrics)
        summary={}
        for metric in ("ns","wall_ns","rss_kib"):
            logs=[math.log(x[metric]["speedup"]) for x in pairs];mean=statistics.mean(logs);ci=2.571*statistics.stdev(logs)/math.sqrt(len(logs))
            A=sorted(x[metric] for x in raw if x["arm"]=="A");B=sorted(x[metric] for x in raw if x["arm"]=="B")
            p95=lambda x:x[math.ceil(.95*len(x))-1]
            summary[metric]=dict(speedup=math.exp(mean),ci95_low=math.exp(mean-ci),ci95_high=math.exp(mean+ci),median_A=statistics.median(A),median_B=statistics.median(B),p95_A=p95(A),p95_B=p95(B),max_A=max(A),max_B=max(B))
        report["modes"][mode]=dict(identity=expected,raw=raw,pairs=pairs,summary=summary)
        print(mode,json.dumps(summary),flush=True)
        output.parent.mkdir(parents=True,exist_ok=True)
        output.write_text(json.dumps(report,indent=2)+"\n")
