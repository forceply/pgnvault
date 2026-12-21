# PgnVault `0.1.0` Release Qualification Receipt (`qualify-pgn-acceleration-and-release`)

- **OpenSpec Authoritative Proposal:** `0e0c2dbc821cede9f2553bad68641620e5adc494` (`openspec/qualify-pgn-acceleration-and-release`)
- **Branch:** `feat/qualify-pgn-acceleration-and-release`
- **Proposed Version:** `0.1.0` (pending explicit owner approval; **NOT tagged, NOT published, NOT merged to `main`**)
- **MSRV / Toolchain:** Rust `1.89` (MSRV, Edition 2024; verified on `1.97.1` and unpacked consumer builds on `1.89.0`)
- **Publication Status:** **HOLD — Post-review code/packaging fixes implemented; awaiting hosted CI, independent re-review, and explicit owner governance decisions (Section 6).**

---

## 0. Independent Review Defect Remediation Ledger (Post-`44f5e99`)

All six must-fix defect groups raised in the independent release review of `44f5e99` have been fixed and covered by automated regression tests:

1. **Cross-process open vs. in-flight commit race (`storage.rs`, `lib.rs`):** `PgnDatabase::open_with_workspace_config` now acquires a shared OS lock (`File::lock_shared()` on `<workspace>/write.lock`) around manifest + active PGN loading, and `load_manifest_if_present()` never deletes files. Orphan/stale-generation sweeping (`sweep_orphans`) runs strictly while holding the exclusive `WriteLockGuard`. Covered by `review_regression_concurrent_open_during_in_flight_commit_never_sweeps_pending_pgn`.
2. **Windows `manifest.v1.bak` replace crash window (`storage.rs`):** `load_manifest_if_present()` now recovers from `manifest.v1.bak` when `manifest.v1` is absent (failing closed with `Error::Corrupt` if `.bak` is invalid, never reverting to generation 1 or deleting `gen-2.pgn`), and exclusive commits sweep stale `manifest.v1.bak` once `manifest.v1` is published. Covered by `review_regression_windows_manifest_bak_crash_recovers_generation_and_fails_closed_on_corrupt`.
3. **Single-member gzip silent truncation (`pgnvault-core/src/source.rs`):** Switched `CertifiedGzipReader` to `flate2::bufread::{GzDecoder, MultiGzDecoder}` over `BufReader`; when `allow_multi_member == false`, EOF probes `fill_buf()` and rejects any trailing gzip member or trailing garbage bytes with `decoder_verified = false` and `DiagnosticKind::DecoderTruncatedOrCorrupt`. Covered by `review_regression_single_member_gzip_rejects_trailing_member_and_trailing_garbage` (400+400-game two-member stream + trailing garbage).
4. **Edit/reopen semantic drift & reserved-tag policy (`record_map.rs`, `serializer.rs`):**
   - STR `"?"` sentinel maps to `None` on parse and `None` serializes as `"?"`; literal `Some("?")` or empty STR text is rejected on write so sparse headers stay `None` across edits and reopen.
   - `Score::BothLost` (`0-0`) is explicitly rejected with `Error::Unsupported` rather than emitting mismatched `[Result "0-0"]` with `*`.
   - Reserved tag `PgnVaultRecordKind` accepts `Game` / `Analysis` and rejects unknown values with `Error::Invalid` instead of dropping them silently.
   - Covered by `review_regression_sparse_tags_both_lost_and_reserved_record_kind_policy`.
5. **Passthrough splice contract & diagnostic span parity (`lib.rs`, `stats.rs`):**
   - Preserves file-owned `leading_gap` (offset-0 BOM + pre-record `%` escape lines) whenever at least one active record exists, even after replacing/deleting game 0 and across reopen + subsequent generations.
   - Fixed `stats.rs` `IncompleteRecord` diagnostic spans to trim trailing whitespace identically to `scan.rs`, achieving full `CoverageReport` equality across sequential, `OneShot`, `Preindexed`, and forced-fallback modes.
   - Covered by `review_regression_passthrough_splice_preserves_bom_and_percent_across_generations` and `scheduling-full-report`.
