# PgnVault `0.1.0` Release Qualification Receipt (`qualify-pgn-acceleration-and-release`)

- **OpenSpec Authoritative Proposal:** `0e0c2dbc821cede9f2553bad68641620e5adc494` (`openspec/qualify-pgn-acceleration-and-release`)
- **Branch:** `feat/qualify-pgn-acceleration-and-release`
- **Base Commit for Final Correctness Patch:** `e5a34518f4151d8a280cb4c459e044cdf04685bb`
- **Proposed Version:** `0.1.0` (pending explicit owner approval; **NOT tagged, NOT published, NOT merged to `main`**)
- **MSRV / Toolchain:** Rust `1.89` (MSRV, Edition 2024; verified on `1.97.1` and unpacked consumer builds on `1.89.0`)
- **Note on Immutable Self-Reference:** To keep the final candidate a single immutable commit without self-referential hash rewriting, the final candidate SHA, its `--locked` `.crate` SHA-256 digests, and its GitHub Actions CI + paired-benchmark run URLs are reported in the release handoff report alongside this commit.
- **Publication Status:** **HOLD — Final correctness patch complete; awaiting focused independent re-review, Room 2 production admission / operational oracle sign-off, `crates.io` publisher preflight, and explicit owner release approval.**

---

## 0. Final Correctness Patch Ledger (On Top of `e5a34518f4151d8a280cb4c459e044cdf04685bb`)

1. **Windows manifest backup preservation & UTF-8 `Corrupt` mapping (`crates/pgnvault-driver/src/storage.rs`):**
   - Refactored replacement into `replace_via_backup`, which never deletes `<dst>.bak` when `dst_path` is absent (only removes a stale `.bak` while `dst_path` exists on disk, rolls back `bak -> dst_path` on replacement failure, and deletes `.bak` only after `tmp -> dst` succeeds).
   - Added `CommitFaultPoint::AfterManifestBackupBeforePublish` and `CommitFaultPoint::DuringManifestReplaceFailure`, plus Windows-scoped read-only stale-backup cleanup (`remove_file_clearing_readonly`) and `gen-*.pgn.bak` sweeping under exclusive write lock.
   - Changed `load_manifest_if_present()` to read raw bytes and validate UTF-8, returning `Error::Corrupt` (not `Error::Io`) on invalid UTF-8 in `manifest.v1` or `manifest.v1.bak`.
   - Scoped durability wording in module/handle docs, `README.md`, `CHANGELOG.md`, and this receipt to process-crash and fault-injection recovery (`sync_all()` on files, directory `sync_all()` on Unix only); removed unproven hardware power-loss claims.
   - **Regression test:** `final_patch_windows_manifest_backup_preservation_and_invalid_utf8_corrupt` (backup interruption -> retry replacement failure with sole `.bak` intact -> real `#[cfg(windows)]` `share_mode(1)` sharing-violation failure and read-only fallback -> invalid UTF-8 in both primary and `.bak`).
2. **Committed live record == reopened snapshot (`crates/pgnvault-driver/src/record_map.rs`, `serializer.rs`):**
   - Removed silent `.trim()` in `str_text_opt` and `non_empty_opt` so accepted non-empty STR and optional text tags preserve exact padding verbatim.
   - Rejected non-round-trippable values before writing anything: empty `ECO`/`Annotator`/`Source`, `WhiteElo`/`BlackElo` `Fact::Value(0)`, numeric `Entity.id`, `attributes.round`, structured `attributes.eco`, CRLF comments, and conflicting Chess960 `Variant` tags (and materialized implicit `[Variant "Chess960"]` on live records when required).
   - **Regression test:** `final_patch_live_and_reopened_record_exact_parity_padded_tags_and_rejections` (full `PlayableRecord` equality across padded STR, `" ? "`, `ECO`, `Annotator`, `Source`, and extra tags on insert/replace + live/reopen/passthrough/canonical, plus pre-write rejections leaving snapshot unchanged).
