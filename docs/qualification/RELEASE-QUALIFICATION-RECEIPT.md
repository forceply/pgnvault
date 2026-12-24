# PgnVault `0.1.0` Release Qualification Receipt (`qualify-pgn-acceleration-and-release`)

- **OpenSpec Authoritative Proposal:** `0e0c2dbc821cede9f2553bad68641620e5adc494` + Addendum `82ffa23c6980c300b5471806a946c88cc57da60c` + 2026-12-21 Owner Release Gate Update (mandatory 1M-game semantic gate + linked CBVault integration)
- **Branch:** `feat/qualify-pgn-acceleration-and-release`
- **Base Commit for Release-Gate Update:** `3fe5b85d707cc87b50b64d227f269e12eb69bbee`
- **Linked CBVault Branch:** `itshak/cbvault` `feat/pgnvault-export-profiles-and-ingest` (from `39bddee01a6045bf4784da4d42662327d44fe536`, descendant of `bf1f852e55857d2356bbeacfb3fdd33ae629f3b4`)
- **Proposed Version:** `0.1.0` (`pgnvault-core`, `pgnvault-driver`, `pgnvault`; `pgnvault-testkit` private; **NOT merged, NOT tagged, NOT published**)
- **MSRV / Toolchain:** Rust `1.89` (Edition 2024; verified on `1.97.1` and unpacked consumer builds on `1.89.0` & `1.97.1`)
- **Note on Immutable Self-Reference:** To keep the final release candidate a single immutable commit without self-referential hash rewriting, this commit's exact SHA, its `--locked` `.crate` SHA-256 digests, its hosted three-OS CI + 1M/100k x86-64/ARM64 run URLs, and the linked CBVault SHA/receipts are reported in the release decision package alongside this commit.
- **Publication Status:** **HOLD — Release-gate code/workflow/provenance updates complete; awaiting 1M/100k hosted matrix completion, independent Room 2 & technical re-review sign-off, `crates.io` publisher preflight, `>=10M` scale disposition, and explicit owner release approval.**

---

## 0. Release-Gate Additions (On Top of `3fe5b85d707cc87b50b64d227f269e12eb69bbee`)

