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
  <a href="https://www.rust-lang.org/"><img src="https://img.shields.io/badge/Rust-1.89%2B-orange?style=flat-square" alt="Rust 1.89 or newer"></a>
</p>

<p align="center">
  <a href="https://forceply.com/libraries/pgnvault"><strong>Project website</strong></a> · <a href="https://forceply.com/developers">Developer recipes</a> · <a href="https://forceply.com/benchmarks">Benchmarks</a>
</p>

---

**PGN is your database, not just an import format.** PgnVault is a pure-Rust,
MIT-licensed library for applications that need everything from fast PGN
inspection to a full searchable, editable chess database. It can process a game
stream without loading the whole collection, preserve source bytes when nothing
changes, and validate actual legal moves using [GigaChess](https://github.com/forceply/gigachess-rs).

In the linked public qualification matrix (historical run 51620901025), PgnVault is among the fastest tested
implementations for legal replay and statistics. On a million-game corpus it
delivered **1.41–1.43× the speed in single-threaded file-based legal replay** and
**3.28–4.32× the speed in four-worker resident-input replay** than the tested
single-threaded `pgn-reader + shakmaty` reference. The difference is measured
on equivalent mainline legal moves, not raw text scanning.

## Why PgnVault?

| What your application needs | What PgnVault gives you |
| --- | --- |
| **Fast PGN processing** | Lightweight record scanning, tag extraction, seven structural counters, normalized tokenization, and deterministic parallel parsing. |
| **Real chess semantics** | Legal SAN replay, Standard and Chess960, SetUp/FEN positions, comments, NAGs and nested variations. |
| **Large compressed collections** | Bounded reader APIs for PGN, gzip and Zstandard with configurable limits, verification and cancellation. |
| **Exact or normalized export** | Byte-exact passthrough of untouched PGN, plus canonical export for normalized interchange. Edits preserve representable content or fail explicitly. |
| **Search directly in PGN** | Optional ChessDB driver supporting metadata, positions, annotations, variations, counts, witnesses and prepared opening exploration. |
| **Durable editing** | Snapshot-aware, atomic file-backed batch commits and idempotency without modifying the original source PGN. |
| **Own your integration** | Pure Rust, MIT, no unsafe code in our crates, no mandatory database backend or CBVault dependency in the core. |

## Performance: one million real games

Measured on the same 931,772,215-byte Lichess corpus (1,000,000 games,
67,507,026 plies), Linux x86-64 and ARM64 GitHub-hosted runners, six interleaved
rounds per primary comparison. Ratios below are paired estimates from
[qualification run 51620901025](https://github.com/forceply/pgnvault/actions/runs/51620901025)
at immutable code revision
[`48ee6bc`](https://github.com/forceply/pgnvault/commit/48ee6bc8fb1a3b049f3d9c2c826f976442131dd8).
Higher is better.

| Workload | Compared with | x86-64 | ARM64 |
| --- | --- | ---: | ---: |
| File-based structural statistics, one worker | pgn-reader | **1.31×** | **1.43×** |
| Resident-input statistics, one worker | winapi/pgnparser (C++ mmap) | **1.26×** | **1.10×** |
| Parallel statistics, four workers (wall time) | winapi/pgnparser (C++ mmap) | **1.77×** | **2.04×** |
| Resident-input lexical processing | pgn-reader | **1.57×** | **1.91×** |
| Resident-input lexical processing | Disservin (C++20) | **4.12×** | **2.88×** |
| File-based legal replay, one worker | pgn-reader + shakmaty | **1.41×** | **1.43×** |
| Resident-input legal replay, one worker | Disservin (C++20) | **2.02×** | **1.86×** |
| Resident-input legal replay, four workers (wall time) | pgn-reader + shakmaty, one worker | **3.28×** | **4.32×** |

**Actual median file-based legal replay time:** x86-64: 5.34 s → 3.78 s;
ARM64: 5.19 s → 3.64 s. Four-worker resident-input PgnVault replay took
1.73 s and 1.27 s, respectively. Mainline move counts and the canonical
moves2 digest matched across legal-replay comparators.

**Memory-conscious streaming:** legal gzip and Zstandard visitor runs processed
the entire million-game corpus with 3.8–6.1 MiB peak process RSS. These are
bounded legal visitor measurements, distinct from structural partition
materialization (48–51 MiB), resident-input parallel replay (~907–908 MiB),
and the full database/edit/reopen lifecycle (~5.2 GiB peak RSS). Full driver
qualification at 10 million games is planned for 0.2.0.

PgnVault does not win every benchmark: the pure skip-only scanner is slower
than pgn-reader in the measured 1M cases. We list the tradeoffs, exact comparator
revisions, confidence intervals, CPU and RSS observations in the
[qualification receipt](https://github.com/forceply/pgnvault/blob/main/docs/qualification/RELEASE-QUALIFICATION-RECEIPT.md)
and raw workflow artifacts. No universal fastest-parser claim or complete-record
equivalence is inferred from mainline digests.

## Choose your crate

| Crate | Use it when you need |
| --- | --- |
| [`pgnvault`](https://crates.io/crates/pgnvault) | The convenient facade; enables the database driver with feature `driver`. |
| [`pgnvault-core`](https://crates.io/crates/pgnvault-core) | A standalone scanner, parser, legal replay engine, reader and writer. No ChessDB dependency. |
| [`pgnvault-driver`](https://crates.io/crates/pgnvault-driver) | A full PGN-backed ChessDB database for browsing, searching, opening exploration and durable writes. |

Rust 1.88+ (core/facade), 1.89+ (driver) (edition 2024). Tested on Linux, macOS and Windows.
Version `0.2.0` candidate (pending final hosted CI & owner approval); `0.1.0` is published on crates.io. Install:

```sh
cargo add pgnvault@0.2.0
# Or include the native database driver:
cargo add pgnvault@0.2.0 --features driver
```

### Quick start: analyze and replay a PGN

```rust
use pgnvault::{compute_stats, replay_pgn, ParseOptions, ReplayConfig};

let pgn = b"[Event \"Example\"]\n\n1. e4 e5 2. Nf3 Nc6 *\n";

let (stats, coverage) = compute_stats(pgn, &ParseOptions::default());
assert_eq!(stats.records, 1);
assert_eq!(coverage.error_records, 0);

let (games, coverage) = replay_pgn(pgn, &ReplayConfig::default());
assert_eq!(coverage.error_records, 0);
assert_eq!(games[0].mainline.len(), 4);
```

Use `scan_partition_reader` for record boundaries, `visit_pgn_reader` for a
bounded legal visitor, and `parallel_replay` for deterministic parallel
execution. Inspect coverage and diagnostics instead of assuming every input
record succeeded.

### Quick start: open PGN as a database

Enable the facade's `driver` feature:

```rust
use pgnvault::{ReplayConfig, driver::PgnDatabase};

let pgn = b"[Event \"Example\"]\n\n1. e4 e5 2. Nf3 Nc6 *\n";
let db = PgnDatabase::from_bytes(pgn.to_vec(), ReplayConfig::default())
    .expect("valid PGN");

// Untouched PGN stays untouched, including formatting.
let exported = db.export_passthrough_for_snapshot(db.snapshot())
    .expect("export succeeds");
assert_eq!(exported, pgn);
```

Memory-only database handles are read-only. For persistent edits, use
`PgnDatabase::open_path` or `open_with_workspace`, which keep the source file
immutable and publish a new snapshot in an adjacent workspace. The optional
driver directly implements [ChessDB](https://github.com/forceply/chessdb)'s
shared contracts, so applications can use the same typed queries across native
backends.

## Correctness and interoperability

- Legal replay and deterministic parallel results verified on one million
  games on x86-64 and ARM64; 100k regression tier and challenging annotated,
  malformed and nonstandard-start fixtures.
- Byte-exact passthrough and canonical export are different contracts.
  Canonical output is intended for semantic interchange, not byte identity
  with ChessBase formatting.
- The linked CBVault 0.8.0 release candidate was qualified on 25,000 complete
  reopened records across both ingestion paths, including byte-identical
  passthrough and annotation attachment coordinates. CBVault's default
  ChessBase-style export remains separate.
- Explicit resource limits and strict/tolerant parsing. Unsupported values
  are rejected rather than silently dropped. Process-interruption recovery
  is tested; hardware power-loss durability is not claimed.

Read the [technical contract](https://github.com/forceply/pgnvault/blob/main/docs/PGN-CONTRACT.md)
for the complete capability matrix, supported PGN and Chess960 details,
limits, duplicate tags, writer rejections, snapshot semantics, durability
protocol, feature flags and verification boundaries.

## ForcePly ecosystem

Use PgnVault Core independently, or enable the native ChessDB driver.

- [ChessDB](https://github.com/forceply/chessdb) — Shared typed query, record and capability contracts.
- [GigaChess Rust](https://github.com/forceply/gigachess-rs) — Native chess rules, Board96 and moves2.
- [CBVault](https://github.com/itshak/cbvault) — Read ChessBase databases, opening books and archives directly.
- [ScidVault](https://github.com/forceply/scidvault) — Read SCID v3/v4/v5 and export fresh SI4 databases.

Choose only the libraries you need. Each is independently distributed; check the compatibility matrix before combining different published Rust versions.

[Explore ForcePly](https://forceply.com/libraries) · [Architecture and compatibility](https://forceply.com/developers#compatibility)

## License and contributing

MIT. See [LICENSE](https://github.com/forceply/pgnvault/blob/main/LICENSE),
[third-party notices](https://github.com/forceply/pgnvault/blob/main/THIRD_PARTY_NOTICES.md)
and [contribution guidelines](https://github.com/forceply/pgnvault/blob/main/CONTRIBUTING.md).
Bug reports, reproducible compatibility cases and benchmark improvements are
welcome. Please use synthetic or redistributable PGN fixtures.
