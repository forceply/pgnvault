<p align="center">
  <img src="https://raw.githubusercontent.com/forceply/pgnvault/main/assets/logo.png" width="220" alt="PgnVault logo" />
</p>

<h1 align="center">PgnVault</h1>

<p align="center">
  <strong>Fast, lossless PGN processing for Rust, JavaScript and TypeScript chess applications.</strong><br />
  Parse · validate · stream · index · search · edit · export games directly from PGN.
</p>

<p align="center">
  <a href="https://github.com/forceply/pgnvault/actions/workflows/ci.yml"><img src="https://github.com/forceply/pgnvault/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
  <a href="https://crates.io/crates/pgnvault"><img src="https://img.shields.io/crates/v/pgnvault?style=flat-square&color=blue" alt="crates.io version"></a>
  <a href="https://www.npmjs.com/package/pgnvault"><img src="https://img.shields.io/npm/v/pgnvault?style=flat-square&color=blue" alt="npm version"></a>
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
bounded streaming, checked native PGN emission, streaming `chessdb::record::Game` interchange, or
a searchable, editable PGN database over GigaChess (`gigachess =0.6.1`). Under ForcePly ADR-001,
PgnVault is the sole shared document-level PGN implementation across native Rust ForcePly consumers
while remaining standalone with zero dependency on physical binary format drivers (`cbvault`,
`scidvault`, `plybyte`).

## A million real games, in seconds

**PgnVault 0.4.1 (MIT)** vs **pgn-reader 0.30.0 + Shakmaty 0.31.0 (GPL-3.0-or-later)**, using the same checked legal and annotated event outputs. Public Lichess CC0, 1,000,000 games / 67,507,026 resolved plies; native Linux x86-64 and ARM64, five counterbalanced independent process pairs.

| Matched native workflow | PgnVault · x64 / ARM64 | pgn-reader + Shakmaty · x64 / ARM64 | Paired speedup |
| --- | ---: | ---: | ---: |
| Legal SAN → moves2, warm file, one worker | **4.592 / 2.981 s** | 6.315 / 4.367 s | **1.38× / 1.47×** |
| Legal replay, four symmetric workers | **1.976 / 0.750 s** | 3.079 / 1.107 s | **1.56× / 1.47×** |
| Annotated legal event stream, one worker | **4.929 / 3.095 s** | 6.623 / 4.467 s | **1.35× / 1.44×** |
| Ordered raw header extraction, one worker | 1.052 / 0.821 s | **0.722 / 0.623 s** | 0.70× / 0.75× |