3. **Reopen-independent passthrough across `delete-all → insert` (`crates/pgnvault-driver/src/lib.rs`):**
   - Anchored file-owned `leading_gap` (offset-0 UTF-8 BOM + pre-record `%` escape lines + leading trivia) to immutable `self.source` via `source_leading_gap()` (including 0-record prefix-only sources) and read the leading prefix from `source` in `export_passthrough_state()`. Empty active databases still export empty bytes.
   - **Regression test:** `final_patch_passthrough_delete_all_then_insert_independent_of_reopen` (verifies byte-identical passthrough with and without reopening between `delete-all` and `insert`, plus 0-record prefix-only source).
4. **`Preindexed` scan diagnostics, replay audit & explicit fallback assertion (`crates/pgnvault-core/src/{scan,source,stats,parallel,lib}.rs`, `pgnvault-testkit/src/fixtures.rs`):**
   - Carried `scan_report: CoverageReport` on `PartitionSummary` across `scan_partition`, `scan_partition_reader`, `scan_gzip_stream_with_limits`, and `scan_zstd_stream_with_limits`.
   - Fixed `parallel_stats` and `parallel_replay` to reuse `p.scan_report` in `Preindexed`, aligned EOF `UnclosedVariation` whitespace trimming in `stats.rs`, summed `committed_records` prior to `Strict` early return in `parallel_replay`'s speculative path, and delegated structurally malformed `parallel_stats` cases to exact `compute_stats` without duplicate diagnostics.
   - Added `ParallelExecutionPath` and `parallel_stats_with_trace` / `parallel_replay_with_trace`.
   - **Regression test:** `final_patch_preindexed_diagnostics_malformed_strict_tolerant_stats_replay_and_fallback_assert` (asserts `FallbackAfterSpeculative` executes on a valid >128 KiB midpoint split-trap corpus and on malformed corpora, plus full `CoverageReport` equality across 7 mid-file/EOF malformed cases in both `Strict` and `Tolerant` modes for stats and replay across `1`/`4`/`max` workers and `OneShot`/`Preindexed`).

Prior `44f5e99..e5a3451` defect remediations remain intact: cross-process `File::lock_shared()` open lock + exclusive-lock-only `sweep_orphans`, single-member gzip trailing-member/garbage rejection, exact STR `"?"` sentinel & `Score::BothLost` & `PgnVaultRecordKind` policy, core-scoped `THIRD_PARTY_NOTICES.md`, and broken-link cleanup.

---

## 1. Requirement-to-Test Traceability (`N01`–`N12`, `P0`–`P8`, `Q0`–`Q4`)

