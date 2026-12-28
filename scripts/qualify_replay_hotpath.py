#!/usr/bin/env python3
"""Paired compact replay-only qualification against an immutable PgnVault baseline."""
import argparse
import hashlib
import json
import math
import os
from pathlib import Path
import random
import statistics
import subprocess
import tempfile

CORPUS_SHA = "ff6a03c8e83a3727babc5064979edbee395502b14347f37922e97dbf62f42e3a"
FIELDS = ("games", "plies", "errors", "diag_count", "fingerprint", "semantic_digest")


def measure(binary, corpus, mode):
    with tempfile.TemporaryDirectory() as tmp:
        rss_path = Path(tmp) / "rss"
        result = subprocess.check_output(
            ["/usr/bin/time", "-f", "%M", "-o", str(rss_path), binary, corpus, mode],
            text=True,
        )
        data = json.loads(result)
        data["rss_kib"] = int(rss_path.read_text().strip())
        assert data["games"] == 100_000 and data["errors"] == 0, data
        return data


def summarize(samples):
    ns = sorted(observation["ns"] for observation in samples)
    return {
        "median_ns": statistics.median(ns),
        "p95_ns": ns[math.ceil(0.95 * len(ns)) - 1],
        "peak_rss_kib": max(observation["rss_kib"] for observation in samples),
    }


def main():
    p = argparse.ArgumentParser()
    p.add_argument("--corpus", required=True)
    p.add_argument("--candidate", required=True)
    p.add_argument("--reference", action="append", required=True, help="name=absolute binary path")
    p.add_argument("--rounds", type=int, default=8)
    p.add_argument("--output", required=True)
    p.add_argument("--modes", nargs="+", default=["replay-compact", "replay-compact-par"])
    args = p.parse_args()
    assert args.rounds >= 6
    with open(args.corpus, "rb") as source:
        assert hashlib.file_digest(source, "sha256").hexdigest() == CORPUS_SHA
    binaries = dict(item.split("=", 1) for item in args.reference)
    assert "candidate" not in binaries
    binaries["candidate"] = args.candidate
    results = {
        "corpus_sha256": CORPUS_SHA,
        "rounds": args.rounds,
        "runner": os.environ.get("RUNNER_NAME", "local"),
        "revision": os.environ.get("GIT_SHA", "local"),
        "modes": {},
    }
    rng = random.Random(20261228)
    for mode in args.modes:
        observations = {name: [] for name in binaries}
        expected = None

        def verify(data):
            nonlocal expected
            identity = {key: data[key] for key in FIELDS}
            if expected is None:
                expected = identity
            assert identity == expected, (mode, identity, expected)

        for binary in binaries.values():
            verify(measure(binary, args.corpus, mode))
        ordering = []
        for _ in range(args.rounds):
            order = list(binaries)
            rng.shuffle(order)
            ordering.append(order)
            for name in order:
                data = measure(binaries[name], args.corpus, mode)
                verify(data)
                observations[name].append(data)
        summary = {name: summarize(samples) for name, samples in observations.items()}
        candidate = summary["candidate"]
        comparisons = {}
        for name, reference in summary.items():
            if name == "candidate":
                continue
            ratios = [
                new["ns"] / old["ns"]
                for new, old in zip(observations["candidate"], observations[name])
            ]
            comparisons[name] = {
                "paired_median_ratio": statistics.median(ratios),
                "median_ratio": candidate["median_ns"] / reference["median_ns"],
                "p95_ratio": candidate["p95_ns"] / reference["p95_ns"],
                "rss_ratio": candidate["peak_rss_kib"] / reference["peak_rss_kib"],
            }
        results["modes"][mode] = {
            "identity": expected,
            "observation_order": ordering,
            "observations": observations,
            "summary": summary,
            "comparisons": comparisons,
        }
    path = Path(args.output)
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(json.dumps(results, indent=2) + "\n")
    print(json.dumps({mode: data["comparisons"] for mode, data in results["modes"].items()}, indent=2))


if __name__ == "__main__":
    main()