6. **Packaging notices, README links & independent verifiers:**
   - Replaced `crates/pgnvault-core/THIRD_PARTY_NOTICES.md` with a core-scoped notice file (removing the broken link to omitted `ChessDB-NOTICE.txt`) and enforced this in `dependency_guards::guard_publishable_crates_bundle_exact_license_and_notices`.
   - Removed broken relative receipt links and unqualified "crash-safe" / "exact parity" / "fastest" wording from `README.md` and `CHANGELOG.md`.
   - Upgraded Step 3 independent canonical verification to a full tree-structured AST + annotation attachment verifier (`0` divergences across 35,120 games) and verified CBVault multi-worker parity on a 1,024-game, 32-batch annotated ChessBase fixture.

---

## 1. Requirement-to-Test Traceability (`N01`–`N12`, `P0`–`P8`, `Q0`–`Q4`)

| Contract | Scope | Primary Implementation | Automated Verification |
|---|---|---|---|
| `N01` / `P0` | Lossless contiguous partition, offset-0 BOM & `%` leading gap, non-leading BOM strict/tolerant, incomplete vs `*` | `pgnvault-core/src/scan.rs`, `fastscan.rs` | `core_end_to_end::p0_*`, `golden_corpus::c01_*`, `normative_freezes::erratum_c4a_*` |
| `N02` / `P1` | Tag extraction in input order, duplicate policies (`LastWins`/`FirstWins`/`ErrorOnDuplicate`) | `pgnvault-core/src/scan.rs` | `core_end_to_end::p1_tags_*`, `release_durability_and_export::review_regression_passthrough_splice_*` |
| `N03` / `P2` | Seven counters (`records`, `tags`, `san`, `nags`, `comments`, `variations`, `results`) + exact `IncompleteRecord` span parity | `pgnvault-core/src/stats.rs` | `core_end_to_end::p2_counters_*`, `scheduling-full-report` |
| `N04` / `P3` | `LexMode::Raw` vs `Normalized`, symbolic NAG table (`!`-`?!` -> `$1`-`$6`), `;` CRLF, NUL/UTF-8 rules | `pgnvault-core/src/lex.rs`, `nag.rs` | `core_end_to_end::p3_*`, `golden_corpus::c02_*`, `normative_freezes::erratum_c2_*` |
| `N05` / `P4` | Strict Edwards 1994 SAN (`REQ-GC-01`), legal-only EP `Board96`, Standard & Chess960, `[FEN]`/`[SetUp]` | `pgnvault-core/src/san.rs`, `replay.rs` | `core_end_to_end::req_gc_01_*`, `p4_p5_*`, `golden_corpus::g06_*`, `g08_*`, `g12_*`, `normative_freezes::erratum_c3_*`, `erratum_c4d_*` |
| `N06` / `P5` | Nested/sibling RAV stacks and deterministic annotation attachment slots | `pgnvault-core/src/replay.rs` | `core_end_to_end::p4_p5_*`, `golden_corpus::c03_*` |
| `N07` / `P6` | Strictly separated `PassthroughWriter` and `CanonicalWriter` (Chess960, strict SAN error propagation) | `pgnvault-core/src/writer.rs`, `pgnvault-driver/src/serializer.rs` | `core_end_to_end::p6_*`, `release_durability_and_export::step1_*`, `review_regression_*` |
| `N08` / `N09` / `P7` | 8-dimension `ResourceBudget` (`D-1`/`D`/`D+1`), rolling-window `scan_partition_reader`, `visit_pgn_reader`, `flate2` gzip (incl. single-member trailing-byte rejection) + `ruzstd` zstd with `CompressionLimits`, `CancelToken`, fault injection | `pgnvault-core/src/source.rs`, `stream_visit.rs`, `policy.rs` | `budgets_and_faults::*`, `streaming_harnesses::*`, `core_end_to_end::p7_*`, `release_durability_and_export::step2_real_gzip_zstd_*`, `review_regression_single_member_gzip_*` |
| `N10` / `P8` | Deterministic `OneShot` & `Preindexed` parallel execution (1/4/max workers, speculative splits, forced fallback, full `CoverageReport` equality) | `pgnvault-core/src/parallel.rs` | `core_end_to_end::p8_*`, `release_durability_and_export::step2_parallel_splits_*`, `scheduling-full-report` |
| `N11` / `Q0`–`Q3` | Direct `ChessDB` driver (`Compact`, `Checkpointed`, `FullSnapshots`), `chessdb-conformance =0.5.0`, metadata/ECO index, borrowed views, opening & prepared opening explorer | `pgnvault-driver/src/lib.rs`, `record_map.rs` | `driver_conformance::*` (20 tests) |
| `Q4` | Lossless snapshot exports, lock-coordinated file-backed durable commits (`manifest.v1` + `manifest.v1.bak` recovery + `gen-<G>.pgn` + shared/exclusive `write.lock`), persisted idempotency, crash/disk-full/concurrency/isolation, read-only memory handles | `pgnvault-driver/src/storage.rs`, `serializer.rs`, `lib.rs` | `driver_conformance::*`, `release_durability_and_export::*` (12 tests) |
| `N12` | Dependency guards, zero duplicate nominal identities, zero copyleft, crate-scoped notices, paired x86-64/ARM64 matrix | `crates/pgnvault-testkit/tests/dependency_guards.rs`, `.github/workflows/qualify-paired-bench.yml`, `scripts/qualify_paired_bench.sh` | `dependency_guards::*` (6 tests) + hosted CI |

