#!/usr/bin/env bash
set -euo pipefail

EPHEMERAL="$(mktemp -d "${RUNNER_TEMP:-/tmp}/ephemeral.XXXXXX")"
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

use pgn_reader::shakmaty::fen::Fen;
use pgn_reader::shakmaty::{CastlingMode, Chess, Move, Position, Role};
use pgn_reader::{Nag, Outcome, RawComment, RawTag, Reader, SanPlus, Skip, Visitor};

const FNV_OFFSET: u64 = 14_695_981_039_346_656_037;
const FNV_PRIME: u64 = 1_099_511_628_211;

#[inline(always)]
fn fnv_mix(acc: u64, v: u64) -> u64 {
    (acc ^ v).wrapping_mul(FNV_PRIME)
}

#[inline(always)]
fn move_to_moves2_word(mv: &Move) -> u16 {
    match *mv {
        Move::Normal { from, to, promotion, .. } => {
            let p: u16 = match promotion {
                None => 0,
                Some(Role::Knight) => 1,
                Some(Role::Bishop) => 2,
                Some(Role::Rook) => 3,
                Some(Role::Queen) => 4,
                Some(_) => 0,
            };
            (from as u16) | ((to as u16) << 6) | (p << 12)
        }
        Move::EnPassant { from, to } => (from as u16) | ((to as u16) << 6),
        Move::Castle { king, rook } => (king as u16) | ((rook as u16) << 6),
        Move::Put { .. } => 0,
    }
}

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
    fn partial_comment(&mut self, _m: &mut Self::Movetext, _c: RawComment<'_>) -> ControlFlow<Self::Output> {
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
    fn begin_variation(&mut self, _: &mut Self::Movetext) -> ControlFlow<Self::Output, Skip> {
        ControlFlow::Continue(Skip(true))
    }
    fn end_game(&mut self, m: Self::Movetext) -> Self::Output {
        m
    }
}

