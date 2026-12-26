<p align="center">
  <img src="https://raw.githubusercontent.com/forceply/pgnvault/main/assets/logo.png" width="220" alt="PgnVault logo" />
</p>

<h1 align="center">PgnVault</h1>

<p align="center">
  <strong>Fast, lossless PGN processing for Rust chess applications.</strong><br />
  Parse · validate · stream · search · edit · export games directly from PGN.
</p>

<p align="center">
  <a href="https://github.com/forceply/pgnvault/actions/workflows/ci.yml"><img src="https://github.com/forceply/pgnvault/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
  <a href="https://crates.io/crates/pgnvault"><img src="https://img.shields.io/crates/v/pgnvault?style=flat-square&color=blue" alt="crates.io version"></a>
  <a href="https://docs.rs/pgnvault"><img src="https://img.shields.io/docsrs/pgnvault?style=flat-square" alt="API documentation"></a>
  <a href="https://github.com/forceply/pgnvault/blob/main/LICENSE"><img src="https://img.shields.io/badge/license-MIT-blue?style=flat-square" alt="MIT license"></a>
  <a href="https://www.rust-lang.org/"><img src="https://img.shields.io/badge/Rust-1.88%2B-orange?style=flat-square" alt="Rust 1.88+ core / 1.89+ driver"></a>
</p>

<p align="center">
  <a href="https://forceply.com/libraries/pgnvault"><strong>Project website</strong></a> · <a href="https://forceply.com/developers">Developer recipes</a> · <a href="https://forceply.com/benchmarks">Benchmarks</a>
</p>

---

**PGN is your database and serialization engine, not just an import format.** PgnVault is a pure-Rust,
MIT-licensed library (`#![forbid(unsafe_code)]`) for applications that need fast PGN parsing,
bounded streaming, high-throughput native PGN emission, or a searchable, editable PGN database over
GigaChess (`gigachess =0.6.0`).

PgnVault exposes **three distinct output contracts** in `pgnvault-core`:
1. **Original-byte passthrough** (`PassthroughWriter`) — reconstructs untouched PGN source bytes verbatim (valid only when original PGN bytes exist).
2. **Canonical Edwards 1994 serialization** (`CanonicalWriter` and `CanonicalMovetextEmitter`) — normalized STR ordering, canonical SAN, numeric `$N` NAGs, strict rejections, and line wrapping.
3. **ChessBase-compatible native serialization** (`NativePgnWriter`, `ChessBaseTagWriter`, `FusedChessBaseSink`, `TreeChessBaseSink`, `NativeAnnotationArena`) — direct borrowed emission from already-validated GigaChess before/after boards without intermediate `Game` materialization, intermediate PGN reparsing, or duplicate chess replay.

## Why PgnVault?

| What your application needs | What PgnVault gives you |
| --- | --- |
| **Fast native PGN emission (`0.2.0`)** | Zero-allocation hot-path writer (`NativePgnWriter`), fused direct mainline emission with zero-replay branch pivot, and O(1) single-pass `NativeAnnotationArena` usable by any GigaChess producer. |
| **Fast PGN processing** | Lightweight record scanning, `split_game_ranges`, tag extraction, seven structural counters, normalized tokenization, and deterministic parallel parsing. |
| **Real chess semantics** | Legal SAN replay, Standard and Chess960, SetUp/FEN positions, comments, NAGs and nested variations over `gigachess =0.6.0`. |
| **Large compressed collections** | Bounded streaming APIs for PGN, gzip (`flate2` pure-Rust) and Zstandard (`ruzstd`) qualified up to 10M games with low-MiB overhead, verification, and cancellation. |
| **Search directly in PGN** | Optional ChessDB driver (`pgnvault-driver`) supporting metadata, positions, annotations, variations, counts, witnesses, and prepared opening exploration. |
| **Durable editing** | Snapshot-aware, atomic file-backed batch commits and idempotency without modifying the original source PGN. |
| **Clean architecture** | Pure Rust, MIT, `#![forbid(unsafe_code)]`, zero `chessdb*` or `cbvault*` dependencies in `pgnvault-core`. |

## Performance: native PGN emission (`0.2.0`)

Measured end-to-end writing actual PGN files on GitHub-hosted Linux x86-64 (`ubuntu-24.04`) and
ARM64 (`ubuntu-24.04-arm`) runners, comparing published **CBVault `0.7.0`** (`39bddee0`) against the
CBVault integration driven by **`pgnvault-core 0.2.0`** under identical Rust `1.97.1` `--release`
settings, 1 warmup + **7 alternating interleaved pairs** per cell (CBVault qualification run
`51977347213`, 392 raw observations across 28 cells):