---

## 2. Local Verification Summary (Post-Review Fix Revision, `aiserver` x86-64 as `debian`)

- `cargo +1.97.1 fmt --all -- --check`: **PASS**
- `cargo +1.97.1 clippy --workspace --all-targets --all-features -- -D warnings`: **PASS**
- `RUSTDOCFLAGS='-D warnings' cargo +1.97.1 doc --no-deps --workspace --all-features`: **PASS**
- `cargo +1.97.1 test --workspace --all-features --locked`: **PASS (70/70 tests, 0 failed)**
- `cargo +1.97.1 tree -d --workspace --all-features`: **PASS (0 duplicate crate versions)**

---

## 3. Downstream & Parity Qualification (Upgraded Post-Review, Non-Migrating)

Executed in isolated `/tmp/pgnvault-step3-qual-v2` against approved CC0 + original synthetic corpora:

1. **Check 1 — Byte-Exact Passthrough (`PassthroughWriter` & `PgnDatabase::export_passthrough_for_snapshot`):**
   - `special-120.pgn` (120 games, 133,052 B), `rust-realistic-10000.pgn` (10,000 games, 9,790,656 B), `realistic-25000.pgn` (25,000 games, 24,726,594 B): **PASS (`exact=true`)**.
2. **Check 2 — Tree-Structured Canonical Semantic Round-Trip vs. Independent Oracle (`pgn-reader =0.29.2` + `shakmaty =0.30.3`):**
   - Compares full recursive `TreeLine` / `TreeNode` topology (tags, FEN, ordered UCI moves, ordered nested `alternatives`, per-node NAGs, initial & per-node comments, outcomes)—not flattened lists:
     - `special-120.pgn` (120 games): **PASS**, `tree_and_attachment_divergences=0` (`2.28 ms`)
     - `rust-realistic-10000.pgn` (10,000 games): **PASS**, `tree_and_attachment_divergences=0` (`492.50 ms`)
     - `realistic-25000.pgn` (25,000 games): **PASS**, `tree_and_attachment_divergences=0` (`1,252.90 ms`)
3. **Check 3 — PgnVault Scheduling Parity with Full `CoverageReport` Equality (`realistic-25000.pgn` + faulted fallback corpus):**
   - `scheduling-full-report`: **PASS** — `StatsCounters`, `ReplayedRecord`s, AND complete `CoverageReport` (including exact diagnostic spans and record IDs) are bit-identical across sequential, `OneShot`, `Preindexed` (`1`/`4`/`8` workers), and forced-fallback modes.