struct LegalVisitor {
    errors: u64,
}
impl Visitor for LegalVisitor {
    type Tags = Option<Vec<u8>>;
    type Movetext = (Chess, u64, u64);
    type Output = (u64, u64);
    fn begin_tags(&mut self) -> ControlFlow<Self::Output, Self::Tags> {
        ControlFlow::Continue(None)
    }
    fn tag(&mut self, fen: &mut Self::Tags, name: &[u8], value: RawTag<'_>) -> ControlFlow<Self::Output> {
        if name == b"FEN" {
            *fen = Some(value.decode().into_owned());
        }
        ControlFlow::Continue(())
    }
    fn begin_movetext(&mut self, fen: Self::Tags) -> ControlFlow<Self::Output, Self::Movetext> {
        let board = if let Some(raw) = fen {
            match std::str::from_utf8(&raw)
                .ok()
                .and_then(|s| s.parse::<Fen>().ok())
                .and_then(|f| f.into_position(CastlingMode::Standard).ok())
            {
                Some(b) => b,
                None => {
                    self.errors += 1;
                    return ControlFlow::Break((0, FNV_OFFSET));
                }
            }
        } else {
            Chess::default()
        };
        ControlFlow::Continue((board, 0, FNV_OFFSET))
    }
    fn san(&mut self, m: &mut Self::Movetext, san_plus: SanPlus) -> ControlFlow<Self::Output> {
        match san_plus.san.to_move(&m.0) {
            Ok(mv) => {
                let word = move_to_moves2_word(&mv);
                m.0.play_unchecked(mv);
                m.1 += 1;
                m.2 = fnv_mix(m.2, u64::from(word));
                ControlFlow::Continue(())
            }
            Err(_) => {
                self.errors += 1;
                ControlFlow::Break((m.1, m.2))
            }
        }
    }
    fn begin_variation(&mut self, _: &mut Self::Movetext) -> ControlFlow<Self::Output, Skip> {
        ControlFlow::Continue(Skip(true))
    }
    fn end_game(&mut self, m: Self::Movetext) -> Self::Output {
        (m.1, m.2)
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
                fp = fnv_mix(fp, gp);
            }
            let ns = t0.elapsed().as_nanos();
            println!("{{\"mode\":\"lexical\",\"games\":{games},\"plies\":{plies},\"errors\":0,\"fingerprint\":{fp},\"ns\":{ns}}}");
        }
        "legal" => {
            let mut v = LegalVisitor { errors: 0 };
            let mut games = 0u64;
            let mut plies = 0u64;
            let mut fp = FNV_OFFSET;
            let mut sem = FNV_OFFSET;
            while let Some((gp, ghash)) = reader.read_game(&mut v).unwrap() {
                games += 1;
                plies += gp;
                fp = fnv_mix(fp, gp);
                sem = fnv_mix(sem, ghash ^ gp.wrapping_shl(1));
            }
            let ns = t0.elapsed().as_nanos();
            println!(
                "{{\"mode\":\"legal\",\"games\":{games},\"plies\":{plies},\"errors\":{},\"fingerprint\":{fp},\"semantic_digest\":{sem},\"ns\":{ns}}}",
                v.errors
            );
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

static inline uint64_t fnv_mix(uint64_t acc, uint64_t v) {
    return (acc ^ v) * 1099511628211ull;
}

static inline uint16_t to_moves2_word(chess::Move m) {
    uint16_t from = static_cast<uint16_t>(m.from().index());
    uint16_t to = static_cast<uint16_t>(m.to().index());
    uint16_t promo = 0;
    if (m.typeOf() == chess::Move::PROMOTION) {
        auto pt = m.promotionType();
        if (pt == chess::PieceType::KNIGHT) promo = 1;
        else if (pt == chess::PieceType::BISHOP) promo = 2;
        else if (pt == chess::PieceType::ROOK) promo = 3;
        else if (pt == chess::PieceType::QUEEN) promo = 4;
    }
    return static_cast<uint16_t>(from | (to << 6) | (promo << 12));
}

class Counter : public chess::pgn::Visitor {
public:
    uint64_t games = 0, plies = 0, n = 0, errors = 0;
    uint64_t digest = 14695981039346656037ull;
    uint64_t sem = 14695981039346656037ull;
    uint64_t ghash = 14695981039346656037ull;
    bool legal;
    chess::Board board;
    std::string fen;
    explicit Counter(bool l) : legal(l) {}
    void startPgn() override {
        n = 0;
        ghash = 14695981039346656037ull;
        fen.clear();
        if (legal) board = chess::Board();
    }
    void header(std::string_view key, std::string_view val) override {
        if (legal && key == "FEN") {
            fen.assign(val);
        }
    }
    void startMoves() override {
        if (legal && !fen.empty()) {
            board.setFen(fen);
        }
    }
    void move(std::string_view san, std::string_view) override {
        if (san.empty()) return;
        ++n;
        if (legal) {
            auto m = chess::uci::parseSan(board, san);
            if (m == chess::Move::NO_MOVE) {
                ++errors;
                return;
            }
            ghash = fnv_mix(ghash, static_cast<uint64_t>(to_moves2_word(m)));
            board.makeMove(m);
        }
    }
    void endPgn() override {
        ++games;
        plies += n;
        digest = fnv_mix(digest, n);
        if (legal) {
            sem = fnv_mix(sem, ghash ^ (n << 1));
        }
    }
};

int main(int argc, char** argv) {
    if (argc < 3) return 1;
    std::ifstream f(argv[1], std::ios::binary);
    if (!f) return 1;
    std::string data((std::istreambuf_iterator<char>(f)), {});
    std::istringstream input(std::move(data));
    bool legal = (std::string_view(argv[2]) == "legal");
    Counter v(legal);
    auto t = std::chrono::steady_clock::now();
    chess::pgn::StreamParser parser(input);
    if (parser.readGames(v)) return 2;
    auto ns = std::chrono::duration_cast<std::chrono::nanoseconds>(
        std::chrono::steady_clock::now() - t
    ).count();
    std::cout << "{\"mode\":\"" << argv[2] << "\",\"games\":" << v.games
              << ",\"plies\":" << v.plies << ",\"errors\":" << v.errors
              << ",\"fingerprint\":" << v.digest;
    if (legal) {
        std::cout << ",\"semantic_digest\":" << v.sem;
    }
    std::cout << ",\"ns\":" << ns << "}\n";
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

TIER="${BENCH_TIER:-100k}"
CORPUS="${BENCH_CORPUS:-$RUNNER_TEMP/corpus/lichess-100k.pgn}"
CORPUS10K="${BENCH_CORPUS_10K:-$RUNNER_TEMP/corpus/lichess-10k.pgn}"
CORPUS_GZ="${BENCH_CORPUS_GZ:-}"
CORPUS_ZST="${BENCH_CORPUS_ZST:-}"
CORPUS_SHA="${BENCH_CORPUS_SHA256:-ff6a03c8e83a3727babc5064979edbee395502b14347f37922e97dbf62f42e3a}"
OUT_JSON="${BENCH_OUT_JSON:-bench-out/results-${TIER}.json}"
ROUNDS="${BENCH_ROUNDS:-6}"
PV_BIN="$PWD/target/release/pgnvault_bench_cli"
PR_BIN="$BIN_DIR/cmp-pgn-reader"
DS_BIN="$BIN_DIR/cmp-disservin"
WA_BIN="$BIN_DIR/cmp-winapi"

BASE_PV_BIN="${BASE_PV_BIN:-}"
python3 - "$TIER" "$CORPUS" "$CORPUS10K" "$CORPUS_GZ" "$CORPUS_ZST" "$CORPUS_SHA" "$PV_BIN" "$PR_BIN" "$DS_BIN" "$WA_BIN" "${RUNNER_NAME:-local}" "${GIT_SHA:-unknown}" "$OUT_JSON" "$ROUNDS" "$BASE_PV_BIN" << 'PY'
import json, math, os, platform, re, statistics, subprocess, sys, tempfile, time

(
    tier, corpus, corpus10k, corpus_gz, corpus_zst, corpus_sha,
    pv_bin, pr_bin, ds_bin, wa_bin, runner, sha, out_json, rounds_str, base_pv_bin
) = sys.argv[1:16]
rounds = int(rounds_str)
corpus_bytes = os.path.getsize(corpus)

# T-distribution 97.5th percentile for df = rounds - 1
T_CRIT_TABLE = {1: 12.7062, 2: 4.3027, 3: 3.1824, 4: 2.7764, 5: 2.5705818366147395, 7: 2.3646, 9: 2.2622, 11: 2.2010}
T_CRIT = T_CRIT_TABLE.get(rounds - 1, 2.5705818366147395)

def p95(vals):
    s = sorted(vals)
    idx = min(len(s) - 1, max(0, math.ceil(0.95 * len(s)) - 1))
    return s[idx]

# Pre-registered absolute reference budgets (frozen prior to run)
budgets = {
    "tier": tier,
    "min_interleaved_rounds": 6,
    "primary_speedup_gate": "ratio_point >= 1.05 and ci95_low > 1.00",
    "baseline_guardrails": "p95 <= +5%, RSS <= +10% at equivalent work",
    "streaming_file_max_rss_mib": 16.0,
    "comparators": {
        "pgn-reader": "0.29.2 + shakmaty 0.30.3 (GPL-3.0 ephemeral CLI)",
        "disservin": "e6ef6b7a54a38534864f4cdafe8354162cd3e23e (MIT C++20 -O3)",
        "winapi/pgnparser": "75edbbe048bd99c2fc2609dc4a7e60a0a3985779 (AGPL-3.0 ephemeral CLI)",
    },
    "build_flags": {
        "pgnvault": "cargo +1.97.1 build --locked --release -p pgnvault-testkit --bin pgnvault_bench_cli",
        "pgn-reader": "cargo +1.97.1 build --release",
        "disservin": "g++ -std=c++20 -O3 -DNDEBUG",
        "winapi/pgnparser": "cmake -DCMAKE_BUILD_TYPE=Release",
    },
}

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
]
if tier == "100k":
    cases.extend([
        ("legal", "pgnvault-core (compact B96 1w)", [pv_bin, corpus, "replay-compact"]),
        ("legal", "pgnvault-core (compact B96 par)",[pv_bin, corpus, "replay-compact-par"]),
    ])

# Establish authoritative ground truth from independent pgn-reader+shakmaty reference
oracle_stats = json.loads(subprocess.check_output([pr_bin, corpus, "stats", "file"], text=True).strip().splitlines()[-1])
oracle_legal = json.loads(subprocess.check_output([pr_bin, corpus, "legal", "file"], text=True).strip().splitlines()[-1])
expected_games = oracle_legal["games"]
expected_plies = oracle_legal["plies"]
expected_fp = oracle_legal["fingerprint"]
expected_sem = oracle_legal["semantic_digest"]
assert oracle_legal["errors"] == 0, f"oracle legal errors: {oracle_legal}"
assert oracle_stats["games"] == expected_games

records = { (grp, name): [] for grp, name, _ in cases }

with tempfile.TemporaryDirectory() as tmp:
    mf = os.path.join(tmp, "metrics.txt")
    for r in range(rounds):
        print(f"[{tier}] starting interleaved round {r + 1}/{rounds}...", flush=True)
        order = cases[r % len(cases):] + cases[:r % len(cases)]
        if r % 2 == 1:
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

            assert payload["games"] == expected_games, f"{name}: games={payload['games']} != {expected_games}"
            assert payload.get("errors", 0) == 0, f"{name}: errors={payload.get('errors')}"
            if "diag_count" in payload:
                assert payload["diag_count"] == 0, f"{name}: diag_count={payload['diag_count']}"
            if grp == "stats":
                assert payload["san"] == oracle_stats["san"], f"{name}: san={payload['san']} != {oracle_stats['san']}"
                assert payload["tags"] == oracle_stats["tags"], f"{name}: tags={payload['tags']} != {oracle_stats['tags']}"
                assert payload["nags"] == oracle_stats["nags"]
                assert payload["comments"] == oracle_stats["comments"]
                assert payload["variations"] == oracle_stats["variations"]
                assert payload["results"] == oracle_stats["results"]
            if grp == "lexical":
                assert payload["plies"] == expected_plies, f"{name}: plies mismatch"
                assert payload["fingerprint"] == expected_fp, f"{name}: fp mismatch"
            if grp == "legal":
                assert payload["plies"] == expected_plies, f"{name}: legal plies mismatch"
                assert payload["fingerprint"] == expected_fp, f"{name}: legal fp mismatch"
                assert "semantic_digest" in payload, f"{name}: missing mandatory semantic_digest"
                assert payload["semantic_digest"] == expected_sem, (
                    f"{name}: semantic_digest mismatch {payload['semantic_digest']} != oracle {expected_sem}"
                )

            records[(grp, name)].append({
                "round": r,
                "wall_ns": wall_ns,
                "internal_ns": int(payload["ns"]),
                "cpu_s": round(float(u_s) + float(s_s), 4),
                "rss_kib": int(rss_kib),
            })

    # Budget, streaming, export, driver-scale, and dense/messy/nonstandard fixture cells
    canon_1m_out = os.path.join(tmp, "canonical-1m.pgn")
    driver_pass_1m_out = os.path.join(tmp, "driver-pass-1m.pgn")
    budget_cases = []
    if tier == "1m":
        budget_cases.extend([
            ("scan-reader-1m",       [pv_bin, corpus, "scan-reader", "file"], 1),
            ("passthrough-1m",       [pv_bin, corpus, "passthrough"], 1),
            ("canonical-1m",         [pv_bin, corpus, "canonical-stream", "out", canon_1m_out], 1),
        ])
        if corpus_gz and os.path.isfile(corpus_gz):
            budget_cases.append(("stream-gzip-1m",       [pv_bin, corpus_gz, "stream-gzip"], 1))
            budget_cases.append(("stream-gzip-legal-1m", [pv_bin, corpus_gz, "stream-gzip-legal"], 1))
        if corpus_zst and os.path.isfile(corpus_zst):
            budget_cases.append(("stream-zstd-1m",       [pv_bin, corpus_zst, "stream-zstd"], 1))
            budget_cases.append(("stream-zstd-legal-1m", [pv_bin, corpus_zst, "stream-zstd-legal"], 1))
        budget_cases.extend([
            ("driver-scale-1m",      [pv_bin, corpus, "driver-scale", "export-out", driver_pass_1m_out], 1),
            ("fixture-suite",        [pv_bin, corpus, "fixture-suite"], 1),
        ])
    else:
        budget_cases.extend([
            ("passthrough-100k", [pv_bin, corpus, "passthrough"], 3),
            ("canonical-10k",    [pv_bin, corpus10k, "canonical"], 3),
            ("gzip-10k",         [pv_bin, corpus10k, "gzip"], 3),
            ("zstd-10k",         [pv_bin, corpus10k, "zstd"], 3),
            ("durable-10k",      [pv_bin, corpus10k, "durable-commit"], 3),
            ("fixture-suite",    [pv_bin, corpus, "fixture-suite"], 1),
        ])

    independent_verifications = {}
    budget_results = []
    for bname, argv, reps in budget_cases:
        print(f"[{tier}] running budget cell {bname} (reps={reps})...", flush=True)
        brows = []
        for _ in range(reps):
            t0 = time.perf_counter_ns()
            proc = subprocess.run(
                ["/usr/bin/time", "-f", "%U %S %M", "-o", mf, *argv],
                stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True, check=True,
            )
            w_ns = time.perf_counter_ns() - t0
            u_s, s_s, rss_kib = open(mf).read().split()
            p = json.loads(proc.stdout.strip().splitlines()[-1])
            assert p.get("errors", 0) == 0, f"{bname} errors: {p}"
            if bname in (
                "scan-reader-1m", "passthrough-1m", "canonical-1m",
                "stream-gzip-1m", "stream-gzip-legal-1m",
                "stream-zstd-1m", "stream-zstd-legal-1m",
                "driver-scale-1m",
            ):
                assert p["games"] == expected_games, f"{bname} games mismatch: {p}"
            if bname in ("stream-gzip-legal-1m", "stream-zstd-legal-1m"):
                assert p["plies"] == expected_plies, f"{bname} plies mismatch: {p}"
                assert p["fingerprint"] == expected_fp, f"{bname} fp mismatch: {p}"
                assert p["semantic_digest"] == expected_sem, f"{bname} semantic_digest mismatch: {p}"
                assert p.get("decoder_verified") is True
            if bname == "canonical-1m":
                print("[1m] independently reparsing canonical-1m.pgn with pgn-reader+shakmaty...", flush=True)
                oracle_can = json.loads(
                    subprocess.check_output([pr_bin, canon_1m_out, "legal", "file"], text=True).strip().splitlines()[-1]
                )
                assert oracle_can["errors"] == 0, f"canonical-1m oracle errors: {oracle_can}"
                assert oracle_can["games"] == expected_games, f"canonical-1m games mismatch: {oracle_can}"
                assert oracle_can["plies"] == expected_plies, f"canonical-1m plies mismatch: {oracle_can}"
                assert oracle_can["fingerprint"] == expected_fp, f"canonical-1m fp mismatch: {oracle_can}"
                assert oracle_can["semantic_digest"] == expected_sem, f"canonical-1m sem mismatch: {oracle_can}"
                independent_verifications["canonical_1m_oracle_reparse"] = oracle_can
                os.remove(canon_1m_out)
            if bname == "driver-scale-1m":
                assert p["from_reader_64m_cap_rejected"] is True, "1M must exercise 64 MiB from_reader cap"
                assert p["after_edit_games"] == expected_games + 1
                assert p["pre_plies"] == expected_plies, f"driver pre_plies mismatch: {p}"
                assert p["post_plies"] == expected_plies + 1, f"driver post_plies mismatch: {p}"
                assert p["pre_semantic_digest"] == expected_sem, f"driver pre_sem mismatch: {p}"
                print("[1m] independently reparsing driver-scale-1m exported passthrough PGN with pgn-reader+shakmaty...", flush=True)
                oracle_drv = json.loads(
                    subprocess.check_output([pr_bin, driver_pass_1m_out, "legal", "file"], text=True).strip().splitlines()[-1]
                )
                assert oracle_drv["errors"] == 0, f"driver-scale-1m oracle errors: {oracle_drv}"
                assert oracle_drv["games"] == expected_games + 1, f"driver-scale-1m games mismatch: {oracle_drv}"
                assert oracle_drv["plies"] == expected_plies + 1, f"driver-scale-1m plies mismatch: {oracle_drv}"
                assert oracle_drv["semantic_digest"] == p["post_semantic_digest"], (
                    f"driver-scale-1m oracle sem {oracle_drv['semantic_digest']} != reopened logical sem {p['post_semantic_digest']}"
                )
                independent_verifications["driver_scale_1m_oracle_export_reparse"] = oracle_drv
                os.remove(driver_pass_1m_out)
            brows.append((w_ns / 1e6, p["ns"] / 1e6, float(u_s) + float(s_s), int(rss_kib) / 1024.0, p))
        budget_results.append({
            "name": bname,
            "reps": reps,
            "median_wall_ms": round(statistics.median(x[0] for x in brows), 2),
            "p95_wall_ms": round(p95([x[0] for x in brows]), 2),
            "median_internal_ms": round(statistics.median(x[1] for x in brows), 2),
            "median_cpu_s": round(statistics.median(x[2] for x in brows), 3),
            "peak_rss_mib": round(max(x[3] for x in brows), 1),
            "sample_payload": brows[0][4],
        })

    # Optional same-host, same-toolchain paired interleaved baseline guardrail vs 3fe5b85d
    baseline_guardrail = []
    if base_pv_bin and os.path.isfile(base_pv_bin):
        print(f"[{tier}] running 6-round paired interleaved guardrail: current vs 3fe5b85d...", flush=True)
        g_cases = [
            ("skip",    "pgnvault-core (P0 file)",         ["skip", "file"]),
            ("skip",    "pgnvault-core (P0 resident)",     ["skip", "resident"]),
            ("stats",   "pgnvault-core (P2 file)",         ["stats", "file"]),
            ("stats",   "pgnvault-core (P2 resident)",     ["stats", "resident"]),
            ("stats",   "pgnvault-core (P8 par)",          ["stats-par"]),
            ("lexical", "pgnvault-core (P3 file)",         ["lexical", "file"]),
            ("lexical", "pgnvault-core (P3 res)",          ["lexical", "resident"]),
            ("legal",   "pgnvault-core (P4 file 1w)",      ["legal", "file"]),
            ("legal",   "pgnvault-core (P4 res 1w)",       ["legal", "resident"]),
            ("legal",   "pgnvault-core (P8 stream par)",   ["legal-par"]),
            ("legal",   "pgnvault-core (compact B96 1w)",  ["replay-compact"]),
            ("legal",   "pgnvault-core (compact B96 par)", ["replay-compact-par"]),
        ]
        g_base = {name: [] for _, name, _ in g_cases}
        g_cand = {name: [] for _, name, _ in g_cases}
        for r in range(rounds):
            for grp, name, args_tail in g_cases:
                pair = [("base", base_pv_bin), ("cand", pv_bin)] if (r % 2 == 0) else [("cand", pv_bin), ("base", base_pv_bin)]
                for tag, bin_p in pair:
                    if os.path.exists(mf):
                        os.remove(mf)
                    t0 = time.perf_counter_ns()
                    proc = subprocess.run(
                        ["/usr/bin/time", "-f", "%U %S %M", "-o", mf, bin_p, corpus, *args_tail],
                        stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True, check=True,
                    )
                    w_ns = time.perf_counter_ns() - t0
                    u_s, s_s, rss_kib = open(mf).read().split()
                    pl = json.loads(proc.stdout.strip().splitlines()[-1])
                    assert pl["games"] == expected_games, f"guardrail {tag} {name}: games mismatch"
                    assert pl.get("errors", 0) == 0, f"guardrail {tag} {name}: errors={pl.get('errors')}"
                    if grp == "stats":
                        for k in ("tags", "san", "nags", "comments", "variations", "results"):
                            assert pl[k] == oracle_stats[k], f"guardrail {tag} {name}: {k} mismatch {pl[k]} != {oracle_stats[k]}"
                    elif grp == "lexical":
                        assert pl["plies"] == expected_plies, f"guardrail {tag} {name}: plies mismatch"
                        assert pl["fingerprint"] == expected_fp, f"guardrail {tag} {name}: fp mismatch"
                    elif grp == "legal":
                        assert pl["plies"] == expected_plies, f"guardrail {tag} {name}: legal plies mismatch"
                        assert pl["fingerprint"] == expected_fp, f"guardrail {tag} {name}: legal fp mismatch"
                        if tag == "cand" or "semantic_digest" in pl:
                            assert pl["semantic_digest"] == expected_sem, f"guardrail {tag} {name}: semantic_digest mismatch"
                    row = {
                        "round": r,
                        "wall_ns": w_ns,
                        "internal_ns": int(pl["ns"]),
                        "cpu_s": round(float(u_s) + float(s_s), 4),
                        "rss_kib": int(rss_kib),
                    }
                    (g_base if tag == "base" else g_cand)[name].append(row)
        for grp, name, _ in g_cases:
            b_w_p95 = p95([x["wall_ns"] / 1e6 for x in g_base[name]])
            c_w_p95 = p95([x["wall_ns"] / 1e6 for x in g_cand[name]])
            b_i_p95 = p95([x["internal_ns"] / 1e6 for x in g_base[name]])
            c_i_p95 = p95([x["internal_ns"] / 1e6 for x in g_cand[name]])
            b_rss = max(x["rss_kib"] for x in g_base[name]) / 1024.0
            c_rss = max(x["rss_kib"] for x in g_cand[name]) / 1024.0
            w_ratio = c_w_p95 / b_w_p95
            i_ratio = c_i_p95 / b_i_p95
            r_ratio = c_rss / b_rss
            # Primary metric matches the paired comparison table: wall_ns for file/par, internal_ns for single-worker resident
            primary_metric = "wall_ns" if ("file" in name or "par" in name) else "internal_ns"
            primary_p95_ratio = w_ratio if primary_metric == "wall_ns" else i_ratio
            baseline_guardrail.append({
                "group": grp,
                "candidate": name,
                "primary_metric": primary_metric,
                "base_3fe5b85_p95_wall_ms": round(b_w_p95, 3),
                "cand_p95_wall_ms": round(c_w_p95, 3),
                "p95_wall_ratio": round(w_ratio, 4),
                "base_3fe5b85_p95_internal_ms": round(b_i_p95, 3),
                "cand_p95_internal_ms": round(c_i_p95, 3),
                "p95_internal_ratio": round(i_ratio, 4),
                "base_3fe5b85_peak_rss_mib": round(b_rss, 1),
                "cand_peak_rss_mib": round(c_rss, 1),
                "rss_ratio": round(r_ratio, 4),
                "passes_p95_5pct_guardrail": primary_p95_ratio <= 1.05,
                "passes_rss_10pct_guardrail": r_ratio <= 1.10,
                "base_rounds": g_base[name],
                "cand_rounds": g_cand[name],
            })

def paired_speedup(pv_key, cmp_key, metric="internal_ns"):
    pv_vals = [x[metric] for x in records[pv_key]]
    cmp_vals = [x[metric] for x in records[cmp_key]]
    logs = [math.log(c / p) for p, c in zip(pv_vals, cmp_vals)]
    mean_l = statistics.mean(logs)
    sd_l = statistics.stdev(logs) if len(logs) > 1 else 0.0
    half = T_CRIT * (sd_l / math.sqrt(len(logs)))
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
    "tier": tier,
    "corpus": f"lichess-{tier}",
    "corpus_sha256": corpus_sha,
    "games": expected_games,
    "plies": expected_plies,
    "bytes": corpus_bytes,
    "ply_fingerprint": expected_fp,
    "semantic_digest_moves2": expected_sem,
    "oracle_stats": oracle_stats,
    "rounds": rounds,
    "budgets": budgets,
    "results": [],
    "paired_comparisons": comparisons,
    "budget_cells": budget_results,
    "independent_verifications": independent_verifications,
    "baseline_guardrail_vs_3fe5b85": baseline_guardrail,
}