That is roughly **218,000–335,000 games/s** in single-worker checked legal replay, or **506,000–1.33 million games/s** with four workers on already sharded input. Both libraries resolve legal moves and produce exact ordered record proof outputs; raw header-only extraction remains faster with pgn-reader. The warm-file result includes record proof accumulation, not complete database import, fully materialized Game-tree creation or PGN rewriting. The four-worker comparison does not charge either arm partition construction; cold/resident, CPU/RSS, confidence intervals and the separate authored nested-variation corpus are in the [complete reproducible qualification](https://github.com/forceply/pgnvault/blob/ef8ebe8/docs/qualification/published-041-vs-current-pgn-reader-52572448450/RECEIPT.md).

Use the resulting native Board96 positions and moves2 words directly with GigaChess, and the optional shared ChessDB model without an intermediate PGN/SAN translation. The MIT license and complete checked record/serialization contract remain independent from the comparator.

PgnVault exposes **three distinct output contracts** in `pgnvault-core`:
1. **Original-byte passthrough** (`PassthroughWriter`) — reconstructs untouched PGN source bytes verbatim (valid only when original PGN bytes exist).
2. **Canonical Edwards 1994 serialization** (`CanonicalWriter` and `CanonicalMovetextEmitter`) — normalized STR ordering, canonical SAN, numeric `$N` NAGs (`u16` supported), analysis null moves (`--`), strict rejections, and line wrapping.
3. **ChessBase-compatible native serialization** (`NativePgnWriter`, `ChessBaseTagWriter`, `CheckedTagPolicy`, `FusedChessBaseSink`, `TreeChessBaseSink`, `NativeAnnotationArena`) — direct borrowed emission from already-validated GigaChess before/after boards with checked tag validation (`try_push_*`) and atomic rollback, zero hot-path allocations, and zero intermediate PGN reparsing.

## Why PgnVault `0.4.1`?

| What your application needs | What PgnVault gives you |
| --- | --- |
| **Publisher annotations and portable fragments (0.4.0)** | Explicit finite symbolic annotation vocabulary, exact source spans, typed numeric NAGs, full variation trees, bare movetext from a caller-supplied position, and shared movetext emission without a second parser. [Dialect guide](docs/PUBLISHER-DIALECT.md). |
| **Complete shared PGN interchange (`0.3.0`)** | Full `u16` NAGs (`NagPolicy::{StandardU8, ExtendedU16}`), analysis null moves (`NullMovePolicy::{Reject, AllowAnalysis}` for `--`/`Z0`), branch-local move-indicator validation (`MoveIndicatorPolicy`), `AttachmentPoint::BeforeMove`, and streaming `read_pgn_games` / `write_pgn_game` over `chessdb::record::Game`. |
| **Checked native PGN emission (`0.2.0` + `0.3.0`)** | Zero-allocation hot-path writer (`NativePgnWriter`), fused mainline + zero-replay branch pivot, and checked tag APIs (`CheckedTagPolicy::{StrictCanonical, ChessBaseChecked}`, `NativeEmissionError::InvalidTag`) with atomic rollback. |
| **Bounded-RAM disk-indexed PGN queries (`0.3.0`)** | Optional, disposable, SHA-256-verified `PVIDX002` sidecar index (`DiskIndexedPgnDatabase`, `build_disk_index`) over the original immutable `.pgn`, with pinned file descriptors, end-to-end payload integrity, consistent source invalidation, exact ChessDB three-valued + ordered-error semantics, and `43.3 MiB` peak RSS at 1M games. |
| **Fast PGN processing & compressed streaming** | Single-pass record scanning, `split_game_ranges`, tag extraction, seven structural counters, legal Standard/Chess960 replay, and bounded streaming over raw PGN, gzip (`flate2` pure-Rust), and Zstandard (`ruzstd`) qualified up to 10M games. |
| **Resident search & durable editing** | Full ChessDB driver (`PgnDatabase`) for metadata, exact positions, annotations, variations, counts, witnesses, prepared opening exploration, and atomic snapshot-aware edits without mutating the source `.pgn`. |
| **Clean architecture** | Pure Rust, MIT, `#![forbid(unsafe_code)]`, zero `chessdb*` or binary-driver dependencies in `pgnvault-core`. |

**0.4.1:** Adds a checked header-only writer for source-preserving editing, preserves legal semicolon comments containing closing braces, and provides explicit checked historical ChessBase tag methods without changing existing policy defaults. Native shared-game emission avoids duplicate legal-move admission and header copies. Private position-only replay acceleration retains exact query outputs; opening paths remain unchanged. GigaChess 0.6.1 corrects standard FEN variant inference and cached-checker admission. See the [header/comment engineering receipt](docs/qualification/checked-header-comment-final-optimized-guard.md) and [narrow query qualification](openspec/changes/evaluate-query-checkered-replay/evidence/position-only-52491888822/RECEIPT.md); [Final consolidated qualification and release receipt](https://github.com/forceply/pgnvault/releases/tag/v0.4.1) includes the actual same-commit measured results and accepted performance tradeoffs.

**0.4.0:** Opt in to documented publisher annotations rather than treating arbitrary malformed moves as comments. Source layout and fragment APIs support native editing workflows while the default strict parser remains unchanged. [0.4.0 qualification, direct 0.3.2 baseline, and measured tradeoffs](docs/qualification/RELEASE-QUALIFICATION-0.4.0-RECEIPT.md).

**0.3.2:** Opt-in numeric-zero and lowercase castling SAN aliases; strict legality, suffix checks and canonical uppercase output are preserved. The default strict replay path is specialized once per game; all 24 final 100K regression guardrails pass. [Release notes and measured tradeoffs](https://github.com/forceply/pgnvault/releases/tag/v0.3.2).

**0.3.1 patch:** successive `write_pgn_game` calls now emit blank-line-separated PGN records with LF or CRLF. The shared writer owns this interoperability contract.

## Browser and Node.js — same native engine

`pgnvault@0.4.2` targets the checked native PgnVault 0.4.1 Rust PGN parser and writer compiled to WebAssembly. This version is published on [npm](https://www.npmjs.com/package/pgnvault/v/0.4.2); all three native 0.4.1 crates are published on crates.io. Cross-realm unsigned-byte views (for example, iframe or test-environment input) remain supported. No independent JavaScript parser, server request, or CDN is required. It returns native moves2, Board96 and shared logical game records, including nested variations, comments and numeric NAGs.

```sh
npm install pgnvault@0.4.2
```

```ts
import { initialize, parse, serialize } from 'pgnvault';
await initialize(); // once per JavaScript realm
const { game } = parse('1. e4 e5 *').games[0];
console.log(game.line.moves[0].word); // moves2
console.log(serialize(game));
```

For Vite and packaged webviews, explicitly pass the local WASM asset URL. After one initialization, document operations are synchronous and offline. The browser package is bounded to interactive documents; native Rust streaming and database APIs remain the right choice for large collections. Qualified on Node 20/24 and packed Chromium/WebKit consumers with native tree and canonical byte parity. [JavaScript documentation](bindings/wasm/README.md) · [Browser qualification and npm receipt](docs/qualification/browser-wasm/README.md).

### Measured Node.js import workflows

The exact published PgnVault 0.4.2 WASM package, four Node 22/24 configurations on Linux x64/ARM64, five randomized independent-process pairs:

- 1,000 actual games / 66,020 mainline plies converted to identical ordered headers, starting Board96 bytes and Move2 words: **101.81–128.15 ms** with PgnVault, **117.61–158.52 ms** with chessops 0.15.2 + GigaChess conversion (1.05–1.30×, all four confidence intervals above 1); 1.28–2.99× vs the other tested syntax-parser + GigaChess stacks.
- For simple preframed mainline records, pure GigaChess 0.10.0 parsing + checked replay is faster (34.34–52.88 ms); choose it when the full PgnVault document contract is unnecessary.
- End-position inspection of 200 games is near parity or slower versus chessops; plain checked read + write of 193 games is slower (0.68–0.80×). PgnVault has a larger cold startup cost in most compared stacks. Rich authored roundtrip fidelity is separately qualified, not a timed victory claim.

These are exact common output projections, not a pure parser-only or browser speed ranking. [Four-configuration raw evidence, versions, cold/warm and rich parity](https://github.com/forceply/pgnvault/blob/ed9aa5402b031f7f7fd0422b54881623f3b71664/benchmarks/wasm-competitive-042/results/52573410421/RECEIPT.md).

## Performance: checked native PGN emission (`0.4.1` vs `0.4.0`)

Paired real 25,000-game benchmark on Linux x86-64 and ARM64, exact output parity:

| Operation | x86-64 | ARM64 |
| --- | ---: | ---: |
| Checked document export | 183.52 → 140.90 ms (1.29×) | 131.49 → 101.06 ms (1.30×) |
| Actual PlyByte-core adapter writer (benchmark-only) | 193.38 → 147.32 ms (1.32×) | 132.20 → 102.10 ms (1.30×) |
| 1M exact position count | 2884.50 → 2819.03 ms (1.02×) | 2222.70 → 2128.17 ms (1.04×) |

Checked real-25k document allocations decreased from 827,377 to 77,741 (90.6% fewer); RSS was essentially unchanged. The source-preserving writer and compact replay were near-neutral against 0.4.0 in the controlled Intel/ARM repeat. An earlier AMD source writer guard observed +5.01%/+7.84% paired latency; established 100k historical guard 21/24 and competitive matrix 44/48. These disclosed residuals were accepted for this release; no universal speed claim. [Independent raw evidence and methodology](https://github.com/forceply/pgnvault/blob/0ffbe30/docs/qualification/consolidated-0.4.1-2a5aac/FINAL-CAUSAL-RECEIPT.md).

## Performance: shared `Game` interchange (`0.3.0`)

Measured on `aiserver` (x86-64, Rust `1.97.1` `--release`, 7 alternating interleaved pairs) over
25,000 richly annotated games containing comments, before-move comments, nested variations, `$300`
extended `u16` NAGs, and `--` analysis null moves with **100% exact `chessdb::record::Game` equality**
against PlyByte's private PGN parser (`plybyte-core`):

- **Streaming read (`read_pgn_games`):** `201.00 ms` vs. `579.57 ms` (**2.88× faster**).
- **Resident byte-slice read (`read_pgn_games_bytes`):** `188.19 ms` vs. `579.57 ms` (**3.08× faster**).
- **Canonical write (`write_pgn_game`):** `155.99 ms` vs. `348.17 ms` (**2.23× faster**).

## Performance: disk-backed `PVIDX002` sidecar vs. resident `PgnDatabase` (1M games)

Measured on `aiserver` (x86-64, Rust `1.97.1` `--release`, `max_position_plies = 20`, 1,000,000 games /
`248.6 MiB` PGN with 5% missing `[ECO]` to exercise ChessDB three-valued logic), asserting **100% exact
parity** across counts, page IDs, and sorted pages:

| Workload (1M games) | `DiskIndexedPgnDatabase` (`PVIDX002`) | Resident `PgnDatabase` | Delta / Tradeoff |
| --- | ---: | ---: | --- |
| **Peak RSS (HWM)** | **`43.3 MiB`** | `2,395.5 MiB` | **55.3× less RAM** |
| **Build / Ingest** | `8.89 s` (`147.1 MiB` sidecar, `145.1 MiB` scratch, 13 runs) | `3.88 s` | Disposable `0.59×` PGN sidecar |
| **Verified `open()`** | `2,598.4 ms` (`267.9 ms` at 100K) | — | Full payload SHA-256 + structural scan + source SHA-256 + bounded seal |
| **Selective exact position** (ply 16 Marshall, 1,000 hits) | **`18.24 ms`** warm / `19.19 ms` cold | `993.44 ms` | **54.5× faster** |
| **Sorted combined page** (`ECO+Year+Elo`, `WhiteEloDesc`, 48,683 hits) | **`50.08 ms`** warm / `42.68 ms` cold | `180.60 ms` | **3.61× faster** |
| **3VL negated ECO count** (`NOT(ECO=C65)`, 700,000 hits, 50K Unknown) | **`49.00 ms`** warm / `39.82 ms` cold | `116.14 ms` | **2.37× faster** |
| **ECO exact count** (250,000 hits) | **`40.83 ms`** warm / `38.44 ms` cold | `64.34 ms` | **1.58× faster** |
| **Browse** (`Eligibility::Games`, page 25 + exact total) | **`61.06 ms`** warm / `47.43 ms` cold | `68.31 ms` | **1.12× faster** |
| **Combined predicate page** (48,683 hits) | `64.06 ms` warm / `42.73 ms` cold | `42.75 ms` | Parity cold; bounded RAM |
| **Hot opening tree lookup** (`e4`) | **`0.02 ms`** | — | Verified binary search + pinned source stamp/window check |
| **Folded player exact count** (`White="w_42"`, 1,003 hits) | `57.12 ms` warm / `51.42 ms` cold | `0.51 ms` | **Tradeoff:** scans 80-byte record entries to keep `43.3 MiB` RSS |

**Immutable-source contract & disclosed sidecar tradeoffs:**
- `DiskIndexedPgnDatabase` requires an immutable source `.pgn` file while open; atomic path replacement (`rename`) preserves an already-opened handle on its pinned original inode, while ordinary in-place edits, truncation, or extension of the pinned file invalidate the database. The caller must keep pinned files immutable; do not synchronize or edit them in place.
- `open()` verifies the full sidecar payload SHA-256, structural offsets/counts/bounds, `ReplayConfig` fingerprint, and full source `.pgn` SHA-256 on pinned `Arc<File>` handles (`267.9 ms` at 100K; `2,598.4 ms` at 1M).
- Before and after reads/queries, pinned metadata and content seals are checked. Unix link-count decreases (e.g. atomic path replacement) require a one-time full SHA-256 check of the original changed-stamp descriptor before accepting its new stamp, shared by cloned handles; increased link counts or other unexplained changes fail closed. Ordinary reads do not full-hash large files. A full FNV-1a content check runs for sources at most 512 KiB, for sources at most 4 MiB on platforms without the Unix change-time witness, and for sources at most 4 MiB in the 50 ms coarse-mtime window on Unix. Otherwise a bounded 12 KiB head/mid/tail probe supplements the OS stamps; each record read checks its own PGN slice. This is an **immutable-source contract**, not a cryptographic guarantee against deliberately timestamp-preserving interior changes on sampled-only files or unreliable filesystems. Such a change may be detected only on record read or a full reopen. Use atomic replacement and reopen for new content.
- Unindexed text lookups (such as folded exact player name at `57.12 ms` vs. `0.51 ms` resident) and dense `opening_statistics` scans trade latency for `55×` lower peak RAM.
- The `PVIDX002` format is disposable and rebuildable via `open_or_build`; the original `.pgn` remains the sole authoritative durable source.

## Performance: native PGN emission (`0.2.0` + `0.3.0`)

Measured end-to-end writing actual PGN files on GitHub-hosted Linux x86-64 (`ubuntu-24.04`) and
ARM64 (`ubuntu-24.04-arm`) runners, comparing published **CBVault `0.7.0`** (`39bddee0`) against the
CBVault integration driven by **`pgnvault-core`** under identical Rust `1.97.1` `--release`
settings, 1 warmup + **7 alternating interleaved pairs** per cell (CBVault qualification run
`51977347213`, 392 raw observations across 28 cells):

- **1M regular games (`realistic-1000000`, `.cbh` & `.2cbh`, 1 & 4 workers mapped):** geometric wall-time
  reduction of **23.46% on x86-64** (`1.31×`) and **30.22% on ARM64** (`1.43×`) across the four primary
  cells (`17.3%–34.1%` across all 8 cells).
- **100K richly annotated games (`rich-100000`, 100% annotated + variations):** **33.48%–51.47%** wall-time
  reduction across tested cells, up to **2.06×** speedup.
- **Exact parity & memory:** **100% byte-identical** ChessBase-style PGN output to published CBVault `0.7.0`
  on tested corpora (`failures = 0`), with peak RSS within **1.58%** (`1.00×–1.02×`). Checked tag APIs
  added in `0.3.0` preserve zero ordinary hot-path allocations (`native_writer_zero_alloc`).

## Performance: parsing & legal replay (one million real games)

Measured on the 931,772,215-byte Lichess corpus (1,000,000 games, 67,507,026 plies), Linux x86-64
and ARM64 GitHub-hosted runners, six interleaved rounds per comparison. The final release revision
`a786749`, [run 52245998707](https://github.com/forceply/pgnvault/actions/runs/52245998707),
passed 45/48 paired speedup gates in the initial matrix. Higher is better.

| Workload | Compared with | x86-64 | ARM64 |
| --- | --- | ---: | ---: |
| File-based structural statistics, one worker (`P2`) | `pgn-reader` | **1.42×** | **1.43×** |
| Resident-input statistics, one worker (`P2`) | `winapi/pgnparser` (C++ mmap) | **1.37×** | **1.08×** |
| Parallel statistics, four workers (`P8`) | `winapi/pgnparser` (C++ mmap) | **1.44×** | **2.18×** |
| Resident-input lexical processing (`P3`) | `pgn-reader` | **1.68×** | **1.92×** |
| Resident-input lexical processing (`P3`) | `Disservin` (C++20) | **4.32×** | **2.80×** |
| File-based legal replay, one worker (`P4`) | `pgn-reader + shakmaty` | **1.45×** | **1.47×** |
| Resident-input legal replay, one worker (`P4`) | `Disservin` (C++20) | **2.08×** | **1.73×** |
| Parallel legal replay, four workers (`P8`) | `pgn-reader + shakmaty` (1w) | **2.78×** | **4.64×** |

**Disclosed tradeoffs (no universal superiority claim):** At 1M games, pure skip-only file/resident
scanning vs `pgn-reader` measured 0.75×/0.80× on x86-64 and 0.95×/1.06× on ARM64.
The final 100K targeted reruns passed 22/24 v0.2.0 timing/RSS guardrails: compact Board96
single-thread x86-64 median +6.3%, p95 +10.5%; parallel median +3.3%, p95 +7.4%.
ARM64 passed all 12 cells. The owner accepted these timing tradeoffs on 2026-12-28; the
final correctness remediation did not change the core parser tree. Mainline move counts and canonical
`moves2` digests match the legal-replay oracles; no complete-record equivalence is inferred
from mainline digests alone.

## Scale boundaries: 10M bounded core streaming vs. 1M database queries

Streaming, resident database, and disk-indexed query envelopes are qualified and reported **separately**:

- **10M-game bounded streaming (`pgnvault-core`, qualified on `aiserver` x86-64, 10,000,000 games / 7.64 GB):**
  - `scan_partition_reader_with_observer`: `13.75 s` (`727k games/s`), `~2.5 MiB` streaming overhead (`0` errors).
  - `CertifiedGzipReader` / `CertifiedZstdReader`: `60.24 s` (`166k/s`) / `57.91 s` (`173k/s`), `~3.0 MiB` overhead (`0` errors).
  - `visit_pgn_reader` (legal replay, `671.7M` plies): `52.15 s` (`192k/s`), `~3.7 MiB` overhead (`0` errors).
  - `NativePgnWriter` (fused emission, `640M` plies / `5.80 GB`): `15.02 s` (`666k/s`), `32 B` writer capacity (`0` hot-path heap allocations).
- **1M-game disk-backed `DiskIndexedPgnDatabase` (`pgnvault-driver`, `PVIDX002`):** qualified at **100K and 1M games** (`43.3 MiB` peak RSS at 1M, `147.1 MiB` sidecar, `145.1 MiB` merge scratch, full end-to-end SHA-256 verification and exact 3VL + ordered-error parity). **10M-game disk-index qualification is explicitly deferred** to a subsequent qualification milestone on a host with sufficient disk headroom (`~10+ GiB` for a 10M `.pgn` + sidecar + merge scratch); it was **not** executed in `0.3.0`.
- **1M-game resident `PgnDatabase` (`pgnvault-driver`):** qualified at **1M games** (`~2.4 GiB` compact / `~5.3 GiB` full ingest + edit + export + reopen on 16 GiB hosted runners).

See [docs/qualification/RELEASE-QUALIFICATION-0.3.0-RECEIPT.md](docs/qualification/RELEASE-QUALIFICATION-0.3.0-RECEIPT.md)
and [docs/ECOSYSTEM-INTEGRATION-0.3.0.md](docs/ECOSYSTEM-INTEGRATION-0.3.0.md) for raw metrics,
adversarial integrity/3VL evidence, and downstream migration guidance.

## Choose your crate

| Crate | MSRV | Use it when you need |
| --- | --- | --- |
| `pgnvault` | **1.88** (default) / **1.89** (`driver`) | The convenient facade; enables the database driver, interchange, and disk sidecar with feature `driver`. |
| `pgnvault-core` | **1.88** | Standalone scanner, splitter, parser, legal replay engine, streaming codecs, and checked native PGN writer. Zero `chessdb*` or binary-driver dependencies. |
| `pgnvault-driver` | **1.89** | Full PGN-backed ChessDB database (`PgnDatabase`), streaming `Game` interchange (`read_pgn_games` / `write_pgn_game`), disposable `PVIDX002` disk-backed sidecar (`DiskIndexedPgnDatabase`), and durable writes. |

Edition 2024. Tested on Linux (x86-64 & ARM64), macOS, and Windows.

```sh
cargo add pgnvault@0.4.1
# Or include the native ChessDB driver, Game interchange, and PVIDX002 sidecar:
cargo add pgnvault@0.4.1 --features driver
```

### Quick start: analyze and replay a PGN

```rust
use pgnvault::{compute_stats, replay_pgn, ParseOptions, ReplayConfig};

let pgn = b"[Event \"Example\"]\n\n1. e4 e5 2. Nf3 Nc6 *\n";

let (stats, coverage) = compute_stats(pgn, &ParseOptions::default());
assert_eq!(stats.records, 1);
assert_eq!(coverage.error_records, 0);

let (games, coverage) = replay_pgn(pgn, &ReplayConfig::interchange());
assert_eq!(coverage.error_records, 0);
assert_eq!(games[0].mainline.len(), 4);
```

### Quick start: checked native borrowed PGN emission

```rust
use pgnvault::gigachess::{Board, san::san_to_move};
use pgnvault::{CheckedTagPolicy, ChessBaseTagWriter, NativePgnWriter};

let mut writer = NativePgnWriter::new();
let mut out = Vec::new();

let mut tags = ChessBaseTagWriter::new(&mut out);
tags.try_push_escaped_tag(b"[Event \"", "Native Example", CheckedTagPolicy::ChessBaseChecked)
    .unwrap();
tags.try_push_raw_tag(b"[Result \"", "*", CheckedTagPolicy::ChessBaseChecked)
    .unwrap();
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

### Quick start: streaming `Game` interchange & disk-indexed queries

Enable the facade's `driver` feature:

```rust
use chessdb::record::Cancel;
use pgnvault::driver::{
    DiskIndexConfig, DiskIndexedPgnDatabase, PgnInterchangeConfig, default_sidecar_path,
    read_pgn_games_bytes,
};

let pgn = b"[Event \"Example\"]\n[ECO \"C65\"]\n[Result \"*\"]\n\n1. e4 -- $300 e5 *\n";
let cancel = Cancel::default();
let cfg = PgnInterchangeConfig::strict_canonical_interchange();
let count = read_pgn_games_bytes(pgn, &cfg, &cancel, |_game| Ok(())).unwrap();
assert_eq!(count, 1);

// For bounded-RAM queries over large .pgn files on disk:
// let sidecar = default_sidecar_path(pgn_path);
// let (db, _stats) = DiskIndexedPgnDatabase::open_or_build(
//     pgn_path, &sidecar, &DiskIndexConfig::default(), &cancel,
// )?;
```

For PGN imports that use `0-0` / `0-0-0` or `o-o` / `o-o-o`, opt into
`CastlingNotation::Tolerant` on `read_pgn_games_with_castling_notation` (reader) or
`read_pgn_games_bytes_with_castling_notation` (byte slice). These functions retain the selected
structural parsing, null-move, suffix, and move-indicator policies. The existing tolerant parse
mode also accepts these aliases in semantic replay and database ingestion; strict mode is unchanged.
All canonical exports use uppercase `O-O` / `O-O-O`. Old tolerant disk indexes require rebuilding.

Memory-only `PgnDatabase` handles are read-only. For persistent edits, use `PgnDatabase::open_path`
or `open_with_workspace`, which keep the source file immutable and publish a new snapshot in an
adjacent workspace. `DiskIndexedPgnDatabase` is read-only and never modifies the source `.pgn`.

## Correctness and interoperability

- Legal replay, canonical streaming, and deterministic parallel execution verified on 1M games on
  x86-64 and ARM64, plus 100k regression, dense/messy/Chess960 fixtures, and 10M bounded streaming.
- End-to-end `PVIDX002` payload SHA-256, pinned file-descriptor snapshot isolation, consistent
  pre/post-operation source invalidation, per-chunk tamper seals, and exhaustive ChessDB three-valued
  Boolean + ordered-error parity verified against resident `PgnDatabase`.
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