4. **Check 4 — Multi-Game CBVault ChessBase Exporter Worker Parity (`cbvault 0.6.0` `bf1f852`):**
   - 1,024-game annotated ChessBase fixture across 32 batches (`batch_size=32`, 1/2/4/8 workers): **PASS** (`227,328 B`, `byte_identical=true` across 1/2/4/8 workers; reparsed cleanly by both `pgnvault-driver` and independent `TreeVisitor`).
   - `cargo test -p cbvault --test parallel_export`: **PASS (3/3)**.
5. **CBVault PGN Split Comparison (`realistic-25000.pgn`, 6 interleaved rounds, `os.wait4`):**
   - `cbvault::pgn::split_game_ranges` (`bf1f852`): 25,000 games, `47.20 ms` wall (`38.87 ms` int, `0.047 s` CPU, `26.4 MiB` RSS) vs `pgnvault-core::scan_partition`: 25,000 games, `23.01 ms` wall (`13.69 ms` int, `0.023 s` CPU, `27.3 MiB` RSS). Note: checks game-count split parity only, not full CBVault database ingest/persisted readback (CBVault is read-only for ChessBase files per `docs/future-write-support.md`).
6. **BlindBase & PlyBridge Non-Migrating Smoke Paths:**
   - BlindBase accessible repertoire fixture: **PASS** (passthrough + canonical smoke).
   - PlyBridge (`plybridge-conversion --test roundtrip` on `plybyte 0.3.0`): **PASS (11/11)**; `fixtures/annotated.pgn` passes PgnVault passthrough + canonical smoke.
   - **Pinned API / Version Gaps (no consumer migration performed):** `cbvault` `main` (`0.6.0`) pins `gigachess =0.5.1`/`chessdb =0.4.0` and is read-only for ChessBase files (`origin/release/cbvault-0.7.0` aligns to `gigachess =0.6.0`/`chessdb =0.5.0`); `plybridge` pins `plybyte 0.3.0` (`gigachess =0.4.1`/`chessdb =0.2.0`), supports `--` null moves and move-number-distinguished `before`-move comments (explicitly rejected by PgnVault on write with `Error::Unsupported`).

---

## 4. Packaging & Historical + Current Artifact Checksums

- **Historical Tarball Checksums (`85208aad82c2e091577b2becb687703b2499710c`, superseded by review fixes):**
  - `pgnvault-core-0.1.0.crate`: `c181ad7713a0afbfe277d4b030a263fb64b2e10dfdc6a79a65e33b581488b75e`
  - `pgnvault-driver-0.1.0.crate`: `e5b9969bf19249b48aedfc80a1873bbdb0e88ffe372eecb768b5aa94ce3b9e6a`
  - `pgnvault-0.1.0.crate`: `832b36ead0d8111a7dd1b2b533f3f6e5079fed65bc8400fe1aa9eae98b2cbaff`
- **Historical Tarball Checksums (`44f5e996442a3f639aeb9739ba6300db1bebc0b4`, audited by independent reviewer, superseded by review fixes):**
  - `pgnvault-core-0.1.0.crate`: `58ba8c1204aa367ab33a6788359aaf754476283ac919f21580655d6cac90cadd`
  - `pgnvault-driver-0.1.0.crate`: `50d04931137deb14c64885095966c8d1c066154e662e3afe4bf0e68e0e39a7c8`
  - `pgnvault-0.1.0.crate`: `72ddf20370f63010bacb7d0bd1066cb3a8198ac9c603455d72bf0a11717031c1`
- **Registry Preflight Note:** Publisher token authorization (`cargo publish --dry-run` / `crates.io` ownership) requires owner credentials and has not been run by the agent.

---

## 5. Selected 100k-Game Paired Benchmark Evidence (Historical Run `50676047518` at `85208aa`)