1. **Commit-time reopen budget enforcement (`crates/pgnvault-driver/src/{record_map,serializer,lib}.rs`):**
   - `serializer::validate_and_index_record` enforces every active `ResourceBudget` dimension (`max_tags_per_record`, `max_tag_name_bytes`, `max_tag_value_bytes`, `max_comment_bytes`, `max_rav_depth`, `max_moves_per_record`, `max_working_memory_bytes`) AND serializes + runs `scan_partition` + `build_indexed_record` + `PlayableRecord` equality verification under `self.replay_config` **before** publishing `manifest.v1` or issuing any `CommitReceipt`.
   - `build_indexed_record` and `parse_bytes_to_records` enforce `max_working_memory_bytes` and map `BudgetExceeded(_)` to `Error::ResourceLimit` (and `Cancelled` to `Error::Cancelled`) consistently.
   - **Regression test (`release_gate_reopen_budget_enforcement_default_and_custom_limits`):** Reproduces the 65,537-byte `Event` tag bug under default 64 KiB limits, verifies rejection with `Error::ResourceLimit` with no receipt (including on idempotent retry) while keeping generation 1 readable, verifies `D` / `D+1` boundaries for plain and escaped tags (`"`/`\`), tag names, tag count, comments, RAV depth, moves per record, and serialized record size under default and custom budgets.
2. **Direct zero-intermediate-text canonical formatting API (`crates/pgnvault-driver/src/serializer.rs`, `lib.rs`):**
   - Exported `pgnvault_driver::format_playable_record_canonical` and `pgnvault_driver::format_game_canonical` so CBVault's opt-in `--profile canonical` formats decoded ForcePly records directly through PgnVault without rendering/reparsing intermediate PGN text.
   - Hardened `pgnvault_core::lex::split_symbolic_nag` against multi-byte UTF-8 boundary slicing.
3. **Room 2 provenance reconciliation & external-oracle smoke receipt (`docs/cleanroom/ROOM2-PROVENANCE-AND-ORACLE-RECEIPT-20261221.md`):**
   - Re-verified `7/7` `PGNVAULT-CLEANROOM-1.0.0`, `12/12` `CANDIDATE-SHA256SUMS`, `7/7` `SYNTHESIS-DOSSIER.sha256`, reconciled dependencies/fixtures/notices against `c412fb9`, explicitly recorded lineage gaps #1 and #2 without retroactive approval, and recorded the isolated black-box `pgnvault-oracle-smoke-receipt-v1` (3-way exact `moves2` semantic digest match on `rust-realistic-10000.pgn` and `realistic-25000.pgn`).
4. **Mandatory 1,000,000-game semantic-digest workflow (`.github/workflows/qualify-paired-bench.yml`, `scripts/qualify_paired_bench.sh`, `pgnvault_bench_cli.rs`):**
   - Extended the paired x86-64 & ARM64 matrix to `tier: [100k, 1m]` (`lichess-100k` `ff6a03c8...` regression tier + mandatory `lichess-1m` `b863999f...` archive `238085ac...`).
   - Upgraded all three legal comparators (`pgnvault`, `pgn-reader =0.29.2 + shakmaty =0.30.3`, `Disservin e6ef6b7`) to verify identical move-by-move 16-bit `moves2` `semantic_digest` + full 7-counter oracle stats + diagnostic counts + p95/CPU/peak RSS/95% CI ratios.
   - Added 1M plain/gzip/zstd streaming, 1M passthrough & canonical-stream export, 1M `driver-scale` (64 MiB `from_reader` cap verification + cold `open_with_workspace` + warm metadata/position/opening queries + `commit_batch` + `export_passthrough_to_writer` + cold reopen), and `fixture-suite` (dense annotations, messy strict/tolerant diagnostics, Chess960/FEN nonstandard starts).

6. **1M-Scale Driver Memory Footprint Optimization (`crates/pgnvault-driver/src/{record_map,serializer,lib}.rs`):**
   - Run `50839986176` (`6cb76be`) passed 100k `12/12` on both x86-64 and ARM64 (`semantic_digest=8111488830692278024`) and 3-OS CI (`50839986224`, `4/4`), but OOM-terminated (`exit 143`) during `driver-scale-1m` on 16 GiB runners because `IndexedPgnRecord` eagerly materialized `PlayableRecord.game.line` + `extra_tags` for all 1M records (~26.1 KiB/game -> ~26 GiB) and `commit_batch` deep-cloned all records.
   - Added `build_indexed_record_compact` (full validation at ingest, lazy `PlayableRecord` reconstruction from immutable backing PGN on `read_record` / variation replay, direct `mainline_words` replay), shared `Arc<IndexedPgnRecord>` slots across commits, and immediate release of `pgn_bytes` / previous `InMemoryMetadataIndex` after durable manifest publish. Measured `driver-scale` peak RSS dropped `3.6–3.8x` (`262.8 -> 68.7 MiB` at 10k; `651.4 -> 179.2 MiB` at 25k), fitting 1M cleanly inside 16 GiB runners.

---

## 1. Local Verification Summary (`aiserver` x86-64 as `debian`)

- `cargo +1.97.1 fmt --all -- --check`: **PASS**
- `cargo +1.97.1 clippy --workspace --all-targets --all-features -- -D warnings`: **PASS**
- `RUSTDOCFLAGS='-D warnings' cargo +1.97.1 doc --no-deps --workspace --all-features`: **PASS**
- `cargo +1.97.1 test --workspace --all-features --locked`: **PASS (77/77 tests, 0 failed)** (`pgnvault-core` unit 2, `budgets_and_faults` 2, `core_end_to_end` 12, `dependency_guards` 6, `driver_conformance` 20, `golden_corpus` 8, `normative_freezes` 5, `release_durability_and_export` 17, `streaming_harnesses` 5)
- `cargo +1.97.1 tree -d --workspace --all-features`: **PASS (0 duplicate crate versions)**

---

## 2. Historical Tarball Checksums & Hosted Runs (Superseded by Current Candidate)

- **`85208aad82c2e091577b2becb687703b2499710c`:** `pgnvault-core` `c181ad77...`, `pgnvault-driver` `e5b9969b...`, `pgnvault` `832b36ea...` (Bench Run `50676047518`).
- **`44f5e996442a3f639aeb9739ba6300db1bebc0b4`:** `pgnvault-core` `58ba8c12...`, `pgnvault-driver` `50d04931...`, `pgnvault` `72ddf203...`.
- **`e5a34518f4151d8a280cb4c459e044cdf04685bb`:** `pgnvault-core` `aa7459e9...`, `pgnvault-driver` `7c53da6c...`, `pgnvault` `744c5b2d...` (CI `50747026338`, Bench `50747026277`).
- **`3fe5b85d707cc87b50b64d227f269e12eb69bbee`:** `pgnvault-core` `2033f65dd00e409a1bb76e821d7fd9da3174059dc9b8dc3018f9fee8199c6f70`, `pgnvault-driver` `cbf5faf9baf764d57967301aea5535013b2bb7b2c684f31a9a8d19b95d6cf13c`, `pgnvault` `a5926038b4bd0c74450fe7048843047cd7740d2fdb8c765f98cdb53a95362aeb` (CI `50764538038` 4/4 PASS, Bench `50764538095` 2/2 PASS on `lichess-100k`).

---

## 3. Open Release Gates Required Before Merge, Tag, or Publish

1. Independent reviewer sign-off on `docs/cleanroom/ROOM2-PROVENANCE-AND-ORACLE-RECEIPT-20261221.md` (synthesis, operational external oracle, production provenance) and on the final immutable pair of PgnVault + CBVault SHAs.
2. Inspection and sign-off of the hosted 1M + 100k x86-64/ARM64 qualification artifacts and explicit owner disposition on the `>=10M` scale/resource tier (no universal "fastest" wording without the broader evidence).
3. `crates.io` registry ownership & publisher token preflight (`cargo publish --dry-run`) and explicit owner release approval for dependency order: `pgnvault-core =0.1.0` -> `pgnvault-driver =0.1.0` -> `pgnvault =0.1.0` -> `cbvault 0.8.0`.

---

## 4. Final Release Remediation Ledger (On Top of `ddcb9a3597d656b920ba8bae92ea0f112b0f6358`)

1. **`Mutation::Replace` Record-Kind & Attribute Preservation (`crates/pgnvault-driver/src/lib.rs`):**
   - Fixed ordinary `Mutation::Replace(Game)` to preserve existing compatible PGN-representable attributes (`kind`, `annotator`, `source`) instead of silently resetting `RecordKind::Analysis` to `RecordKind::Game`, and to explicitly reject (`Error::Unsupported`) if non-PGN-representable attributes would be lost. `Mutation::ReplaceRecord` preserves intentional explicit attribute/kind editing.
   - Added `PgnDatabase::{commit_bulk_batch, commit_bulk_idempotent}` sharing the exact single durable two-phase commit and manifest protocol for atomic bulk persisted ingestion (used by CBVault's transactional persisted PGN ingest path).
   - **Regression test:** `remediation_replace_preserves_analysis_kind_and_attributes_without_tag_leakage` (`78/78` workspace tests).
2. **Exact Codec Pins (`AMEND-DEPS-002`):**
   - Tightened `Cargo.toml` workspace pins from caret ranges to exact `flate2 = "=1.1.11"` and `ruzstd = "=0.9.1"`.
3. **Unconditional 1M Semantic Verification & Paired `3fe5b85d` Guardrail (`pgnvault_bench_cli.rs`, `scripts/qualify_paired_bench.sh`, `.github/workflows/qualify-paired-bench.yml`):**
   - Removed conditional `if "semantic_digest" in payload` bypass in `qualify_paired_bench.sh`.
   - Explicitly labeled `scan-reader-1m`, `stream-gzip-1m`, and `stream-zstd-1m` as `structural_partition` and added `stream-gzip-legal-1m` and `stream-zstd-legal-1m` asserting full 1M `moves2` semantic digests (`13812482564126984394`).
   - Added independent `pgn-reader+shakmaty` reparse verification of `canonical-1m` and `driver-scale-1m` exported passthrough output, plus whole-dataset logical `borrowed_mainline` semantic digest verification before edit (`1,000,000` games) and after cold reopen (`1,000,001` games including the intentional `1. e4` mutation).
   - Added same-host, same-toolchain 6-round interleaved `3fe5b85d` vs current candidate guardrail (`<=5%` p95 latency, `<=10%` RSS) on both x86-64 and ARM64 in the `100k` matrix.
4. **Historical Verified `ddcb9a35` Artifacts (Superseded by Current Candidate):**
   - CI Run `50872100685` (4/4 PASS), Paired 1M + 100k Run `50872100706` (4/4 PASS; 12/12 at 100k, 10/12 at 1M with disclosed `P0` skip loss `0.63x-0.93x` vs `pgn-reader` and `P2 resident` whole-process wall `0.99x` x64 / `0.88x` ARM64 vs `winapi` mmap).
   - Superseded tarballs: `pgnvault-core` `3da0a2d73ef558675a4b1553f908525db48d5d26dbace99c95e7995bdac3e30e`, `pgnvault-driver` `d6b36142d6bb9dc73d100be7cb20555f35dfbdeadaeae665feaaaa9aa7b60627`, `pgnvault` `aea32644928150421d1e5214b76fe990ed1a4a0c7a91fc6d847f4e28f8442531`.
   - `>=10M` scale/resource gate remains explicitly open for owner disposition (uncompressed ~10 GiB PGN / >40 GiB resident driver exceeds 16 GiB hosted runner bounds).

---

## 5. Final Release Wording, Corrected Benchmark Semantics & Owner Tradeoffs

- **Owner Acceptance & Release Scope (2026-12-24):** Approved for `PgnVault 0.1.0` (`e98cada547023eda8551da48f8f7cc7174e6a9f7`, CI `51556770279` **4/4 PASS**, paired benchmark `51556770297` **4/4 PASS**) and linked `CBVault 0.8.0` (`6b9dbdfbb19df74f4f0deda707ee3d8756207e96`, CI `51563404813` **10/10 PASS** incl. macOS ARM64). `>=10M`-game full driver qualification is **explicitly deferred to the `0.2.0` roadmap**; `1M` remains mandatory for `0.1.0`. CBVault `0.7.0` (`39bddee0`) is untouched.
- **Bounded Release Claim:** PgnVault `0.1.0` is **qualified on 1 million games, with reproducible mainline move parity and strong performance on specific measured workloads** (`P4` legal replay: **`1.40–1.42×` single-threaded** and `P8` **resident-input / chunked-visitor** parallel legal replay: **`2.90–4.28×` four-worker** versus the tested single-threaded `pgn-reader + shakmaty` reference on `lichess-1m`). No universal `"fastest"` claim, constant-memory parallel replay claim, or full-record equivalence from mainline-only digests is made.
- **Final Paired Benchmark Summary (Run `51556770297`, `e98cada5`):**
  - **44/48** paired speedup gates passed (`24/24` at `100k`: `12/12` ARM64 + `12/12` x64; `20/24` at `1M`: `10/12` ARM64 + `10/12` x64, where `P0` pure skip trails `pgn-reader`).
  - **Final `3fe5b85d` Guardrail (Run `51556770297`):** **21/24** pass — two ARM64 small RSS exceptions (`P0` and `P3`, `2.3 -> 2.6 MiB`, approx. `+256 KiB` each, `1.1065x`) and one ARM64 `P8` parallel-stats wall-time p95 outlier (`+13.77%`, `1.1377x`). Historical run `51459584243` (`9cc66458`, **20/24** guardrail pass; 4 exceptions: ARM64 `P8` `+9.16%`, ARM64 `compact B96 par` `+5.20%`, x64 `P0` `+5.42%`, x64 `P4` RSS `+10.28%` / `+440 KiB`) is retained strictly as **historical evidence**, not the final candidate's results.
- **Publication Order (Tag-Triggered After Credentials & Merge):** `pgnvault-core =0.1.0` -> `pgnvault-driver =0.1.0` -> `pgnvault =0.1.0` -> `cbvault 0.8.0` (after switching CBVault's git-pinned `pgnvault-*` dependencies to published `=0.1.0` registry versions, regenerating/validating `Cargo.lock`, and requalifying).
- **Consistent Comment Budget Enforcement (Incl. CRLF Chunk Splits):** `max_working_memory_bytes` and `max_comment_bytes` are enforced identically on both brace (`{...}`) and semicolon (`;...`) comments across `scan_partition`, `compute_stats`, `lex_record`, and `visit_pgn_reader` (`D-1`/`D`/`D+1` verified, including CRLF `\r | \n` chunk splits).
- **Certified Codec Legal Streams, RSS Distinction & Exact `3fe5b85d` Guardrail Semantics:**
  - `stream-gzip-legal-1m` and `stream-zstd-legal-1m` execute through production `CertifiedGzipReader` / `CertifiedZstdReader` (bounded legal visitor peak RSS **`3.8–6.2 MiB`** across `931,772,215` decoded bytes, `semantic_digest = 13812482564126984394`), distinct from **materialized structural partition** cells (`scan-reader-1m`, `stream-gzip-1m`, `stream-zstd-1m`: **`48.2–50.8 MiB`** peak RSS).
  - `baseline_guardrail_vs_3fe5b85` retains raw per-round observations (`base_rounds`, `cand_rounds`). Because historical baseline `3fe5b85d` emits no `moves2` semantic digest, the guardrail checks equal counts/fingerprint on both binaries and asserts the exact `moves2` semantic digest on the candidate.
- **Linked CBVault `0.8.0` Parity & Representative Timing (Non-Significant Single Timing):** All **25,000** reopened records match, passthrough bytes are identical (`24,726,594 B`), `realistic-25000.cbh` matches historical ChessBase SHA-256 `6e6eb235825d0d44891765b173333afeb48048a65b83cc3097ef66a168f13995`, canonical loss reporting is verified (`loss_unres=0`), `special-120` non-bracket tag diffs are `0` (`51` bracket-only in `.cbh`, `66` in `.2cbh`), and representative bulk timings (`legacy_bulk_ms=5103.23`, `pgnvault_bulk_ms=4703.43`) are not claimed as statistically significant speedups.

---

## 6. Pinned Non-Migrating Downstream Smoke Receipts

Neither downstream repository's git tree or `Cargo.toml` dependencies were modified or migrated for this qualification gate:

1. **PlyBridge (`caea864e9fcc7d4b378d088be590c8f5dd6f05bd`, branch `experiment/m2-direct-native-adoption`):**
   - Command: `cargo +1.97.1 test -p plybridge-conversion --test roundtrip`
   - Observed: **`11 passed; 0 failed`** (`real_native_roundtrip_and_golden_expectations`, `chess960_null_move_and_underpromotion_roundtrip`, `native_only_facts_remain_unsupported_even_with_loss_consent`, `partial_staging_failure_and_cancel_after_first_batch`, `malformed_unsupported_cancellation_and_conflict`, etc.).
2. **BlindBase (`e372b3f419c9f2eb4132b5adfd6c05c9f33bce72`, branch `main` — isolated external smoke against PgnVault candidate):**
   - Scenario: UTF-8 BOM + Hebrew/English `RecordKind::Analysis` repertoire with inter-tag `{...}` and `;...` comments before `[SetUp "1"]`/`[FEN ...]`, `Mutation::Replace` preserving `Analysis` + `Annotator`, passthrough BOM preservation, canonical export, and cold reopen.
   - Observed: `PASS blindbase-accessible-workflow-smoke games=2 inter_tag_fen_preserved=true analysis_preserved=true bom_preserved=true pass_bytes=770 canon_bytes=768`.
