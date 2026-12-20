#!/usr/bin/env bash
set -euo pipefail
EPHEMERAL="$(mktemp -d "$RUNNER_TEMP/ephemeral.XXXXXX")"
BIN_DIR="$EPHEMERAL/bin"
mkdir -p "$BIN_DIR" bench-out
trap 'rm -rf "$EPHEMERAL"' EXIT

# 1. pgn-reader 0.29.2 + shakmaty 0.30.3 (GPL-3.0 black-box CLI, built strictly in $EPHEMERAL)
PR_DIR="$EPHEMERAL/pgn-reader-harness"
mkdir -p "$PR_DIR/src"
cat > "$PR_DIR/Cargo.toml" << 'TOML'
[package]
name = "cmp-pgn-reader"
version = "0.1.0"
edition = "2024"

[dependencies]
pgn-reader = "=0.29.2"
TOML

cat > "$PR_DIR/src/main.rs" << 'RS'
use std::fs;
use std::io;
use std::ops::ControlFlow;
use std::time::Instant;

use pgn_reader::shakmaty::{Chess, Position};
use pgn_reader::{Nag, Outcome, RawComment, RawTag, Reader, SanPlus, Skip, Visitor};

const FNV_OFFSET: u64 = 14_695_981_039_346_656_037;
const FNV_PRIME: u64 = 1_099_511_628_211;

struct SkipVisitor;
impl Visitor for SkipVisitor {
    type Tags = ();
    type Movetext = ();
    type Output = ();
    fn begin_tags(&mut self) -> ControlFlow<Self::Output, Self::Tags> {
        ControlFlow::Break(())
    }
    fn begin_movetext(&mut self, _: Self::Tags) -> ControlFlow<Self::Output, Self::Movetext> {
        ControlFlow::Break(())
    }
    fn end_game(&mut self, _: Self::Movetext) -> Self::Output {}
}

#[derive(Default)]
struct StatsAcc {
    tags: u64,
    san: u64,
    nags: u64,
    comments: u64,
    variations: u64,
    results: u64,
}
struct StatsVisitor;
impl Visitor for StatsVisitor {
    type Tags = u64;
    type Movetext = StatsAcc;
    type Output = StatsAcc;
    fn begin_tags(&mut self) -> ControlFlow<Self::Output, Self::Tags> {
        ControlFlow::Continue(0)
    }
    fn tag(&mut self, tags: &mut Self::Tags, _name: &[u8], _value: RawTag<'_>) -> ControlFlow<Self::Output> {
        *tags += 1;
        ControlFlow::Continue(())
    }
    fn begin_movetext(&mut self, tags: Self::Tags) -> ControlFlow<Self::Output, Self::Movetext> {
        ControlFlow::Continue(StatsAcc { tags, ..Default::default() })
    }
    fn san(&mut self, m: &mut Self::Movetext, _san_plus: SanPlus) -> ControlFlow<Self::Output> {
        m.san += 1;
        ControlFlow::Continue(())
    }
    fn nag(&mut self, m: &mut Self::Movetext, _nag: Nag) -> ControlFlow<Self::Output> {
        m.nags += 1;
        ControlFlow::Continue(())
    }
    fn comment(&mut self, m: &mut Self::Movetext, _c: RawComment<'_>) -> ControlFlow<Self::Output> {
        m.comments += 1;
        ControlFlow::Continue(())
    }
    fn begin_variation(&mut self, m: &mut Self::Movetext) -> ControlFlow<Self::Output, Skip> {
        m.variations += 1;
        ControlFlow::Continue(Skip(false))
    }
    fn outcome(&mut self, m: &mut Self::Movetext, _o: Outcome) -> ControlFlow<Self::Output> {
        m.results += 1;
        ControlFlow::Continue(())
    }
    fn end_game(&mut self, m: Self::Movetext) -> Self::Output {
        m
    }
}

struct LexicalVisitor;
impl Visitor for LexicalVisitor {
    type Tags = ();
    type Movetext = u64;
    type Output = u64;
    fn begin_tags(&mut self) -> ControlFlow<Self::Output, Self::Tags> {
        ControlFlow::Continue(())
    }
    fn begin_movetext(&mut self, _: Self::Tags) -> ControlFlow<Self::Output, Self::Movetext> {
        ControlFlow::Continue(0)
    }
    fn san(&mut self, m: &mut Self::Movetext, _san_plus: SanPlus) -> ControlFlow<Self::Output> {
        *m += 1;
        ControlFlow::Continue(())
    }
    fn end_game(&mut self, m: Self::Movetext) -> Self::Output {
        m
    }
}