- **Corpus:** Immutable `lichess-100k` (`100,000` games, `6,717,385` mainline plies, `76,427,242 B`, SHA-256 `ff6a03c8e83a3727babc5064979edbee395502b14347f37922e97dbf62f42e3a`, FNV-1a ply-count fingerprint `14859471912084667124`), 6 paired interleaved rounds per runner (`ubuntu-latest` x86-64 4 CPUs; `ubuntu-24.04-arm` aarch64 4 CPUs).
- **Important Methodological Scope:** The benchmark harness verifies game/ply counts and ply-count fingerprint (not full move/position semantic digests across external comparators). `>=1M` and `>=10M` scale tiers, messy/dense-annotation corpora, baseline p95/RSS regression guardrails, and frozen absolute budgets are not yet executed.

### 5.1 Selected 100k Medians (Direct Raw Rounding Verified)

| Group | Candidate | x86-64 Wall | x86-64 Int | x86-64 CPU | x86-64 RSS | ARM64 Wall | ARM64 Int | ARM64 CPU | ARM64 RSS |
|---|---|---:|---:|---:|---:|---:|---:|---:|---:|
| `skip` | `pgn-reader (file)` | 47.0 ms | 44.5 ms | 0.040 s | 2.4 MiB | 49.8 ms | 47.8 ms | 0.040 s | 1.8 MiB |
| `skip` | `pgn-reader (resident)` | 89.2 ms | 39.8 ms | 0.080 s | 75.2 MiB | 78.4 ms | 41.2 ms | 0.070 s | 74.8 MiB |
| `skip` | `pgnvault-core (P0 file)` | 41.2 ms | 38.8 ms | 0.030 s | 2.9 MiB | 40.1 ms | 38.0 ms | 0.030 s | 2.3 MiB |
| `skip` | `pgnvault-core (P0 resident)` | 80.6 ms | 31.0 ms | 0.070 s | 75.6 MiB | 62.0 ms | 27.1 ms | 0.050 s | 75.0 MiB |
| `stats` | `winapi/pgnparser (C++ mmap)` | 166.7 ms | 157.6 ms | 0.150 s | 76.3 MiB | 120.8 ms | 112.8 ms | 0.110 s | 75.8 MiB |
| `stats` | `pgn-reader (file)` | 178.9 ms | 176.5 ms | 0.170 s | 2.4 MiB | 161.8 ms | 159.6 ms | 0.150 s | 1.8 MiB |
| `stats` | `pgn-reader (resident)` | 219.8 ms | 170.1 ms | 0.210 s | 75.3 MiB | 190.2 ms | 154.2 ms | 0.180 s | 74.7 MiB |
| `stats` | `pgnvault-core (P2 file)` | 124.8 ms | 122.2 ms | 0.110 s | 2.9 MiB | 105.4 ms | 103.1 ms | 0.090 s | 2.2 MiB |
| `stats` | `pgnvault-core (P2 resident)` | 170.6 ms | 121.9 ms | 0.160 s | 75.7 MiB | 130.7 ms | 94.2 ms | 0.120 s | 75.1 MiB |
| `stats` | `pgnvault-core (P8 par 4w)` | 89.3 ms | 39.7 ms | 0.190 s | 76.0 MiB | 58.9 ms | 24.1 ms | 0.120 s | 75.2 MiB |
| `lexical` | `pgn-reader (resident)` | 219.2 ms | 170.9 ms | 0.210 s | 75.2 MiB | 208.0 ms | 173.8 ms | 0.200 s | 74.7 MiB |
| `lexical` | `disservin (C++20)` | 618.1 ms | 398.6 ms | 0.605 s | 125.3 MiB | 470.5 ms | 240.4 ms | 0.460 s | 124.0 MiB |
| `lexical` | `pgnvault-core (P3 file)` | 102.1 ms | 99.6 ms | 0.090 s | 2.9 MiB | 90.0 ms | 87.8 ms | 0.075 s | 2.3 MiB |
| `lexical` | `pgnvault-core (P3 res)` | 152.6 ms | 102.5 ms | 0.140 s | 75.6 MiB | 113.5 ms | 78.8 ms | 0.100 s | 75.1 MiB |
| `legal` | `pgn-reader+shakmaty (file)` | 649.8 ms | 647.4 ms | 0.635 s | 3.0 MiB | 495.2 ms | 493.0 ms | 0.485 s | 2.5 MiB |
| `legal` | `pgn-reader+shakmaty (resident)` | 682.0 ms | 632.1 ms | 0.670 s | 75.8 MiB | 518.4 ms | 482.2 ms | 0.510 s | 75.3 MiB |
| `legal` | `disservin (C++20)` | 1,081.7 ms | 865.2 ms | 1.070 s | 125.3 MiB | 834.1 ms | 605.0 ms | 0.830 s | 124.0 MiB |
| `legal` | `pgnvault-core (P4 file 1w)` | 447.2 ms | 444.6 ms | 0.430 s | 4.2 MiB | 337.0 ms | 334.7 ms | 0.330 s | 3.5 MiB |
| `legal` | `pgnvault-core (P4 res 1w)` | 493.1 ms | 442.4 ms | 0.480 s | 76.9 MiB | 355.9 ms | 319.4 ms | 0.340 s | 76.2 MiB |
| `legal` | `pgnvault-core (P8 stream par 4w)` | 207.6 ms | 158.5 ms | 0.660 s | 77.7 MiB | 118.1 ms | 82.9 ms | 0.350 s | 76.7 MiB |
| `legal`* | `pgnvault-core (compact B96 1w)` | 1,433.3 ms | 1,288.3 ms | 1.425 s | 334.5 MiB | 1,025.1 ms | 927.9 ms | 1.010 s | 332.6 MiB |
| `legal`* | `pgnvault-core (compact B96 par 4w)` | 688.5 ms | 539.0 ms | 2.150 s | 338.6 MiB | 391.3 ms | 284.4 ms | 1.145 s | 336.6 MiB |