| Contract | Scope | Primary Implementation | Automated Verification |
|---|---|---|---|
| `N01` / `P0` | Lossless contiguous partition, offset-0 BOM & `%` leading gap, `PartitionSummary::scan_report`, non-leading BOM strict/tolerant, incomplete vs `*` | `pgnvault-core/src/scan.rs`, `fastscan.rs` | `core_end_to_end::p0_*`, `golden_corpus::c01_*`, `normative_freezes::erratum_c4a_*` |
| `N02` / `P1` | Tag extraction in input order, duplicate policies (`LastWins`/`FirstWins`/`ErrorOnDuplicate`) | `pgnvault-core/src/scan.rs` | `core_end_to_end::p1_tags_*`, `release_durability_and_export::review_regression_passthrough_splice_*` |
| `N03` / `P2` | Seven counters + exact `IncompleteRecord` / `UnclosedVariation` span parity | `pgnvault-core/src/stats.rs` | `core_end_to_end::p2_counters_*`, `release_durability_and_export::final_patch_preindexed_*`, `scheduling-full-report` |
| `N04` / `P3` | `LexMode::Raw` vs `Normalized`, symbolic NAG table (`!`-`?!` -> `$1`-`$6`), `;` CRLF, NUL/UTF-8 rules | `pgnvault-core/src/lex.rs`, `nag.rs` | `core_end_to_end::p3_*`, `golden_corpus::c02_*`, `normative_freezes::erratum_c2_*` |
| `N05` / `P4` | Strict Edwards 1994 SAN (`REQ-GC-01`), legal-only EP `Board96`, Standard & Chess960, `[FEN]`/`[SetUp]` | `pgnvault-core/src/san.rs`, `replay.rs` | `core_end_to_end::req_gc_01_*`, `p4_p5_*`, `golden_corpus::g06_*`, `g08_*`, `g12_*`, `normative_freezes::erratum_c3_*`, `erratum_c4d_*` |
| `N06` / `P5` | Nested/sibling RAV stacks and deterministic annotation attachment slots | `pgnvault-core/src/replay.rs` | `core_end_to_end::p4_p5_*`, `golden_corpus::c03_*` |
| `N07` / `P6` | Strictly separated `PassthroughWriter` and `CanonicalWriter`, verbatim tag text & pre-write rejections | `pgnvault-core/src/writer.rs`, `pgnvault-driver/src/serializer.rs`, `record_map.rs` | `core_end_to_end::p6_*`, `release_durability_and_export::step1_*`, `review_regression_sparse_*`, `final_patch_live_and_reopened_*`, `final_patch_passthrough_delete_all_*` |
| `N08` / `N09` / `P7` | 8-dimension `ResourceBudget`, rolling-window `scan_partition_reader`, `visit_pgn_reader`, `flate2` gzip (incl. single-member trailing-byte rejection) + `ruzstd` zstd with `CompressionLimits`, `CancelToken`, fault injection | `pgnvault-core/src/source.rs`, `stream_visit.rs`, `policy.rs` | `budgets_and_faults::*`, `streaming_harnesses::*`, `core_end_to_end::p7_*`, `release_durability_and_export::step2_real_gzip_zstd_*`, `review_regression_single_member_gzip_*` |
| `N10` / `P8` | Deterministic `OneShot` & `Preindexed` parallel execution (1/4/max workers, speculative splits, `FallbackAfterSpeculative` trace, full `CoverageReport` equality in Strict & Tolerant) | `pgnvault-core/src/parallel.rs` | `core_end_to_end::p8_*`, `release_durability_and_export::step2_parallel_splits_*`, `final_patch_preindexed_*`, `scheduling-full-report` |
| `N11` / `Q0`–`Q3` | Direct `ChessDB` driver (`Compact`, `Checkpointed`, `FullSnapshots`), `chessdb-conformance =0.5.0`, metadata/ECO index, borrowed views, opening & prepared opening explorer | `pgnvault-driver/src/lib.rs`, `record_map.rs` | `driver_conformance::*` (20 tests) |
| `Q4` | Lossless snapshot exports, lock-coordinated file-backed commits (`manifest.v1` + `replace_via_backup` + `manifest.v1.bak` preservation + invalid UTF-8 `Error::Corrupt` + shared/exclusive `write.lock`), persisted idempotency, process-crash/fault-injection recovery, read-only memory handles | `pgnvault-driver/src/storage.rs`, `serializer.rs`, `lib.rs` | `driver_conformance::*`, `release_durability_and_export::*` (16 tests) |
| `N12` | Dependency guards, zero duplicate nominal identities, zero copyleft, crate-scoped notices, paired x86-64/ARM64 matrix | `crates/pgnvault-testkit/tests/dependency_guards.rs`, `.github/workflows/qualify-paired-bench.yml`, `scripts/qualify_paired_bench.sh` | `dependency_guards::*` (6 tests) + hosted CI |

---

## 2. Local Verification Summary (Final Correctness Patch, `aiserver` x86-64 as `debian`)

- `cargo +1.97.1 fmt --all -- --check`: **PASS**
- `cargo +1.97.1 clippy --workspace --all-targets --all-features -- -D warnings`: **PASS**
- `RUSTDOCFLAGS='-D warnings' cargo +1.97.1 doc --no-deps --workspace --all-features`: **PASS**
- `cargo +1.97.1 test --workspace --all-features --locked`: **PASS (76/76 tests, 0 failed)**:
  - `pgnvault-core` unit tests: `2 passed`
  - `budgets_and_faults`: `2 passed`
  - `core_end_to_end`: `12 passed`
  - `dependency_guards`: `6 passed`
  - `driver_conformance`: `20 passed`
  - `golden_corpus`: `8 passed`
  - `normative_freezes`: `5 passed`
  - `release_durability_and_export`: `16 passed`
  - `streaming_harnesses`: `5 passed`
  - doc-tests: `0 passed; 0 failed`