- **1M regular games (`realistic-1000000`, `.cbh` & `.2cbh`, 1 & 4 workers mapped):** geometric wall-time
  reduction of **23.46% on x86-64** (`1.31×`) and **30.22% on ARM64** (`1.43×`) across the four primary
  cells (`4/4` cells CI95-supported ≥ 5% on both architectures; all 8 cells including 8-worker and
  positioned I/O improved by **17.3%–34.1%**).
- **100K richly annotated games (`rich-100000`, 100% annotated + variations, `.cbh` & `.2cbh`, mapped & positioned):**
  **33.48%–51.47%** wall-time reduction across tested cells, up to **2.06×** speedup.
- **Exact parity & memory:** **100% byte-identical** ChessBase-style PGN output to published CBVault `0.7.0`
  on tested corpora (`failures = 0`), with peak RSS increase within **1.58%** (`1.00×–1.02×`).

These native-emission gains measure PGN generation from decoded native games and are distinct from
general PGN parsing speed below. Byte parity is measured against the pinned CBVault `0.7.0` exporter, not
claimed as exhaustive parity with every proprietary ChessBase desktop application version.

## Performance: parsing & legal replay (one million real games)

Measured on the 931,772,215-byte Lichess corpus (1,000,000 games, 67,507,026 plies), Linux x86-64
and ARM64 GitHub-hosted runners, six interleaved rounds per comparison (qualification run
`51974525944`). Higher is better.

| Workload | Compared with | x86-64 | ARM64 |
| --- | --- | ---: | ---: |
| File-based structural statistics, one worker (`P2`) | `pgn-reader` | **1.16×** | **1.43×** |
| Resident-input statistics, one worker (`P2`) | `winapi/pgnparser` (C++ mmap) | **1.29×** | **1.11×** |
| Parallel statistics, four workers (`P8`) | `winapi/pgnparser` (C++ mmap) | **1.97×** | **2.05×** |
| Resident-input lexical processing (`P3`) | `pgn-reader` | **1.20×** | **1.91×** |
| Resident-input lexical processing (`P3`) | `Disservin` (C++20) | **2.27×** | **2.88×** |
| File-based legal replay, one worker (`P4`) | `pgn-reader + shakmaty` | **1.43×** | **1.41×** |
| Resident-input legal replay, one worker (`P4`) | `Disservin` (C++20) | **1.57×** | **1.86×** |
| Resident-input legal replay, four workers (`P8`) | `pgn-reader + shakmaty` (1w) | **3.18×** | **4.32×** |

**Disclosed tradeoffs (44/48 paired gates pass; no universal superiority claim):** PgnVault's pure
skip-only scanner (`P0 file` and `P0 resident`) is slower than `pgn-reader` at 1M games on both
architectures (**0.69× / 0.61×** on x86-64; **0.83× / 0.93×** on ARM64) — the same 4 pure-skip
tradeoffs disclosed in `0.1.0`, not new regressions. Mainline move counts and canonical `moves2`
digests match across legal-replay comparators; no complete-record equivalence is inferred from
mainline digests alone.

## Memory-conscious streaming vs. resident driver scale

Streaming and in-memory driver resource envelopes are qualified and reported **separately**:

- **10M-game bounded streaming (`pgnvault-core`, qualified on `aiserver` x86-64, 10,000,000 games / 7.64 GB):**
  - `scan_partition_reader_with_observer`: `13.75 s` (`727k games/s`), `~2.5 MiB` streaming overhead (`0` errors).
  - `CertifiedGzipReader` / `CertifiedZstdReader`: `60.24 s` (`166k/s`) / `57.91 s` (`173k/s`), `~3.0 MiB` overhead (`0` errors).
  - `visit_pgn_reader` (legal replay, `671.7M` plies): `52.15 s` (`192k/s`), `~3.7 MiB` overhead (`0` errors).
  - `NativePgnWriter` (fused emission, `640M` plies / `5.80 GB`): `15.02 s` (`666k/s`), `32 B` writer capacity (`0` hot-path heap allocations).
- **1M-game resident `pgnvault-driver` (`PgnDatabase`):** qualified at 1M games (`~5.3 GiB` peak RSS for full ingest + queries + edit + export + reopen on 16 GiB hosted runners). At 10M games, measured compact resident footprint (`1,497 B` live / `3,131 B` peak per game at 100k) projects to `~13.9 GiB` live / `~29.2 GiB` peak, so **resident `pgnvault-driver` remains 1M-qualified** (not 10M-qualified on 16 GiB hosts), pending a future disk-backed/memory-efficient indexing design.

