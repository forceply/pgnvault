#!/usr/bin/env python3
"""Matched ABBA/BAAB pairs, exact output bytes, no timed allocation instrumentation."""
import argparse
import hashlib
import json
import math
import pathlib
import statistics
import subprocess
import tempfile

p = argparse.ArgumentParser()
p.add_argument("--binaries", type=pathlib.Path, required=True)
p.add_argument("--real", type=pathlib.Path, required=True)
p.add_argument("--rich", type=pathlib.Path, required=True)
p.add_argument("--output", type=pathlib.Path, required=True)
a = p.parse_args()
a.output.parent.mkdir(parents=True, exist_ok=True)
raw = []
summary = []
allocation = []
orders = ["ABBA", "BAAB"] * 3
for corpus_name, corpus in (("real-25k", a.real), ("rich", a.rich)):
    source_sha = hashlib.sha256(corpus.read_bytes()).hexdigest()
    for mode in ("document", "movetext", "parse", "consumer-write", "consumer-combined"):
        binary = "consumer" if mode.startswith("consumer") else "bench"
        output_identity = None
        rounds = []
        with tempfile.TemporaryDirectory() as tmp:
            out = pathlib.Path(tmp) / "out.pgn"
            perf = pathlib.Path(tmp) / "perf"
            for block, order in enumerate(orders):
                samples = {"A": [], "B": []}
                for arm in order:
                    command = ["/usr/bin/time", "-f", "%U %S %M", "-o", str(perf),
                               str(a.binaries / f"{arm}-{binary}"), mode, str(corpus), str(out)]
                    r = json.loads(subprocess.check_output(command, text=True))
                    user_cpu, system_cpu, rss = perf.read_text().split()
                    result_sha = hashlib.sha256(out.read_bytes()).hexdigest()
                    identity = (result_sha, r["games"], r.get("plies"), r["bytes"])
                    if output_identity is None:
                        output_identity = identity
                    assert identity == output_identity, (corpus_name, mode, identity, output_identity)
                    r.update(corpus=corpus_name, input_sha256=source_sha, arm=arm,
                             block=block, order=order, output_sha256=result_sha,
                             user_cpu_s=float(user_cpu), system_cpu_s=float(system_cpu), rss_kib=int(rss))
                    samples[arm].append(r)
                    raw.append(r)
                A, B = samples["A"], samples["B"]
                ar = [x["ns"] for x in A]
                br = [x["ns"] for x in B]
                rounds.append(dict(ratio=statistics.median(ar)/statistics.median(br),
                                   control_A=ar[0]/ar[1], control_B=br[0]/br[1]))
            if not mode.startswith("consumer"):
                for arm in "AB":
                    r = json.loads(subprocess.check_output(
                        [str(a.binaries / f"{arm}-alloc"),mode,str(corpus),str(out)], text=True))
                    ident = (hashlib.sha256(out.read_bytes()).hexdigest(),r["games"],r["plies"],r["bytes"])
                    assert ident == output_identity
                    r.update(corpus=corpus_name,arm=arm,output_sha256=ident[0])
                    allocation.append(r)
        logs = [math.log(x["ratio"]) for x in rounds]
        avg = statistics.mean(logs)
        ci = 2.571 * statistics.stdev(logs)/math.sqrt(len(logs))
        rows = [r for r in raw if r["corpus"] == corpus_name and r["mode"] == mode]
        med = {arm: {k:statistics.median(r[k] for r in rows if r["arm"]==arm)
                     for k in ("ns","rss_kib","user_cpu_s","system_cpu_s")} for arm in "AB"}
        summary.append(dict(corpus=corpus_name,mode=mode,identity=output_identity,rounds=rounds,
                            median=med,geo_ratio=math.exp(avg),ci95_low=math.exp(avg-ci),ci95_high=math.exp(avg+ci)))
        print(corpus_name, mode, summary[-1], flush=True)
        a.output.write_text(json.dumps(dict(summary=summary,raw=raw,allocation=allocation),indent=2)+"\n")