### 5.2 Paired 95% CI Ratios (Run `50676047518`, Direct Raw Rounding Verified)

| Group | PgnVault vs. Comparator | Metric | x86-64 Ratio [95% CI] | ARM64 Ratio [95% CI] |
|---|---|---|---|---|
| `skip` | `P0 file` vs `pgn-reader (file)` | `wall_ns` | 1.159× `[1.108× .. 1.211×]` | 1.286× `[1.177× .. 1.405×]` |
| `skip` | `P0 resident` vs `pgn-reader (resident)` | `internal_ns` | 1.286× `[1.278× .. 1.294×]` | 1.531× `[1.501× .. 1.562×]` |
| `stats` | `P2 file` vs `pgn-reader (file)` | `wall_ns` | 1.435× `[1.430× .. 1.440×]` | 1.537× `[1.533× .. 1.540×]` |
| `stats` | `P2 resident` vs `pgn-reader (resident)` | `internal_ns` | 1.398× `[1.389× .. 1.407×]` | 1.639× `[1.631× .. 1.647×]` |
| `stats` | `P2 resident` vs `winapi/pgnparser (C++ mmap)` | `internal_ns` | 1.297× `[1.280× .. 1.314×]` | 1.196× `[1.191× .. 1.200×]` |
| `stats` | `P8 par (4w)` vs `winapi/pgnparser (C++ mmap)` | `wall_ns` | 1.870× `[1.833× .. 1.907×]` | 2.047× `[2.014× .. 2.081×]` |
| `lexical` | `P3 res` vs `pgn-reader (resident)` | `internal_ns` | 1.786× `[1.581× .. 2.019×]` | 2.208× `[2.200× .. 2.216×]` |
| `lexical` | `P3 res` vs `disservin (C++20)` | `internal_ns` | 3.881× `[3.867× .. 3.896×]` | 3.046× `[3.033× .. 3.059×]` |
| `legal` | `P4 file 1w` vs `pgn-reader+shakmaty (file)` | `wall_ns` | 1.456× `[1.390× .. 1.525×]` | 1.471× `[1.461× .. 1.481×]` |
| `legal` | `P4 res 1w` vs `pgn-reader+shakmaty (resident)` | `internal_ns` | 1.429× `[1.407× .. 1.452×]` | 1.511× `[1.502× .. 1.520×]` |
| `legal` | `P4 res 1w` vs `disservin (C++20)` | `internal_ns` | 1.947× `[1.926× .. 1.969×]` | 1.904× `[1.872× .. 1.936×]` |
| `legal` | `P8 stream par (4w)` vs `pgn-reader+shakmaty (res)` | `wall_ns` | 3.255× `[3.186× .. 3.324×]` | 4.398× `[4.319× .. 4.479×]` |