- `cargo +1.97.1 tree -d --workspace --all-features`: **PASS (0 duplicate crate versions)**

---

## 3. Downstream & Independent Parity Qualification (Final Patch, Non-Migrating)

Executed in isolated `/tmp/pgnvault-step3-qual-v2`:

1. **Tree-Structured Canonical Semantic Round-Trip vs. Independent Oracle (`pgn-reader =0.29.2` + `shakmaty =0.30.3`):**
   - `special-120.pgn` (120 games): **PASS**, `canon_ms=2.24`, `tree_and_attachment_divergences=0`
   - `rust-realistic-10000.pgn` (10,000 games): **PASS**, `canon_ms=570.25`, `tree_and_attachment_divergences=0`
   - `realistic-25000.pgn` (25,000 games): **PASS**, `canon_ms=1240.94`, `tree_and_attachment_divergences=0`
2. **PgnVault Scheduling Parity with Full `CoverageReport` & Explicit Fallback Trace (`realistic-25000.pgn` + faulted split-trap corpus):**
   - `scheduling-full-report`: **PASS** — `games=25000`, `workers=[1,4,8]`, `modes=[OneShot,Preindexed,FallbackAfterSpeculative]`, `strict_and_tolerant=true`, `exact_coverage_report_eq=true`.
3. **Heterogeneous Multi-Game CBVault Exporter Worker Parity (pinned `cbvault` `bf1f852e55857d2356bbeacfb3fdd33ae629f3b4`, `cbvault 0.6.0`):**
   - 1,024 heterogeneous annotated games across 32 batches (`batch_size=32`), rotating 4 opening/variation templates, with unique per-game `Event` (`HeteroEvt0001`–`HeteroEvt1024`), `Site`, `Round`, `White` (`White0001`–`White1024`), `Black`, `Annotator`, `WhiteElo`/`BlackElo`, `Result`, NAGs, squares/arrows, and unique `UID=0001..1024` intro + ply-2 text comments to catch any worker reordering:
   - `cb-multi`: **PASS** (`bytes=317236`, `unique_ordered_ids=true`, `workers=[1,2,4,8]`, `byte_identical=true`)
   - `verify-cb-export`: **PASS** (`games=1024`, `unique_ordered_ids=true`, `bytes=317236`, parsed cleanly by both `pgnvault-driver` and independent `TreeVisitor`)
4. **Deferred CBVault / Other Consumer Scope Notes (no automatic migration):**
   - `cbvault` `bf1f852` (`0.6.0`, pinned `gigachess =0.5.1`/`chessdb =0.4.0`) is read-only for ChessBase files (`origin/main` is `39bddee`, `0.7.0` rehearsal). Per owner recommendation, CBVault's optional canonical export profile, three-way parity, and ingest qualification move to a separate CBVault change without switching CBVault's default output.
   - `plybridge` (`plybyte 0.3.0`, `gigachess =0.4.1`/`chessdb =0.2.0`) and BlindBase smoke notes from prior qualification remain non-migrating references.

---

## 4. Historical CI, Benchmark & Tarball Evidence

### 4.1 Historical Tarball Checksums (Superseded by Final Correctness Patch)
- **`85208aad82c2e091577b2becb687703b2499710c`:**
  - `pgnvault-core-0.1.0.crate`: `c181ad7713a0afbfe277d4b030a263fb64b2e10dfdc6a79a65e33b581488b75e`
  - `pgnvault-driver-0.1.0.crate`: `e5b9969bf19249b48aedfc80a1873bbdb0e88ffe372eecb768b5aa94ce3b9e6a`
  - `pgnvault-0.1.0.crate`: `832b36ead0d8111a7dd1b2b533f3f6e5079fed65bc8400fe1aa9eae98b2cbaff`