struct LegalVisitor {
    errors: u64,
}
impl Visitor for LegalVisitor {
    type Tags = ();
    type Movetext = (Chess, u64);
    type Output = u64;
    fn begin_tags(&mut self) -> ControlFlow<Self::Output, Self::Tags> {
        ControlFlow::Continue(())
    }
    fn begin_movetext(&mut self, _: Self::Tags) -> ControlFlow<Self::Output, Self::Movetext> {
        ControlFlow::Continue((Chess::default(), 0))
    }
    fn san(&mut self, m: &mut Self::Movetext, san_plus: SanPlus) -> ControlFlow<Self::Output> {
        match san_plus.san.to_move(&m.0) {
            Ok(mv) => {
                m.0.play_unchecked(mv);
                m.1 += 1;
                ControlFlow::Continue(())
            }
            Err(_) => {
                self.errors += 1;
                ControlFlow::Break(m.1)
            }
        }
    }
    fn end_game(&mut self, m: Self::Movetext) -> Self::Output {
        m.1
    }
}

fn run_with<R: io::Read>(mut reader: Reader<R>, mode: &str) {
    let t0 = Instant::now();
    match mode {
        "skip" => {
            let mut v = SkipVisitor;
            let mut games = 0u64;
            while reader.read_game(&mut v).unwrap().is_some() {
                games += 1;
            }
            let ns = t0.elapsed().as_nanos();
            println!("{{\"mode\":\"skip\",\"games\":{games},\"errors\":0,\"ns\":{ns}}}");
        }
        "stats" => {
            let mut v = StatsVisitor;
            let mut games = 0u64;
            let mut tot = StatsAcc::default();
            while let Some(st) = reader.read_game(&mut v).unwrap() {
                games += 1;
                tot.tags += st.tags;
                tot.san += st.san;
                tot.nags += st.nags;
                tot.comments += st.comments;
                tot.variations += st.variations;
                tot.results += st.results;
            }
            let ns = t0.elapsed().as_nanos();
            println!(
                "{{\"mode\":\"stats\",\"games\":{games},\"tags\":{},\"san\":{},\"nags\":{},\"comments\":{},\"variations\":{},\"results\":{},\"errors\":0,\"ns\":{ns}}}",
                tot.tags, tot.san, tot.nags, tot.comments, tot.variations, tot.results
            );
        }
        "lexical" => {
            let mut v = LexicalVisitor;
            let mut games = 0u64;
            let mut plies = 0u64;
            let mut fp = FNV_OFFSET;
            while let Some(gp) = reader.read_game(&mut v).unwrap() {
                games += 1;
                plies += gp;
                fp = (fp ^ gp).wrapping_mul(FNV_PRIME);
            }
            let ns = t0.elapsed().as_nanos();
            println!("{{\"mode\":\"lexical\",\"games\":{games},\"plies\":{plies},\"errors\":0,\"fingerprint\":{fp},\"ns\":{ns}}}");
        }
        "legal" => {
            let mut v = LegalVisitor { errors: 0 };
            let mut games = 0u64;
            let mut plies = 0u64;
            let mut fp = FNV_OFFSET;
            while let Some(gp) = reader.read_game(&mut v).unwrap() {
                games += 1;
                plies += gp;
                fp = (fp ^ gp).wrapping_mul(FNV_PRIME);
            }
            let ns = t0.elapsed().as_nanos();
            println!("{{\"mode\":\"legal\",\"games\":{games},\"plies\":{plies},\"errors\":{},\"fingerprint\":{fp},\"ns\":{ns}}}", v.errors);
        }
        other => panic!("unknown mode: {other}"),
    }
}

fn main() {
    let mut args = std::env::args().skip(1);
    let path = args.next().expect("path");
    let mode = args.next().expect("mode");
    let io_mode = args.next().unwrap_or_else(|| "resident".into());
    if io_mode == "file" {
        let f = fs::File::open(&path).expect("open");
        run_with(Reader::new(f), &mode);
    } else {
        let data = fs::read(&path).expect("read");
        run_with(Reader::new(io::Cursor::new(&data)), &mode);
    }
}
RS