### 5.3 Export, Codec & Durability Summary Cells (Run `50676047518`)

- `passthrough-100k`: x86-64 `137.17 ms` wall / `42.83 ms` int / `153.4 MiB` RSS; ARM64 `114.90 ms` / `27.29 ms` / `152.6 MiB`
- `canonical-10k`: x86-64 `521.76 ms` / `367.25 ms` / `147.9 MiB`; ARM64 `409.19 ms` / `306.20 ms` / `147.2 MiB`
- `gzip-10k`: x86-64 `113.56 ms` / `47.66 ms` / `14.1 MiB`; ARM64 `83.08 ms` / `34.63 ms` / `13.3 MiB`
- `zstd-10k`: x86-64 `174.76 ms` / `47.53 ms` / `15.7 MiB`; ARM64 `139.55 ms` / `36.21 ms` / `15.2 MiB`
- `durable-10k`: x86-64 `549.80 ms` wall / `170.92 ms` commit (`160.45 ms` reopen) / `271.0 MiB`; ARM64 `392.94 ms` / `126.30 ms` commit (`111.38 ms` reopen) / `270.5 MiB` (workspace-to-source size ratio `1.0065×` = `7,610,563 B / 7,561,132 B`; total bytes written per single-game edit is ~1× full snapshot rewrite + `manifest.v1`, original PGN untouched).
- **Disclosed losses/nuances:** `P2 resident` whole-process wall time (`170.6 ms` x86-64 / `130.7 ms` ARM64) trails `winapi/pgnparser` mmap (`166.7 ms` / `120.8 ms`) due to `fs::read` copy overhead (`P2 file` streaming is faster at `124.8 ms` / `105.4 ms` and `2.9 / 2.2 MiB` RSS). Single-worker file streaming peak RSS (`2.2–4.2 MiB`) applies only to single-worker file streaming, not parallel or resident modes.

---

## 6. Open Governance & Scope Decisions Requiring Owner Action

1. **Clean-room / Room 2 Production Admission:** Issue/record an attributable closure receipt for second review, operational external oracle acceptance, and production admission (`pgnvault-room2-staging-20261215` currently remains synthesis-only).
2. **Addendum `82ffa23` & CBVault Ingest Gate:** Explicitly approve splitting CBVault's opt-in canonical export profile + three-way source qualification into a follow-up CBVault change and document the scope disposition for CBVault's read-only ChessBase status.
3. **Performance Qualification Scope:** Either approve shipping `0.1.0` with the narrowed interim wording below, or authorize expanding the matrix to `>=1M`/`>=10M` scale tiers, messy/dense-annotation workloads, and baseline p95/RSS guardrails.
4. **Registry Preflight & Release Authorization:** Verify `crates.io` publisher token scope and grant explicit owner sign-off after independent re-review before merging, tagging, or publishing.

## 7. Interim Conservative Release Wording (Until Full Scale & Independent Re-Review Complete)

> **PgnVault `0.1.0`** is a pure-Rust (`#![forbid(unsafe_code)]`), MIT-licensed PGN processing core (`pgnvault-core`) and direct `ChessDB` driver (`pgnvault-driver`) built over `gigachess =0.6.0` and `chessdb =0.5.0`, providing snapshot-aware passthrough and canonical export, lock-coordinated file-backed durable commits, bounded streaming, and pure-Rust gzip (`flate2`/`miniz_oxide`) and zstd (`ruzstd`) codecs.
>
> We measured selected 100k-game workloads on Linux x86-64 and ARM64 (single-worker file streaming peak RSS `2.2–4.2 MiB`, while resident `P2` whole-process wall time trails `winapi/pgnparser` mmap due to `fs::read` copy overhead); full semantic equivalence across external comparators and production-scale (`>=1M`/`>=10M`) qualification are pending. No universal "fastest" claim is made.