print(f"\nPAIRED QUALIFICATION MATRIX ({tier}): {runner} ({platform.machine()}, {os.cpu_count()} CPUs) | sha={sha[:12]} | sem_digest={expected_sem}")
print(f"{'Group':<8} | {'Candidate':<32} | {'Wall ms':>8} | {'p95 ms':>8} | {'Int ms':>8} | {'CPU s':>6} | {'Wall MB/s':>9} | {'RSS MiB':>7}")
print("-" * 108)
for grp, name, _ in cases:
    rows = records[(grp, name)]
    w_ms_list = [x["wall_ns"] / 1e6 for x in rows]
    w_s = statistics.median(w_ms_list) / 1e3
    w_p95_ms = p95(w_ms_list)
    i_s = statistics.median(x["internal_ns"] for x in rows) / 1e9
    i_p95_ms = p95([x["internal_ns"] / 1e6 for x in rows])
    c_s = statistics.median(x["cpu_s"] for x in rows)
    rss = max(x["rss_kib"] for x in rows) / 1024.0
    w_mbs = (corpus_bytes / 1e6) / w_s
    i_mps = (expected_plies / 1e6) / i_s
    print(f"{grp:<8} | {name:<32} | {w_s*1000:8.1f} | {w_p95_ms:8.1f} | {i_s*1000:8.1f} | {c_s:6.3f} | {w_mbs:9.2f} | {rss:7.1f}")
    summary["results"].append({
        "group": grp,
        "candidate": name,
        "median_wall_ms": round(w_s * 1000, 3),
        "p95_wall_ms": round(w_p95_ms, 3),
        "median_internal_ms": round(i_s * 1000, 3),
        "p95_internal_ms": round(i_p95_ms, 3),
        "median_cpu_s": round(c_s, 4),
        "wall_mb_s": round(w_mbs, 2),
        "internal_m_plies_s": round(i_mps, 2),
        "peak_rss_mib": round(rss, 1),
        "raw": rows,
    })