cargo +1.97.1 build --release --manifest-path "$PR_DIR/Cargo.toml"
cp "$PR_DIR/target/release/cmp-pgn-reader" "$BIN_DIR/cmp-pgn-reader"
rm -rf "$PR_DIR"

# 2. Disservin/chess-library (MIT C++20) strictly in $EPHEMERAL
DISS_DIR="$EPHEMERAL/disservin-src"
DISS_SLUG="Disservin/chess-library"
git clone --quiet "https://github.com/${DISS_SLUG}.git" "$DISS_DIR"
git -C "$DISS_DIR" checkout --quiet e6ef6b7a54a38534864f4cdafe8354162cd3e23e
cat > "$EPHEMERAL/disservin.cpp" << 'CPP'
#include "chess.hpp"
#include <chrono>
#include <cstdint>
#include <fstream>
#include <iostream>
#include <sstream>
#include <string>
#include <string_view>

class Counter : public chess::pgn::Visitor {
public:
    uint64_t games = 0, plies = 0, n = 0, errors = 0, digest = 14695981039346656037ull;
    bool legal;
    chess::Board board;
    explicit Counter(bool l) : legal(l) {}
    void startPgn() override { n = 0; if (legal) board = chess::Board(); }
    void header(std::string_view, std::string_view) override {}
    void startMoves() override {}
    void move(std::string_view san, std::string_view) override {
        if (san.empty()) return;
        ++n;
        if (legal) {
            auto m = chess::uci::parseSan(board, san);
            board.makeMove(m);
        }
    }
    void endPgn() override {
        ++games;
        plies += n;
        digest = (digest ^ n) * 1099511628211ull;
    }
};

int main(int argc, char** argv) {
    if (argc < 3) return 1;
    std::ifstream f(argv[1], std::ios::binary);
    if (!f) return 1;
    std::string data((std::istreambuf_iterator<char>(f)), {});
    std::istringstream input(std::move(data));
    Counter v(std::string_view(argv[2]) == "legal");
    auto t = std::chrono::steady_clock::now();
    chess::pgn::StreamParser parser(input);
    if (parser.readGames(v)) return 2;
    auto ns = std::chrono::duration_cast<std::chrono::nanoseconds>(
        std::chrono::steady_clock::now() - t
    ).count();
    std::cout << "{\"mode\":\"" << argv[2] << "\",\"games\":" << v.games
              << ",\"plies\":" << v.plies << ",\"errors\":" << v.errors
              << ",\"fingerprint\":" << v.digest << ",\"ns\":" << ns << "}\n";
}
CPP
g++ -std=c++20 -O3 -DNDEBUG -I"$DISS_DIR/include" "$EPHEMERAL/disservin.cpp" -o "$BIN_DIR/cmp-disservin"
rm -rf "$DISS_DIR" "$EPHEMERAL/disservin.cpp"

# 3. winapiadmin/pgnparser (AGPL-3.0 black-box CLI, built strictly in $EPHEMERAL and deleted immediately)
WINAPI_DIR="$EPHEMERAL/winapi-src"
WINAPI_SLUG="winapiadmin/pgnparser"
git clone --quiet "https://github.com/${WINAPI_SLUG}.git" "$WINAPI_DIR"
git -C "$WINAPI_DIR" checkout --quiet 75edbbe048bd99c2fc2609dc4a7e60a0a3985779
cmake -S "$WINAPI_DIR" -B "$WINAPI_DIR/build" -DCMAKE_BUILD_TYPE=Release -DPGNPARSER_BUILD_TESTS=OFF -DPGNPARSER_BUILD_EXPORT=OFF >/dev/null
cmake --build "$WINAPI_DIR/build" --target pgnparser_count_games -j "$(nproc)" >/dev/null
cp "$WINAPI_DIR/build/pgnparser_count_games" "$BIN_DIR/cmp-winapi"
rm -rf "$WINAPI_DIR"

CORPUS="$RUNNER_TEMP/corpus/lichess-100k.pgn"
CORPUS10K="$RUNNER_TEMP/corpus/lichess-10k.pgn"
PV_BIN="$PWD/target/release/pgnvault_bench_cli"
PR_BIN="$BIN_DIR/cmp-pgn-reader"
DS_BIN="$BIN_DIR/cmp-disservin"
WA_BIN="$BIN_DIR/cmp-winapi"

