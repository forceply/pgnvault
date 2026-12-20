# PgnVault `0.1.0` Release Qualification Receipt (`qualify-pgn-acceleration-and-release`)

- **OpenSpec Authoritative Proposal:** `0e0c2dbc821cede9f2553bad68641620e5adc494` (`openspec/qualify-pgn-acceleration-and-release`)
- **Branch:** `feat/qualify-pgn-acceleration-and-release`
- **Qualified Code SHA:** `85208aad82c2e091577b2becb687703b2499710c` (zero crate source changes after this SHA; this receipt commit updates documentation/checklist only)
- **Proposed Version:** `0.1.0` (pending explicit owner approval; **NOT tagged, NOT published, NOT merged to `main`**)
- **MSRV / Toolchain:** Rust `1.89` (MSRV, Edition 2024; verified on `1.97.1`)
- **Hosted CI Run (4/4 Linux/macOS/Windows):** [`50676047440`](https://github.com/forceply/pgnvault/actions/runs/50676047440) — **PASS**
- **Hosted Paired Benchmark Run (x86-64 + ARM64):** [`50676047518`](https://github.com/forceply/pgnvault/actions/runs/50676047518) — **PASS (24/24 paired 95% CI comparisons passed)**
- **Publication Status:** **READY FOR INDEPENDENT REVIEW & OWNER GO/NO-GO (HOLD pending explicit sign-off)**

---

## 1. Requirement-to-Test Traceability (`N01`–`N12`, `P0`–`P8`, `Q0`–`Q4`)

| Contract | Scope | Primary Implementation | Automated Verification |
|---|---|---|---|
| `N01` / `P0` | Lossless contiguous partition, offset-0 BOM & `%` leading gap, non-leading BOM strict/tolerant, incomplete vs `*` | `pgnvault-core/src/scan.rs`, `fastscan.rs` | `core_end_to_end::p0_*`, `golden_corpus::c01_*`, `normative_freezes::erratum_c4a_*` |
| `N02` / `P1` | Tag extraction in input order, duplicate policies (`LastWins`/`FirstWins`/`ErrorOnDuplicate`) | `pgnvault-core/src/scan.rs` | `core_end_to_end::p1_tags_*` |
| `N03` / `P2` | Seven counters (`records`, `tags`, `san`, `nags`, `comments`, `variations`, `results`) | `pgnvault-core/src/stats.rs` | `core_end_to_end::p2_counters_*` |
| `N04` / `P3` | `LexMode::Raw` vs `Normalized`, symbolic NAG table (`!`-`?!` -> `$1`-`$6`), `;` CRLF, NUL/UTF-8 rules | `pgnvault-core/src/lex.rs`, `nag.rs` | `core_end_to_end::p3_*`, `golden_corpus::c02_*`, `normative_freezes::erratum_c2_*` |
| `N05` / `P4` | Strict Edwards 1994 SAN (`REQ-GC-01`), legal-only EP `Board96`, Standard & Chess960, `[FEN]`/`[SetUp]` | `pgnvault-core/src/san.rs`, `replay.rs` | `core_end_to_end::req_gc_01_*`, `p4_p5_*`, `golden_corpus::g06_*`, `g08_*`, `g12_*`, `normative_freezes::erratum_c3_*`, `erratum_c4d_*` |
| `N06` / `P5` | Nested/sibling RAV stacks and deterministic annotation attachment slots | `pgnvault-core/src/replay.rs` | `core_end_to_end::p4_p5_*`, `golden_corpus::c03_*` |
| `N07` / `P6` | Strictly separated `PassthroughWriter` and `CanonicalWriter` (Chess960, strict SAN error propagation) | `pgnvault-core/src/writer.rs`, `pgnvault-driver/src/serializer.rs` | `core_end_to_end::p6_*`, `release_durability_and_export::step1_*` |
| `N08` / `N09` / `P7` | 8-dimension `ResourceBudget` (`D-1`/`D`/`D+1`), rolling-window `scan_partition_reader`, `visit_pgn_reader`, `flate2` gzip + `ruzstd` zstd with `CompressionLimits`, `CancelToken`, fault injection | `pgnvault-core/src/source.rs`, `stream_visit.rs`, `policy.rs` | `budgets_and_faults::*`, `streaming_harnesses::*`, `core_end_to_end::p7_*`, `release_durability_and_export::step2_real_gzip_zstd_*`, `step2_receipt_retention_eviction_and_bounded_reader` |
| `N10` / `P8` | Deterministic `OneShot` & `Preindexed` parallel execution (1/4/max workers, speculative splits, forced fallback) | `pgnvault-core/src/parallel.rs` | `core_end_to_end::p8_*`, `release_durability_and_export::step2_parallel_splits_*` |
| `N11` / `Q0`–`Q3` | Direct `ChessDB` driver (`Compact`, `Checkpointed`, `FullSnapshots`), `chessdb-conformance =0.5.0`, metadata/ECO index, borrowed views, opening & prepared opening explorer | `pgnvault-driver/src/lib.rs`, `record_map.rs` | `driver_conformance::*` (20 tests including `check_read`, `check_opening`, `check_prepared_opening`, `check_annotation_query`) |
| `Q4` | Lossless snapshot exports, file-backed atomic durable commits (`manifest.v1` + `gen-<G>.pgn` + `write.lock`), persisted idempotency, crash/disk-full/concurrency/isolation, read-only memory handles | `pgnvault-driver/src/storage.rs`, `serializer.rs`, `lib.rs` | `driver_conformance::*`, `release_durability_and_export::*` (7 tests) |
| `N12` | Dependency guards, zero duplicate nominal identities, zero copyleft, bundled notices, paired x86-64/ARM64 matrix | `crates/pgnvault-testkit/tests/dependency_guards.rs`, `.github/workflows/qualify-paired-bench.yml`, `scripts/qualify_paired_bench.sh` | `dependency_guards::*` (6 tests) + hosted runs `50676047440` & `50676047518` |

---

## 2. Cross-Platform CI & Local Verification Summary (`85208aad82c2e091577b2becb687703b2499710c`)

- **Hosted `Native PGN core & driver CI` (Run `50676047440`):**
  - `Rust (ubuntu-latest)`: **PASS** (`40s`)
  - `Rust (macos-latest)`: **PASS** (`1m2s`)
  - `Rust (windows-latest)`: **PASS** (`1m13s` — verifies `std::fs::File::lock()`, atomic `manifest.v1` replacement, crash-fault recovery, and LF notice verification on Windows)
  - `Release tests & bench build (ubuntu-latest)`: **PASS** (`57s`)
- **Local `aiserver` (`x86_64`, as `debian`):**
  - `cargo +1.97.1 fmt --all -- --check`: **PASS**
  - `cargo +1.97.1 clippy --workspace --all-targets --all-features -- -D warnings`: **PASS**
  - `RUSTDOCFLAGS='-D warnings' cargo +1.97.1 doc --no-deps --workspace --all-features`: **PASS**
  - `cargo +1.97.1 test --workspace --all-features`: **PASS (65/65 tests, 0 failed)**
  - `cargo +1.97.1 tree -d --workspace --all-features`: **PASS (0 duplicate crate versions)**
  - `cargo +1.88.0 check --workspace`: Confirmed MSRV enforcement rejects `< 1.89` cleanly.

---

## 3. Step 3 Downstream & Integration Qualification (Non-Migrating)

Executed in isolated `/tmp/pgnvault-step3-qual` against approved CC0 + original synthetic corpora (no private or restricted data):

1. **Check 1 — Byte-Exact Passthrough (`PassthroughWriter` & `PgnDatabase::export_passthrough_for_snapshot`):**
   - `special-120.pgn` (120 games, 133,052 B): **PASS (`exact=true`)** — scan `0.15 ms`, ingest `1.42 ms`, passthrough `0.05 ms`
   - `rust-realistic-10000.pgn` (10,000 games, 9,790,656 B): **PASS (`exact=true`)** — scan `8.33 ms`, ingest `87.78 ms`, passthrough `3.44 ms`
   - `realistic-25000.pgn` (25,000 games, 24,726,594 B): **PASS (`exact=true`)** — scan `17.89 ms`, ingest `211.05 ms`, passthrough `6.01 ms`
2. **Check 2 — Canonical Semantic Round-Trip vs. Independent Oracle (`pgn-reader =0.29.2` + `shakmaty =0.30.3`):**
   - `special-120.pgn`: **PASS** — 120 games, **0 semantic divergences**, `2.25 ms`
   - `rust-realistic-10000.pgn`: **PASS** — 10,000 games, **0 semantic divergences**, `512.08 ms`
   - `realistic-25000.pgn`: **PASS** — 25,000 games, **0 semantic divergences**, `1,244.34 ms`
3. **Check 3 — PgnVault Scheduling Parity (`realistic-25000.pgn`, 4 real splits, + faulted forced-fallback corpus):**
   - Bit-identical `StatsCounters`, `ReplayedRecord`s, and `CoverageReport` across sequential, `OneShot`, and `Preindexed` at `1`, `4`, and `8` workers, plus `exact_parity=true` on forced fallback (fake `[Event]` inside brace comments + incomplete records, 312 games, 2 incomplete).
   - Cold vs. warm separation (`realistic-25000.pgn`, index build `17.57 ms`):
     - Stats: sequential `38.89 ms` | OneShot cold 4w `14.46 ms`, 8w `7.40 ms` | Preindexed warm 8w `10.40 ms` (cold `27.97 ms`)
     - Replay: sequential `758.14 ms` | OneShot cold 4w `206.45 ms`, 8w `191.85 ms` | Preindexed warm 8w `179.15 ms` (cold `196.72 ms`)
4. **Check 4 — CBVault ChessBase Exporter Worker Parity (`cbvault 0.6.0` `bf1f852`):**
   - `cargo test -p cbvault --test parallel_export`: **PASS (3/3)**
   - `classic.cbh` & `modern.2cbh`: **PASS** (`byte_identical=true` across 1/2/4/8 workers; independently reparsed by `pgnvault-driver` and `pgn-reader/shakmaty`).
5. **Equal-Work CBVault PGN Split Comparison (`realistic-25000.pgn`, 6 interleaved rounds, `os.wait4`):**
   - `cbvault::pgn::split_game_ranges` (`bf1f852`): 25,000 games, `47.20 ms` wall (`38.87 ms` int, `0.047 s` CPU, `26.4 MiB` RSS)
   - `pgnvault-core::scan_partition`: 25,000 games, `23.01 ms` wall (`13.69 ms` int, `0.023 s` CPU, `27.3 MiB` RSS) — **2.05× wall / 2.84× internal faster** at equivalent RSS.
6. **BlindBase & PlyBridge Non-Migrating Smoke Paths:**
   - BlindBase accessible repertoire fixture: **PASS** (byte-exact passthrough + 0 independent semantic divergences).
   - PlyBridge (`plybridge-conversion --test roundtrip` on `plybyte 0.3.0`): **PASS (11/11)**; `fixtures/annotated.pgn` passes PgnVault passthrough + canonical round-trip (0 independent semantic divergences).
   - **Documented API / Version Gaps (no consumer migration performed):**
     - `cbvault` `main` (`0.6.0`, `bf1f852`) pins `gigachess =0.5.1` / `chessdb =0.4.0` and is read-only for ChessBase files (`docs/future-write-support.md`); `origin/release/cbvault-0.7.0` (`39bddee`) aligns to `gigachess =0.6.0` / `chessdb =0.5.0`. Because CBVault has no native ChessBase write/ingest path, equal-work CBVault comparison covers `cbvault::pgn::split_game_ranges` vs `pgnvault-core::scan_partition`, while ChessBase export parity is verified separately (Check 4).
     - `plybridge` pins `plybyte 0.3.0` (`gigachess =0.4.1`, `chessdb =0.2.0`), accepts `--` null moves and distinguishes `before`-move comments by move-number placement, whereas PgnVault enforces strict Edwards 1994 SAN and explicitly rejects programmatic `annotation.before` on write (`Error::Unsupported`).

---

## 4. Packaging, Provenance & Tarball Verification

- **Crates.io Namespace Availability (checked 2026-12-20):** `pgnvault` (`HTTP 404`), `pgnvault-core` (`HTTP 404`), `pgnvault-driver` (`HTTP 404`) — all available.
- **License & Notice Audit:** Zero copyleft licenses across workspace (`guard_zero_copyleft_licenses_across_workspace`). `LICENSE`, `THIRD_PARTY_NOTICES.md`, `licenses/UltraChess-MIT.txt`, and `licenses/ChessDB-NOTICE.txt` are bundled with LF line endings and byte-verified inside all publishable crates (`guard_publishable_crates_bundle_exact_license_and_notices`).
- **Clean Tarball Checksums (`cargo +1.97.1 package --workspace --exclude pgnvault-testkit --locked` on `85208aa`):**
  - `pgnvault-core-0.1.0.crate` (`70,484 B`): `c181ad7713a0afbfe277d4b030a263fb64b2e10dfdc6a79a65e33b581488b75e`
  - `pgnvault-driver-0.1.0.crate` (`40,867 B`): `e5b9969bf19249b48aedfc80a1873bbdb0e88ffe372eecb768b5aa94ce3b9e6a`
  - `pgnvault-0.1.0.crate` (`8,139 B`): `832b36ead0d8111a7dd1b2b533f3f6e5079fed65bc8400fe1aa9eae98b2cbaff`
  - `pgnvault-testkit` remains `publish = false`.
- **Clean External Consumer Builds from Unpacked Tarballs:**
  - `consumer-core` (`pgnvault-core = "=0.1.0"`): **PASS** (`0` duplicate crate versions)
  - `consumer-facade` (`pgnvault = { version = "=0.1.0", features = ["driver"] }`): **PASS** (`0` duplicate crate versions)

---

## 5. Paired Performance Qualification Matrix (x86-64 & ARM64 — Run `50676047518`)

- **Candidate SHA:** `85208aad82c2e091577b2becb687703b2499710c` (`rustc 1.97.1`, `--release`, `--locked`)
- **Corpus:** Immutable `lichess-100k` (Lichess 2013-01 CC0, `100,000` games, `6,717,385` mainline plies, `76,427,242 B`, SHA-256 `ff6a03c8e83a3727babc5064979edbee395502b14347f37922e97dbf62f42e3a`, FNV-1a ply-count fingerprint `14859471912084667124`)
- **Protocol:** 6 paired interleaved rounds per runner with GNU `/usr/bin/time` (`%U %S %M`), exact parity asserted on every run (`games == 100,000`, `errors == 0`, `plies == 6,717,385`, `fingerprint == 14859471912084667124`).
- **Pinned Comparators (ephemeral `$RUNNER_TEMP` black-box CLIs, deleted on exit):**
  - `pgn-reader =0.29.2` + `shakmaty =0.30.3` (GPL-3.0, Rust `1.97.1 --release`)
  - `Disservin/chess-library` `e6ef6b7a54a38534864f4cdafe8354162cd3e23e` (MIT, C++20 `g++ -O3 -DNDEBUG`)
  - `winapiadmin/pgnparser` `75edbbe048bd99c2fc2609dc4a7e60a0a3985779` (AGPL-3.0, C++ Release mmap 7-counter CLI; `stats` cell only; other cells N/A)

### 5.1 Primary Throughput, CPU & Peak RSS (`lichess-100k`, 6-round medians)

| Group | Candidate | x86-64 Wall | x86-64 Int | x86-64 CPU | x86-64 RSS | ARM64 Wall | ARM64 Int | ARM64 CPU | ARM64 RSS |
|---|---|---:|---:|---:|---:|---:|---:|---:|---:|
| `skip` | `pgn-reader (file)` | 47.0 ms | 44.5 ms | 0.040 s | 2.4 MiB | 49.8 ms | 47.8 ms | 0.040 s | 1.8 MiB |
| `skip` | `pgn-reader (resident)` | 89.2 ms | 39.8 ms | 0.080 s | 75.2 MiB | 78.4 ms | 41.2 ms | 0.070 s | 74.8 MiB |
| `skip` | **`pgnvault-core (P0 file)`** | **41.2 ms** | **38.8 ms** | **0.030 s** | **2.9 MiB** | **40.1 ms** | **38.0 ms** | **0.030 s** | **2.3 MiB** |
| `skip` | **`pgnvault-core (P0 resident)`** | **80.6 ms** | **31.0 ms** | **0.070 s** | **75.6 MiB** | **62.0 ms** | **27.1 ms** | **0.050 s** | **75.0 MiB** |
| `stats` | `winapi/pgnparser (C++ mmap)` | 166.7 ms | 157.6 ms | 0.150 s | 76.3 MiB | 120.8 ms | 112.8 ms | 0.110 s | 75.8 MiB |
| `stats` | `pgn-reader (file)` | 178.9 ms | 176.5 ms | 0.170 s | 2.4 MiB | 161.8 ms | 159.6 ms | 0.150 s | 1.8 MiB |
| `stats` | `pgn-reader (resident)` | 219.8 ms | 170.1 ms | 0.210 s | 75.3 MiB | 190.2 ms | 154.2 ms | 0.180 s | 74.7 MiB |
| `stats` | **`pgnvault-core (P2 file)`** | **124.8 ms** | **122.2 ms** | **0.110 s** | **2.9 MiB** | **105.4 ms** | **103.1 ms** | **0.090 s** | **2.2 MiB** |
| `stats` | **`pgnvault-core (P2 resident)`** | 170.6 ms | **121.9 ms** | 0.160 s | 75.7 MiB | 130.7 ms | **94.2 ms** | 0.120 s | 75.1 MiB |
| `stats` | **`pgnvault-core (P8 par 4w)`** | **89.3 ms** | **39.7 ms** | 0.190 s | 76.0 MiB | **58.9 ms** | **24.1 ms** | 0.120 s | 75.2 MiB |
| `lexical` | `pgn-reader (resident)` | 219.2 ms | 170.9 ms | 0.210 s | 75.2 MiB | 208.0 ms | 173.8 ms | 0.200 s | 74.7 MiB |
| `lexical` | `disservin (C++20)` | 618.1 ms | 398.6 ms | 0.605 s | 125.3 MiB | 470.5 ms | 240.4 ms | 0.460 s | 124.0 MiB |
| `lexical` | **`pgnvault-core (P3 file)`** | **102.1 ms** | **99.6 ms** | **0.090 s** | **2.9 MiB** | **90.0 ms** | **87.8 ms** | **0.075 s** | **2.3 MiB** |
| `lexical` | **`pgnvault-core (P3 res)`** | **152.6 ms** | **102.5 ms** | **0.140 s** | **75.6 MiB** | **113.5 ms** | **78.8 ms** | **0.100 s** | **75.1 MiB** |
| `legal` | `pgn-reader+shakmaty (file)` | 649.8 ms | 647.4 ms | 0.635 s | 3.0 MiB | 495.2 ms | 493.0 ms | 0.485 s | 2.5 MiB |
| `legal` | `pgn-reader+shakmaty (resident)` | 682.0 ms | 632.1 ms | 0.670 s | 75.8 MiB | 518.4 ms | 482.2 ms | 0.510 s | 75.3 MiB |
| `legal` | `disservin (C++20)` | 1,081.7 ms | 865.2 ms | 1.070 s | 125.3 MiB | 834.1 ms | 605.0 ms | 0.830 s | 124.0 MiB |
| `legal` | **`pgnvault-core (P4 file 1w)`** | **447.2 ms** | **444.6 ms** | **0.430 s** | **4.2 MiB** | **337.1 ms** | **334.7 ms** | **0.330 s** | **3.5 MiB** |
| `legal` | **`pgnvault-core (P4 res 1w)`** | **493.1 ms** | **442.4 ms** | **0.480 s** | **76.9 MiB** | **355.9 ms** | **319.4 ms** | **0.340 s** | **76.2 MiB** |
| `legal` | **`pgnvault-core (P8 stream par 4w)`** | **207.6 ms** | **158.5 ms** | 0.660 s | 77.7 MiB | **118.1 ms** | **82.9 ms** | 0.350 s | 76.7 MiB |
| `legal`* | `pgnvault-core (compact B96 1w)` | 1,433.3 ms | 1,288.3 ms | 1.425 s | 334.5 MiB | 1,025.1 ms | 927.9 ms | 1.010 s | 332.6 MiB |
| `legal`* | `pgnvault-core (compact B96 par 4w)` | 688.5 ms | 539.0 ms | 2.150 s | 338.6 MiB | 391.3 ms | 284.4 ms | 1.145 s | 336.6 MiB |

*\*Owning `ReplayedRecord` materialization (`compact B96`) produces owned `moves2` arrays, tags, variations, annotations, and canonical `Board96` outputs—distinct from streaming callback visitors and therefore reported separately, never ranked against visitor-only callbacks.*

### 5.2 Paired 95% Confidence Interval Gate (`ratio >= 1.05` and `CI95_low > 1.00`)

| Group | PgnVault vs. Comparator | Metric | x86-64 Ratio [95% CI] | ARM64 Ratio [95% CI] | Gate |
|---|---|---|---|---|---|
| `skip` | `P0 file` vs `pgn-reader (file)` | `wall_ns` | **1.159×** `[1.108× .. 1.211×]` | **1.286×** `[1.177× .. 1.405×]` | **PASS** |
| `skip` | `P0 resident` vs `pgn-reader (resident)` | `internal_ns` | **1.286×** `[1.278× .. 1.294×]` | **1.531×** `[1.501× .. 1.562×]` | **PASS** |
| `stats` | `P2 file` vs `pgn-reader (file)` | `wall_ns` | **1.435×** `[1.430× .. 1.440×]` | **1.537×** `[1.533× .. 1.540×]` | **PASS** |
| `stats` | `P2 resident` vs `pgn-reader (resident)` | `internal_ns` | **1.398×** `[1.389× .. 1.407×]` | **1.639×** `[1.631× .. 1.647×]` | **PASS** |
| `stats` | `P2 resident` vs `winapi/pgnparser (C++ mmap)` | `internal_ns` | **1.297×** `[1.280× .. 1.314×]` | **1.196×** `[1.191× .. 1.200×]` | **PASS** |
| `stats` | `P8 par (4w)` vs `winapi/pgnparser (C++ mmap)` | `wall_ns` | **1.870×** `[1.833× .. 1.907×]` | **2.047×** `[2.014× .. 2.081×]` | **PASS** |
| `lexical` | `P3 res` vs `pgn-reader (resident)` | `internal_ns` | **1.786×** `[1.581× .. 2.019×]` | **2.208×** `[2.200× .. 2.216×]` | **PASS** |
| `lexical` | `P3 res` vs `disservin (C++20)` | `internal_ns` | **3.881×** `[3.867× .. 3.896×]` | **3.046×** `[3.034× .. 3.059×]` | **PASS** |
| `legal` | `P4 file 1w` vs `pgn-reader+shakmaty (file)` | `wall_ns` | **1.456×** `[1.390× .. 1.525×]` | **1.471×** `[1.461× .. 1.481×]` | **PASS** |
| `legal` | `P4 res 1w` vs `pgn-reader+shakmaty (resident)` | `internal_ns` | **1.429×** `[1.407× .. 1.452×]` | **1.511×** `[1.502× .. 1.520×]` | **PASS** |
| `legal` | `P4 res 1w` vs `disservin (C++20)` | `internal_ns` | **1.947×** `[1.926× .. 1.969×]` | **1.903×** `[1.872× .. 1.936×]` | **PASS** |
| `legal` | `P8 stream par (4w)` vs `pgn-reader+shakmaty (res)` | `wall_ns` | **3.255×** `[3.186× .. 3.324×]` | **4.398×** `[4.319× .. 4.479×]` | **PASS** |

### 5.3 Export, Compression & Durability Budget Cells (Run `50676047518`)

| Budget Cell | Corpus | x86-64 Wall / Int / RSS | ARM64 Wall / Int / RSS | Notes |
|---|---|---|---|---|
| `passthrough-100k` | 100k games (`76.43 MB`) | `137.17 ms` / `42.83 ms` / `153.4 MiB` | `114.90 ms` / `27.29 ms` / `152.6 MiB` | Byte-exact `76,427,242 B`, `errors=0` |
| `canonical-10k` | 10k games (`7.56 MB`) | `521.76 ms` / `367.25 ms` / `147.9 MiB` | `409.19 ms` / `306.20 ms` / `147.2 MiB` | Edwards 1994 canonical rewrite, `errors=0` |
| `gzip-10k` | 10k games (`3.09 MB` gz -> `7.56 MB`) | `113.56 ms` / `47.66 ms` / `14.1 MiB` | `83.08 ms` / `34.63 ms` / `13.3 MiB` | `flate2` `rust_backend`, verified CRC32/ISIZE |
| `zstd-10k` | 10k games (`2.85 MB` zst -> `7.56 MB`) | `174.76 ms` / `47.53 ms` / `15.7 MiB` | `139.55 ms` / `36.21 ms` / `15.2 MiB` | `ruzstd`, verified xxHash64 checksum |
| `durable-10k` | 10k games + 1 durable insert | `549.80 ms` / `170.92 ms` commit (`160.45 ms` reopen) / `271.0 MiB` | `392.94 ms` / `126.30 ms` commit (`111.38 ms` reopen) / `270.5 MiB` | `7,610,563 B` workspace vs `7,561,132 B` source (**1.0065× write amp**, original PGN untouched) |

### 5.4 Local Query & Snapshot Policy Benchmarks (`aiserver` x86-64, 8 CPUs)
- `snapshot_policy_bench` (2,000 games, 5 rounds):
  - `compact`: `VmHWM 15.0 MiB`, `Q0 233.8 µs`, `Q3_sel p50/p95 27.6 / 28.4 µs`, passthrough `0.14 ms`, canonical `21.79 ms`
  - `checkpointed (stride 16)`: `VmHWM 17.8 MiB`, `Q0 228.6 µs`, `Q3_sel p50/p95 27.3 / 28.3 µs`, passthrough `0.03 ms`, canonical `21.32 ms`
  - `full_snapshots`: `VmHWM 20.3 MiB` (`21,334` anchors), `Q0 231.8 µs`, `Q3_sel p50/p95 27.3 / 38.9 µs`, passthrough `0.03 ms`, canonical `21.83 ms`
- `throughput_bench` (4,000 games, 1.29 MiB, 99,334 mainline plies, 7 rounds):
  - `P0` `1.010 ms` (`1,273.78 MiB/s`), `P2` `2.073 ms` (`620.27 MiB/s`), `P8 stats 8w` `0.681 ms` (`1,888.77 MiB/s`, `3.05×`), `P8 replay 8w Preindexed` `13.437 ms` (`4.12×`), `Q0` `0.065 ms`, `Q3 prepared opening` `0.054 ms`.

### 5.5 Mandatory Disclosures, Nuances & Exclusions
1. **Whole-process wall time (`P2 resident` vs `winapi/pgnparser` mmap):** While `P2 resident` beats `winapi/pgnparser` on internal parse time (`1.297×` x86-64, `1.196×` ARM64), whole-process wall time for `P2 resident` (`170.6 ms` x86-64 / `130.7 ms` ARM64) is slightly higher than `winapi` (`166.7 ms` / `120.8 ms`) because `P2 resident` uses `fs::read` (allocating + copying 76.4 MB) whereas `winapi` uses `mmap`. Using `P2 file` streaming (`124.8 ms` / `105.4 ms`, `2.9 MiB` / `2.2 MiB` RSS) beats `winapi` on **both** wall time (`1.34×` / `1.15×`) and peak RSS (~26–34× lower).
2. **Streaming RSS delta (`P0`/`P2`/`P4 file` vs `pgn-reader` file):** `pgnvault-core` file streaming stays tightly bounded (`2.2–4.2 MiB` peak RSS on a 76.4 MB file), `~0.5–1.2 MiB` above `pgn-reader` (`1.8–3.0 MiB`) due to `64 KiB` streaming buffers and `gigachess` lookup tables.
3. **Owning materialization (`compact B96`) vs. streaming visitors:** Full owning `replay_pgn` (`compact B96`) uses `~333–339 MiB` RSS and `928–1,288 ms` single-thread (`284–539 ms` 4w) to retain all 100k owned game structures; it is never compared against zero-alloc streaming visitors.
4. **Excluded / Non-Equivalent Rows:** `winapiadmin/pgnparser` is excluded from `skip`/`lexical`/`legal` (7-counter stats CLI only); `Disservin/chess-library` is excluded from `skip`/`stats` (visitor lexical/legal only); `≥1M` and `≥10M` scale/resource runs and restricted commercial corpora remain outside this public CI run (opt-in `restricted-lab-bench.yml` lane).

---

## 6. Remaining Blockers & Owner Sign-Off Gates

1. **Independent Reviewer Sign-Off (Mandatory before release):** Independent reviewer must inspect and sign off on correctness, clean-room provenance, performance claim wording, and tarball artifact checksums for the immutable candidate SHA.
2. **Owner Approval (Mandatory before release actions):** Explicit owner sign-off is required before:
   - Approving version `0.1.0` and the bounded performance claim wording below,
   - Merging `feat/qualify-pgn-acceleration-and-release` to `main`,
   - Creating any release tag or publishing `pgnvault-core`, `pgnvault-driver`, and `pgnvault` to `crates.io`,
   - Migrating any downstream consumer (`cbvault`, `blind-base`, `plybridge`).

## 7. Proposed Bounded Release Wording (Draft for Owner Approval)

> **PgnVault `0.1.0`** is a pure-Rust (`#![forbid(unsafe_code)]`), MIT-licensed PGN processing library (`pgnvault-core`) and direct `ChessDB` driver (`pgnvault-driver`) built over `gigachess =0.6.0` and `chessdb =0.5.0`, with lossless snapshot-aware passthrough/canonical export, file-backed atomic durable commits, bounded streaming, and pure-Rust gzip (`flate2`/`miniz_oxide`) and zstd (`ruzstd`) codecs.
>
> On the immutable `lichess-100k` corpus (`100,000` games, `6,717,385` plies, `76.43 MB`, 6 paired interleaved rounds, verified 2026-12-20 on GitHub Actions `ubuntu-latest` x86-64 and `ubuntu-24.04-arm` ARM64, Rust `1.97.1`), `pgnvault-core` meets exact parity (`0` errors, identical ply-count fingerprint) and beats `pgn-reader =0.29.2` + `shakmaty =0.30.3` and `Disservin/chess-library` (`e6ef6b7`) across all tested single-thread and parallel streaming skip (`P0`, `1.16–1.53×`), 7-counter stats (`P2`/`P8`, `1.40–1.64×` vs `pgn-reader`; `1.20–1.30×` internal / `1.87–2.05×` parallel wall vs `winapiadmin/pgnparser` `75edbbe`), lexical (`P3`, `1.79–3.88×`), and strict-SAN legal replay (`P4`/`P8`, `1.43–1.95×` 1-thread; `3.26–4.40×` 4-thread parallel) workloads with `2.2–4.2 MiB` file-streaming peak RSS. No universal "fastest PGN library" claim is made outside these measured workloads, platforms, and pinned comparators.