print("\nPAIRED 95% CI COMPARISONS:")
for c in comparisons:
    status = "PASS" if c["passes_5pct_gate"] else "FAIL/TIE"
    print(f"  [{status:<8}] {c['group']:<7} {c['pgnvault']:<30} vs {c['comparator']:<30} ({c['metric']:<11}): {c['ratio_point']:.3f}x [95% CI {c['ci95_low']:.3f}x .. {c['ci95_high']:.3f}x]")

print("\nEXPORT / CODEC / DRIVER / FIXTURE BUDGET CELLS:")
for b in budget_results:
    print(f"  {b['name']:<18} | wall={b['median_wall_ms']:8.2f}ms | p95={b['p95_wall_ms']:8.2f}ms | int={b['median_internal_ms']:8.2f}ms | cpu={b['median_cpu_s']:.3f}s | rss={b['peak_rss_mib']:6.1f}MiB")

if baseline_guardrail:
    print("\nPAIRED INTERLEAVED GUARDRAIL VS 3fe5b85d (<=1.05 p95, <=1.10 RSS):")
    for g in baseline_guardrail:
        p95_r = g["p95_wall_ratio"] if g["primary_metric"] == "wall_ns" else g["p95_internal_ratio"]
        st = "PASS" if (g["passes_p95_5pct_guardrail"] and g["passes_rss_10pct_guardrail"]) else "FAIL"
        print(f"  [{st:<4}] {g['candidate']:<32} ({g['primary_metric']:<11}) | p95_ratio={p95_r:.4f} | rss_ratio={g['rss_ratio']:.4f} ({g['base_3fe5b85_peak_rss_mib']}->{g['cand_peak_rss_mib']} MiB)")

with open(out_json, "w") as f:
    json.dump(summary, f, indent=2)
PY