python3 - "$CORPUS" "$CORPUS10K" "$PV_BIN" "$PR_BIN" "$DS_BIN" "$WA_BIN" "${RUNNER_NAME:-local}" "${GIT_SHA:-unknown}" "bench-out/results.json" << 'PY'
import json, math, os, platform, re, statistics, subprocess, sys, tempfile, time

corpus, corpus10k, pv_bin, pr_bin, ds_bin, wa_bin, runner, sha, out_json = sys.argv[1:10]
corpus_bytes = os.path.getsize(corpus)
expected_games = 100000
expected_plies = 6717385
expected_fp = 14859471912084667124
rounds = 6
T_CRIT_DF5 = 2.5705818366147395

cases = [
    ("skip", "pgn-reader (file)",               [pr_bin, corpus, "skip", "file"]),
    ("skip", "pgn-reader (resident)",           [pr_bin, corpus, "skip", "resident"]),
    ("skip", "pgnvault-core (P0 file)",         [pv_bin, corpus, "skip", "file"]),
    ("skip", "pgnvault-core (P0 resident)",     [pv_bin, corpus, "skip", "resident"]),
    ("stats", "winapi/pgnparser (C++ mmap)",    [wa_bin, corpus]),
    ("stats", "pgn-reader (file)",              [pr_bin, corpus, "stats", "file"]),
    ("stats", "pgn-reader (resident)",          [pr_bin, corpus, "stats", "resident"]),
    ("stats", "pgnvault-core (P2 file)",        [pv_bin, corpus, "stats", "file"]),
    ("stats", "pgnvault-core (P2 resident)",    [pv_bin, corpus, "stats", "resident"]),
    ("stats", "pgnvault-core (P8 par)",         [pv_bin, corpus, "stats-par"]),
    ("lexical", "pgn-reader (resident)",        [pr_bin, corpus, "lexical", "resident"]),
    ("lexical", "disservin (C++20)",            [ds_bin, corpus, "lexical"]),
    ("lexical", "pgnvault-core (P3 file)",      [pv_bin, corpus, "lexical", "file"]),
    ("lexical", "pgnvault-core (P3 res)",       [pv_bin, corpus, "lexical", "resident"]),
    ("legal", "pgn-reader+shakmaty (file)",     [pr_bin, corpus, "legal", "file"]),
    ("legal", "pgn-reader+shakmaty (resident)", [pr_bin, corpus, "legal", "resident"]),
    ("legal", "disservin (C++20)",              [ds_bin, corpus, "legal"]),
    ("legal", "pgnvault-core (P4 file 1w)",     [pv_bin, corpus, "legal", "file"]),
    ("legal", "pgnvault-core (P4 res 1w)",      [pv_bin, corpus, "legal", "resident"]),
    ("legal", "pgnvault-core (P8 stream par)",  [pv_bin, corpus, "legal-par"]),
    ("legal", "pgnvault-core (compact B96 1w)", [pv_bin, corpus, "replay-compact"]),
    ("legal", "pgnvault-core (compact B96 par)",[pv_bin, corpus, "replay-compact-par"]),
]

records = { (grp, name): [] for grp, name, _ in cases }