- **`44f5e996442a3f639aeb9739ba6300db1bebc0b4`:**
  - `pgnvault-core-0.1.0.crate`: `58ba8c1204aa367ab33a6788359aaf754476283ac919f21580655d6cac90cadd`
  - `pgnvault-driver-0.1.0.crate`: `50d04931137deb14c64885095966c8d1c066154e662e3afe4bf0e68e0e39a7c8`
  - `pgnvault-0.1.0.crate`: `72ddf20370f63010bacb7d0bd1066cb3a8198ac9c603455d72bf0a11717031c1`
- **`e5a34518f4151d8a280cb4c459e044cdf04685bb`:**
  - `pgnvault-core-0.1.0.crate`: `aa7459e91fc93147c9c10d670665d3539f8692751b7d8bfd7dd71ed1c70c66f9`
  - `pgnvault-driver-0.1.0.crate`: `7c53da6cf7e182ba97beabaaa70e98d9e72215d99926318cbc1d95048e2eb98d`
  - `pgnvault-0.1.0.crate`: `744c5b2d9ffa1b1258edb9219075ce0d1cc31bbb6b23414cc7cd64bb898cf38c`

### 4.2 Historical Hosted CI & Paired 100k Benchmarks
- **Run `50676047518` (`85208aa`):** Historical `lichess-100k` x86-64/ARM64 paired baseline matrix.
- **Run `50747026338` (`e5a3451`):** `Native PGN core & driver CI` — **4/4 PASS** (Ubuntu, Windows, macOS, Release tests & bench build).
- **Run `50747026277` (`e5a3451`):** `.github/workflows/qualify-paired-bench.yml` — **2/2 PASS** (`ubuntu-latest` x86-64, `ubuntu-24.04-arm` ARM64; all 12 paired ratio checks passed the 5% gate on `lichess-100k`, `6,717,385` plies, `76,427,242 B`, SHA-256 `ff6a03c8e83a3727babc5064979edbee395502b14347f37922e97dbf62f42e3a`).
- **Disclosed scope/limitations:** The paired benchmark harness checks game/ply counts and ply-count fingerprint (not full move/position semantic digests across external comparators). `>=1M`/`>=10M` scale tiers, messy/dense-annotation workloads, and frozen absolute budgets are deferred. Single-worker file streaming peak RSS (`2.2–4.2 MiB`) applies only to single-worker file streaming, not parallel or resident modes.

---

## 5. Owner Scope Recommendations vs. Open Governance Holds

**Owner Scope Decisions (Not Technical Waivers):**
- Keep `pgnvault-core`, `pgnvault-driver`, and `pgnvault` in scope for `0.1.0` (`pgnvault-testkit` remains private).
- Move CBVault's optional canonical export profile, three-way parity, and ingest qualification into a separate CBVault change without switching CBVault's default output.
- Use only the measured 100k performance wording for `0.1.0`; defer any "fastest" claim until equivalent-work comparator tests and the `>=1M`/`>=10M` matrix pass.

**Open Release Gates Still Required Before Merge, Tag, or Publish:**
1. Focused independent re-review sign-off on the final immutable revision.
2. Room 2 production admission and operational external oracle closure receipt (`pgnvault-room2-staging-20261215` remains synthesis-only).
3. `crates.io` registry ownership / publisher token preflight (`cargo publish --dry-run` requires owner credentials).
4. Explicit owner release approval.

## 6. Conservative `0.1.0` Release Wording

> **PgnVault `0.1.0`** is a pure-Rust (`#![forbid(unsafe_code)]`), MIT-licensed PGN processing core (`pgnvault-core`) and direct `ChessDB` driver (`pgnvault-driver`) built over `gigachess =0.6.0` and `chessdb =0.5.0`, providing snapshot-aware passthrough and canonical export, lock-coordinated file-backed two-phase commits (verified against process-crash and fault-injection checkpoints; hardware power-loss durability is not claimed), bounded streaming, and pure-Rust gzip (`flate2`/`miniz_oxide`) and zstd (`ruzstd`) codecs.
>
> Performance measurements for `0.1.0` cover selected 100k-game workloads on Linux x86-64 and ARM64 (`2.2–4.2 MiB` peak RSS on single-worker file streaming). Equivalent-work semantic verification across external comparators and `>=1M`/`>=10M` scale tiers are deferred; no universal "fastest" claim is made.
