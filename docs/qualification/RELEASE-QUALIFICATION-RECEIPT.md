# PgnVault `0.1.0` Release Qualification Receipt (`qualify-pgn-acceleration-and-release`)

- **OpenSpec Authoritative Proposal:** `0e0c2dbc821cede9f2553bad68641620e5adc494` (`openspec/qualify-pgn-acceleration-and-release`)
- **Branch:** `feat/qualify-pgn-acceleration-and-release`
- **Proposed Version:** `0.1.0` (pending explicit owner approval; NOT tagged, NOT published, NOT merged to `main`)
- **MSRV / Toolchain:** Rust `1.89` (MSRV, Edition 2024; verified on `1.97.1`)
- **Publication Status:** **HOLD — Awaiting hosted x86-64/ARM64 CI & paired benchmark verification, independent reviewer sign-off, and explicit owner approval.**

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
| `N12` | Dependency guards, zero duplicate nominal identities, zero copyleft, bundled notices, paired x86-64/ARM64 matrix | `crates/pgnvault-testkit/tests/dependency_guards.rs`, `.github/workflows/qualify-paired-bench.yml` | `dependency_guards::*` (6 tests) + hosted CI runs |

---

## 2. Step 1 & Step 2 Verification Summary (Local `aiserver` x86-64, as `debian`)

- `cargo fmt --all -- --check`: **PASS**
- `cargo clippy --workspace --all-targets --all-features -- -D warnings`: **PASS**
- `RUSTDOCFLAGS='-D warnings' cargo doc --no-deps --workspace --all-features`: **PASS**
- `cargo test --workspace --all-features`: **PASS (65/65 tests, 0 failed)**
- `cargo tree -d --workspace --all-features`: **PASS (0 duplicate versions)**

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
   - Bit-identical `StatsCounters`, `ReplayedRecord`s, and `CoverageReport` across sequential, `OneShot`, and `Preindexed` at `1`, `4`, and `8` workers, plus `exact_parity=true` on forced fallback (fake `[Event]` inside brace comments + incomplete records).
   - Cold vs. warm separation (`realistic-25000.pgn`, index build `17.57 ms`):
     - Stats: sequential `38.89 ms` | OneShot cold 4w `14.46 ms`, 8w `7.40 ms` | Preindexed warm 8w `10.40 ms` (cold `27.97 ms`)
     - Replay: sequential `758.14 ms` | OneShot cold 4w `206.45 ms`, 8w `191.85 ms` | Preindexed warm 8w `179.15 ms` (cold `196.72 ms`)
4. **Check 4 — CBVault ChessBase Exporter Worker Parity (`cbvault 0.6.0` `bf1f852`):**
   - `cargo test -p cbvault --test parallel_export`: **PASS (3/3)**
   - `classic.cbh` & `modern.2cbh`: **PASS** (`byte_identical=true` across 1/2/4/8 workers; reparsed cleanly by `pgnvault-driver` and independent oracle).
5. **Equal-Work CBVault PGN Split Comparison (`realistic-25000.pgn`, 6 interleaved rounds, `os.wait4`):**
   - `cbvault::pgn::split_game_ranges` (`bf1f852`): 25,000 games, `47.20 ms` wall (`38.87 ms` int, `0.047 s` CPU, `26.4 MiB` RSS)
   - `pgnvault-core::scan_partition`: 25,000 games, `23.01 ms` wall (`13.69 ms` int, `0.023 s` CPU, `27.3 MiB` RSS) — **2.05× wall / 2.84× internal faster** at equivalent RSS.
6. **BlindBase & PlyBridge Non-Migrating Smoke Paths:**
   - BlindBase accessible repertoire fixture: **PASS** (byte-exact passthrough + 0 independent semantic divergences).
   - PlyBridge (`plybridge-conversion --test roundtrip` on `plybyte 0.3.0`): **PASS (11/11)**; `fixtures/annotated.pgn` passes PgnVault passthrough + canonical round-trip (0 independent semantic divergences).
   - **Documented API / Version Gaps (no migration performed):**
     - `cbvault` `main` (`0.6.0`, `bf1f852`) pins `gigachess =0.5.1`/`chessdb =0.4.0` and is read-only for ChessBase files (`docs/future-write-support.md`); `origin/release/cbvault-0.7.0` (`39bddee`) aligns to `gigachess =0.6.0`/`chessdb =0.5.0`.
     - `plybridge` pins `plybyte 0.3.0` (`gigachess =0.4.1`, `chessdb =0.2.0`), accepts `--` null moves and distinguishes `before`-move comments by move-number placement, whereas PgnVault enforces strict Edwards 1994 SAN and explicitly rejects programmatic `annotation.before` on write (`Error::Unsupported`).

---

## 4. Packaging, Provenance & Tarball Verification

- **Crates.io Namespace Availability (checked 2026-12-20):** `pgnvault` (`HTTP 404`), `pgnvault-core` (`HTTP 404`), `pgnvault-driver` (`HTTP 404`) — all available.
- **License & Notice Audit:** Zero copyleft licenses across workspace (`guard_zero_copyleft_licenses_across_workspace` passes). `LICENSE`, `THIRD_PARTY_NOTICES.md`, `licenses/UltraChess-MIT.txt`, and `licenses/ChessDB-NOTICE.txt` are bundled and byte-verified inside all publishable crate tarballs (`guard_publishable_crates_bundle_exact_license_and_notices`).
- **Clean Consumer Smoke from Unpacked Tarballs:**
  - `cargo package --workspace --exclude pgnvault-testkit`: **PASS** (all 3 crates verified in dependency order: `pgnvault-core` -> `pgnvault-driver` -> `pgnvault`; `pgnvault-testkit` remains `publish = false`).
  - `consumer-core` (unpacked `pgnvault-core-0.1.0.crate` only): **PASS**
  - `consumer-facade` (unpacked `pgnvault-0.1.0.crate` with `features = ["driver"]`): **PASS** (`0` duplicate crate versions).

---

## 5. Paired Performance Matrix (x86-64 & ARM64)

*Populated from hosted GitHub Actions `qualify-paired-bench.yml` (`ubuntu-latest` x86-64 and `ubuntu-24.04-arm` ARM64, 6 interleaved rounds on SHA-256-verified `lichess-100k`, 100,000 games, 6,717,385 plies, 76.43 MB) upon branch push.*

---

## 6. Remaining Blockers & Disposition

1. **Hosted CI & Paired x86-64/ARM64 Matrix:** Triggered on branch push; results must be inspected and recorded in Section 5 before final release review.
2. **Independent Reviewer Sign-Off:** Independent reviewer must sign correctness, provenance, performance wording, and tarball artifact checksums on the final immutable candidate SHA.
3. **Owner Approval Required Before Release Actions:** Explicit owner sign-off on version (`0.1.0`), artifact digests, bounded performance claim wording, tagging, `crates.io` publication, merge to `main`, and any future consumer migrations.