with tempfile.TemporaryDirectory() as tmp:
    mf = os.path.join(tmp, "metrics.txt")
    for r in range(rounds):
        order = cases[r % len(cases):] + cases[:r % len(cases)]
        if (r // len(cases)) % 2:
            order = list(reversed(order))
        for grp, name, argv in order:
            if os.path.exists(mf):
                os.remove(mf)
            t0 = time.perf_counter_ns()
            proc = subprocess.run(
                ["/usr/bin/time", "-f", "%U %S %M", "-o", mf, *argv],
                stdout=subprocess.PIPE,
                stderr=subprocess.PIPE,
                text=True,
                check=True,
            )
            wall_ns = time.perf_counter_ns() - t0
            u_s, s_s, rss_kib = open(mf).read().split()
            if name.startswith("winapi/"):
                combined = proc.stdout + "\n" + proc.stderr
                m = re.search(
                    r"Stats: \{ games: (\d+), tags: (\d+), sans: (\d+), nags: (\d+), comments: (\d+), variations: (\d+), outcomes: (\d+)\}",
                    combined,
                )
                assert m, f"winapi output unparseable: {combined!r}"
                g, tg, sn, ng, cm, vr, oc = map(int, m.groups())
                tm = re.search(r"Time = ([0-9.]+)", combined)
                int_ns = round(float(tm.group(1)) * 1e9) if tm else wall_ns
                payload = {
                    "mode": "stats", "games": g, "tags": tg, "san": sn,
                    "nags": ng, "comments": cm, "variations": vr,
                    "results": oc, "errors": 0, "ns": int_ns,
                }
            else:
                payload = json.loads(proc.stdout.strip().splitlines()[-1])

            assert payload["games"] == expected_games, f"{name}: games={payload['games']}"
            assert payload.get("errors", 0) == 0, f"{name}: errors={payload.get('errors')}"
            if grp == "stats":
                assert payload["san"] == expected_plies
            if grp in ("lexical", "legal"):
                assert payload["plies"] == expected_plies
                assert payload["fingerprint"] == expected_fp

            records[(grp, name)].append({
                "round": r,
                "wall_ns": wall_ns,
                "internal_ns": int(payload["ns"]),
                "cpu_s": round(float(u_s) + float(s_s), 4),
                "rss_kib": int(rss_kib),
            })

    budget_cases = [
        ("passthrough-100k", [pv_bin, corpus, "passthrough"]),
        ("canonical-10k",    [pv_bin, corpus10k, "canonical"]),
        ("gzip-10k",         [pv_bin, corpus10k, "gzip"]),
        ("zstd-10k",         [pv_bin, corpus10k, "zstd"]),
        ("durable-10k",      [pv_bin, corpus10k, "durable-commit"]),
    ]
    budget_results = []
    for bname, argv in budget_cases:
        brows = []
        for _ in range(3):
            t0 = time.perf_counter_ns()
            proc = subprocess.run(
                ["/usr/bin/time", "-f", "%U %S %M", "-o", mf, *argv],
                stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True, check=True,
            )
            w_ns = time.perf_counter_ns() - t0
            u_s, s_s, rss_kib = open(mf).read().split()
            p = json.loads(proc.stdout.strip().splitlines()[-1])
            brows.append((w_ns / 1e6, p["ns"] / 1e6, float(u_s) + float(s_s), int(rss_kib) / 1024.0, p))
        budget_results.append({
            "name": bname,
            "median_wall_ms": round(statistics.median(x[0] for x in brows), 2),
            "median_internal_ms": round(statistics.median(x[1] for x in brows), 2),
            "median_cpu_s": round(statistics.median(x[2] for x in brows), 3),
            "peak_rss_mib": round(statistics.median(x[3] for x in brows), 1),
            "sample_payload": brows[0][4],
        })

def paired_speedup(pv_key, cmp_key, metric="internal_ns"):
    pv_vals = [x[metric] for x in records[pv_key]]
    cmp_vals = [x[metric] for x in records[cmp_key]]
    logs = [math.log(c / p) for p, c in zip(pv_vals, cmp_vals)]
    mean_l = statistics.mean(logs)
    sd_l = statistics.stdev(logs) if len(logs) > 1 else 0.0
    half = T_CRIT_DF5 * (sd_l / math.sqrt(len(logs)))
    pt = math.exp(mean_l)
    lo = math.exp(mean_l - half)
    hi = math.exp(mean_l + half)
    passed_5pct = (lo > 1.0) and (pt >= 1.05)
    return {
        "pgnvault": pv_key[1],
        "comparator": cmp_key[1],
        "group": pv_key[0],
        "metric": metric,
        "ratio_point": round(pt, 4),
        "ci95_low": round(lo, 4),
        "ci95_high": round(hi, 4),
        "passes_5pct_gate": passed_5pct,
    }

comparisons = [
    paired_speedup(("skip", "pgnvault-core (P0 file)"), ("skip", "pgn-reader (file)"), "wall_ns"),
    paired_speedup(("skip", "pgnvault-core (P0 resident)"), ("skip", "pgn-reader (resident)"), "internal_ns"),
    paired_speedup(("stats", "pgnvault-core (P2 file)"), ("stats", "pgn-reader (file)"), "wall_ns"),
    paired_speedup(("stats", "pgnvault-core (P2 resident)"), ("stats", "pgn-reader (resident)"), "internal_ns"),
    paired_speedup(("stats", "pgnvault-core (P2 resident)"), ("stats", "winapi/pgnparser (C++ mmap)"), "internal_ns"),
    paired_speedup(("stats", "pgnvault-core (P8 par)"), ("stats", "winapi/pgnparser (C++ mmap)"), "wall_ns"),
    paired_speedup(("lexical", "pgnvault-core (P3 res)"), ("lexical", "pgn-reader (resident)"), "internal_ns"),
    paired_speedup(("lexical", "pgnvault-core (P3 res)"), ("lexical", "disservin (C++20)"), "internal_ns"),
    paired_speedup(("legal", "pgnvault-core (P4 file 1w)"), ("legal", "pgn-reader+shakmaty (file)"), "wall_ns"),
    paired_speedup(("legal", "pgnvault-core (P4 res 1w)"), ("legal", "pgn-reader+shakmaty (resident)"), "internal_ns"),
    paired_speedup(("legal", "pgnvault-core (P4 res 1w)"), ("legal", "disservin (C++20)"), "internal_ns"),
    paired_speedup(("legal", "pgnvault-core (P8 stream par)"), ("legal", "pgn-reader+shakmaty (resident)"), "wall_ns"),
]

summary = {
    "sha": sha,
    "runner": runner,
    "arch": platform.machine(),
    "cpus": os.cpu_count(),
    "corpus": "lichess-100k",
    "corpus_sha256": "ff6a03c8e83a3727babc5064979edbee395502b14347f37922e97dbf62f42e3a",
    "games": expected_games,
    "plies": expected_plies,
    "bytes": corpus_bytes,
    "rounds": rounds,
    "results": [],
    "paired_comparisons": comparisons,
    "budget_cells": budget_results,
}

print(f"\nPAIRED QUALIFICATION MATRIX: {runner} ({platform.machine()}, {os.cpu_count()} CPUs) | sha={sha[:12]}")
print(f"{'Group':<8} | {'Candidate':<32} | {'Wall ms':>8} | {'Int ms':>8} | {'CPU s':>6} | {'Wall MB/s':>9} | {'Int Mp/s':>8} | {'RSS MiB':>7}")
print("-" * 105)
for grp, name, _ in cases:
    rows = records[(grp, name)]
    w_s = statistics.median(x["wall_ns"] for x in rows) / 1e9
    i_s = statistics.median(x["internal_ns"] for x in rows) / 1e9
    c_s = statistics.median(x["cpu_s"] for x in rows)
    rss = statistics.median(x["rss_kib"] for x in rows) / 1024.0
    w_mbs = (corpus_bytes / 1e6) / w_s
    i_mps = (expected_plies / 1e6) / i_s
    print(f"{grp:<8} | {name:<32} | {w_s*1000:8.1f} | {i_s*1000:8.1f} | {c_s:6.3f} | {w_mbs:9.2f} | {i_mps:8.2f} | {rss:7.1f}")
    summary["results"].append({
        "group": grp,
        "candidate": name,
        "median_wall_ms": round(w_s * 1000, 3),
        "median_internal_ms": round(i_s * 1000, 3),
        "median_cpu_s": round(c_s, 4),
        "wall_mb_s": round(w_mbs, 2),
        "internal_m_plies_s": round(i_mps, 2),
        "peak_rss_mib": round(rss, 1),
        "raw": rows,
    })

print("\nPAIRED 95% CI COMPARISONS (ratio > 1.0 = PgnVault faster; gate requires ratio >= 1.05 and CI95_lo > 1.00):")
for c in comparisons:
    status = "PASS" if c["passes_5pct_gate"] else "FAIL/TIE"
    print(f"  [{status:<8}] {c['group']:<7} {c['pgnvault']:<30} vs {c['comparator']:<30} ({c['metric']:<11}): {c['ratio_point']:.3f}x [95% CI {c['ci95_low']:.3f}x .. {c['ci95_high']:.3f}x]")

print("\nEXPORT / CODEC / DURABILITY BUDGET CELLS:")
for b in budget_results:
    print(f"  {b['name']:<18} | wall={b['median_wall_ms']:7.2f}ms | int={b['median_internal_ms']:7.2f}ms | cpu={b['median_cpu_s']:.3f}s | rss={b['peak_rss_mib']:5.1f}MiB")

with open(out_json, "w") as f:
    json.dump(summary, f, indent=2)
PY