See [docs/qualification/RELEASE-QUALIFICATION-0.2.0-RECEIPT.md](docs/qualification/RELEASE-QUALIFICATION-0.2.0-RECEIPT.md) and
[docs/qualification/RELEASE-QUALIFICATION-RECEIPT.md](docs/qualification/RELEASE-QUALIFICATION-RECEIPT.md) for raw metrics,
guardrail checks, and artifacts.

## Choose your crate

| Crate | MSRV | Use it when you need |
| --- | --- | --- |
| `pgnvault` | **1.88** (default) / **1.89** (`driver`) | The convenient facade; enables the database driver with feature `driver`. |
| `pgnvault-core` | **1.88** | Standalone scanner, splitter, parser, legal replay engine, streaming codecs, and native PGN writer. Zero `chessdb*` or `cbvault*` dependencies. |
| `pgnvault-driver` | **1.89** | Full PGN-backed ChessDB database for browsing, searching, opening exploration, and durable writes. |

Edition 2024. Tested on Linux (x86-64 & ARM64), macOS, and Windows.

```sh
cargo add pgnvault@0.2.0
# Or include the native ChessDB driver:
cargo add pgnvault@0.2.0 --features driver
```

### Quick start: analyze and replay a PGN

```rust
use pgnvault::{compute_stats, replay_pgn, ParseOptions, ReplayConfig};

let pgn = b"[Event "Example"]

1. e4 e5 2. Nf3 Nc6 *
";

let (stats, coverage) = compute_stats(pgn, &ParseOptions::default());
assert_eq!(stats.records, 1);
assert_eq!(coverage.error_records, 0);

let (games, coverage) = replay_pgn(pgn, &ReplayConfig::default());
assert_eq!(coverage.error_records, 0);
assert_eq!(games[0].mainline.len(), 4);
```

### Quick start: native borrowed PGN emission

```rust
use pgnvault::gigachess::{Board, san::san_to_move};
use pgnvault::{ChessBaseTagWriter, NativePgnWriter};

let mut writer = NativePgnWriter::new();
let mut out = Vec::new();

let mut tags = ChessBaseTagWriter::new(&mut out);
tags.push_escaped_tag(b"[Event "", "Native Example");
tags.push_raw_tag(b"[Result "", "*");
tags.finish_tags();

let mut board = Board::startpos();
let mut sink = writer.begin_fused_movetext(&mut out);
for san in ["e4", "e5", "Nf3", "Nc6"] {
    let mv = san_to_move(&board, san).unwrap();
    sink.on_move_before(&board, mv);
    board.play(mv).unwrap();
    sink.on_move_after(&board);
}
sink.finish().unwrap();
NativePgnWriter::finish_result_bytes(&mut out, "*");
```

### Quick start: open PGN as a database

Enable the facade's `driver` feature:

```rust
use pgnvault::{ReplayConfig, driver::PgnDatabase};

let pgn = b"[Event "Example"]

1. e4 e5 2. Nf3 Nc6 *
";
let db = PgnDatabase::from_bytes(pgn.to_vec(), ReplayConfig::default())
    .expect("valid PGN");

// Untouched PGN stays untouched, including formatting.
let exported = db.export_passthrough_for_snapshot(db.snapshot())
    .expect("export succeeds");
assert_eq!(exported, pgn);
```

Memory-only database handles are read-only. For persistent edits, use `PgnDatabase::open_path` or
`open_with_workspace`, which keep the source file immutable and publish a new snapshot in an adjacent
workspace. The optional driver directly implements ChessDB's shared contracts.

## Correctness and interoperability

- Legal replay, canonical streaming, and deterministic parallel execution verified on 1M games on
  x86-64 and ARM64, plus 100k regression, dense/messy/Chess960 fixtures, and 10M bounded streaming.
- Byte-exact passthrough, canonical Edwards 1994 export, and ChessBase-compatible native emission
  are strictly separated contracts.
- Explicit resource limits and strict/tolerant parsing. Unsupported values are rejected rather than
  silently dropped. Process-interruption recovery is tested; hardware power-loss durability is not claimed.

Read the [technical contract](docs/PGN-CONTRACT.md) for the complete capability matrix, supported PGN
and Chess960 details, limits, duplicate tags, writer rejections, snapshot semantics, durability
protocol, feature flags, and verification boundaries.

## License and contributing

MIT. See [LICENSE](LICENSE), [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md), and
[CONTRIBUTING.md](CONTRIBUTING.md).
Bug reports, reproducible compatibility cases, and benchmark improvements are welcome. Please use
synthetic or redistributable PGN fixtures.
