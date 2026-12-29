# Changelog

All notable changes to PgnVault are documented in this file.

## [0.4.1]

### Added and fixed
- `write_pgn_header` writes a checked Header/Start and blank separator without inventing or validating absent body bytes. Existing callers retain their responsibility to validate original movetext and result before appending.
- Canonical Game, movetext, source and durable writers preserve legal single-line comments containing `}` via mandatory-newline semicolon spelling. Exact before/after/initial and nested variation attachment remains intact; unrepresentable multiline closing-brace comments and NUL are explicit failures.
- Additive `ChessBaseTagWriter::try_push_legacy_*` methods preserve valid historical styled bytes, repair malformed literal slash sequences and retain existing checked policy behavior.
- Exact GigaChess 0.6.1 registry dependency; single nominal identity with ChessDB and ChessDB Exec 0.5.0. Dependency notices and native/WASM locks updated.

### Performance
- Avoid duplicate move admission in checked Game emission; borrow validated header strings and remove redundant comment scans without relaxing validation or cancellation.
- Private projection-only board for validated native position-query replay. The first-mainline opening routines retain full-state replay; no hash-stale board escapes.
- Component evidence is preserved; consolidated same-commit release qualification and measured results govern release claims.

## [0.4.0] — 2026-12-28

### Added
- Explicit, finite publisher annotation policy (`PublisherDialect`) for owned, borrowed, streamed, replayed, indexed and canonical PGN. Evaluation symbols become their documented numeric NAGs; other admitted exact marks retain their text. Unknown SAN remains an error; arbitrary prose is not silently accepted.
- Bare movetext replay and full `Game` tree interchange from a caller-supplied valid board; shared checked fragment writer and exact source tag/body spans support native editing without synthesizing headers or duplicating the parser.
- Opt-in resident and read-only disk-sidecar queries bind the annotation policy to their replay identity; canonical writing preserves typed annotations, and original-byte passthrough remains exact.
- Explicit incomplete-game admission honors a valid header Result without conflating an actual terminated star with missing data. Castling aliases remain independently selectable.

### Compatibility
- Default strict paths, existing configuration literals and existing default sidecar fingerprints remain unchanged. The new `CommentStyle::Publisher` variant is an intentional minor-version API addition for exhaustive enum consumers.
- Opt-in dialect indexed databases require a matching fingerprint. Existing durable mutable workspaces retain the standard admission policy; dialect workspaces are read-only.
- See [Publisher dialect and fragment APIs](docs/PUBLISHER-DIALECT.md), including the bounded vocabulary and source-preserving editing contract.

## [0.3.2] — 2026-12-28

### Added
- Opt-in tolerant castling spelling (`0-0`, `0-0-0`, `o-o`, `o-o-o`) in semantic PGN replay, resident/disk database ingestion and canonical export. Strict default, GigaChess legality, suffix and null-move policies remain unchanged.
- Additive `CastlingNotation` and `read_pgn_games{_bytes}_with_castling_notation` entrypoints allow castling aliases without relaxing strict structural parsing. Canonical output always writes `O-O` / `O-O-O`. Existing tolerant disposable sidecars require rebuild; strict sidecar fingerprints are unchanged.

### Performance and verification
- Specialize the strict default replay policy once per game, eliminating per-move castling-alias and null-policy dispatch without duplicating the replay implementation.
- 126 workspace tests in default and all-feature configurations; [cross-platform CI](https://github.com/forceply/pgnvault/actions/runs/52272108273) 5/5; [package rehearsal](https://github.com/forceply/pgnvault/actions/runs/52272107056) verified byte-identical registry archives.
- [Paired qualification](https://github.com/forceply/pgnvault/actions/runs/52272110506): 44/48 competitive cells (four historical pure-skip tradeoffs at 1M); 24/24 100K regression guardrails after targeted x64 repeat, with ARM64 single-worker regression recovered. Both 1M independent canonical and driver-export reparses were exact.
- [Direct 0.3.0 comparison](https://github.com/forceply/pgnvault/actions/runs/52272108409), eight pairs over 100K games: x64 compact replay median +0.04% (1 worker) / +0.55% (4 workers); ARM64 +2.32% / +0.20% (positive means slower); unchanged memory and exact semantic digests. No claim of a speedup against 0.3.0. A further board-copy optimization was rejected as slower.
- [Release](https://github.com/forceply/pgnvault/releases/tag/v0.3.2) from immutable `80a9afdf59f10754ad64880544331a5fb3f42b98`; all three crates.io archives match the rehearsal and release checksums.

## [0.3.1]

### Fixed
- Shared `write_pgn_game` output now ends with a blank separator line using the configured LF or CRLF. Successive calls produce interoperable PGN collections for independent readers. No downstream framing workaround is needed; ChessBase-compatible and untouched passthrough writers remain unchanged.
- Release rehearsal derives its package version from the workspace manifest rather than a hardcoded tag.

## [0.3.0] — 2026-12-28

### Added
- **ForcePly ADR-001 Alignment:** Adopted ForcePly ADR-001 (`001-single-pgn-implementation.md`) across `AGENTS.md`, OpenSpec proposals, and `docs/ECOSYSTEM-INTEGRATION-0.3.0.md`.
- **Phase A — Checked Native Tag Fidelity (`pgnvault-core`):** Added `CheckedTagPolicy::{StrictCanonical, ChessBaseChecked}`, `NativeEmissionError::InvalidTag`, and `try_push_raw_tag` / `try_push_ascii_tag` / `try_push_escaped_tag` / `try_push_player_tag` / `try_push_tag_checked` / `try_push_tag_bytes_checked` with atomic rollback and zero ordinary hot-path allocations.
- **Phase B — Complete Shared PGN Interchange (`pgnvault-core` & `pgnvault-driver`):** Added `u16` NAGs (`NagPolicy::{StandardU8, ExtendedU16}`, `DiagnosticKind::NagOverflow`), analysis null moves (`NullMovePolicy::{Reject, AllowAnalysis}` for `--`/`Z0` over `gigachess::Move::NULL`), branch-local move-indicator validation (`MoveIndicatorPolicy::{Ignore, StrictBranchLocal}`, `DiagnosticKind::InvalidMoveIndicator`), `PgnVisitor::{wants_move_numbers, move_number}`, `AttachmentPoint::BeforeMove`, and `pgnvault_driver::interchange` (`PgnInterchangeConfig`, `StarResultMapping`, `read_pgn_games`, `read_pgn_games_bytes`, `write_pgn_game`). Verified `100%` exact `Game` parity vs. PlyByte at 25K annotated games (`2.88×` streaming read, `3.08×` byte-slice read, `2.23×` write).
- **Phase C — Disposable End-to-End Verified Disk-Backed Sidecar (`pgnvault-driver`, `PVIDX002`):** Added `DiskIndexedPgnDatabase`, `DiskIndexedPgnSession`, `DiskIndexConfig`, `DiskIndexBuildStats`, `DiskIndexError` (including `ConfigMismatch` and `UnsupportedVersion`), `build_disk_index`, `default_sidecar_path`, and `replay_config_fingerprint`.
  - Protects the entire sidecar payload (`[HEADER_LEN..EOF]`) and 256-byte header (`non_exact_count`, `config_fingerprint`, section bounds) with FIPS 180-4 SHA-256, pins open `Arc<File>` descriptors with lock-free positional I/O, and checks pinned OS file stamps plus bounded content seals before and after reads. Unix link-count decreases require full SHA-256 revalidation and shared stamp rebasing; unexplained changes fail closed. Full source fast hashes apply at <=512 KiB, and at <=4 MiB on non-Unix or within the Unix coarse-mtime window; otherwise use 12 KiB sampled probes and per-record checks. Requires immutable source files (see README).
  - Preserves exact ChessDB three-valued query semantics (`Truth::{Yes, No, Unknown}`) and left-to-right ordered short-circuit error propagation across `SearchCount`, `QueryPages`, `QueryWitnesses`, `OpeningStatistics`, `OpeningRows`, `OpeningCount`, and `PreparedOpeningExplorer`, including when position candidate pruning meets undecodable metadata (`non_exact_count > 0`).
  - Earlier 0.3.0 qualification at 100K and 1M games (before the final stamp-transition fix) (`43.3 MiB` peak RSS vs. `2,395.5 MiB` resident = `55.3×` less RAM; `18.24 ms` vs. `993.44 ms` = `54.5×` faster selective exact position search; `49.00 ms` vs. `116.14 ms` = `2.37×` faster 3VL `NOT(ECO=...)`; `2,598.4 ms` verified open at 1M). 10M disk-index qualification is explicitly deferred and kept separate from 10M bounded `pgnvault-core` streaming.

### Fixed
- **Pinned snapshot invalidation:** Revalidate and rebaseline genuine unlink transitions only after exact source/sidecar SHA-256 verification; reject unexplained hard-link changes and timestamp-preserving edits in full-seal scope. Regression tests cover the independently reproduced 658 KB stale metadata count, retained original descriptors across replacement, cloned handles, and restored timestamps.
- **Lexical Progress & Delimiter Hardening (`pgnvault-core`):** Added `DiagnosticKind::UnexpectedDelimiter`, fixed zero-advance / empty-SAN loops and move-budget burn in both `lex_record` and `visit_record_normalized` for termination markers inside RAVs (`*`, `1-0`, `0-1`, `1/2-1/2`) and stray `]`, `}`, `"` delimiters, added `CancelToken` checks and `UnclosedVariation` reporting at end-of-record, and aligned `stream_visit.rs` cold delimiter/EOF handling.
- **Resident `InMemoryMetadataIndex` (`pgnvault-driver`):** Aligned folded exact text keys (`White`, `Black`, `Event`, `Site`, `ECO`) with `chessdb::text::fold_into`, and bypassed candidate pruning when undecodable/unsupported rating, score, or `EcoCode` facts exist so `QueryError::Undecodable` propagates identically to full authoritative evaluation.

### Final release qualification
- Exact release candidate `a786749627c198a305ad579e314a74118ea02e58`: 122 local workspace tests, successful same-revision cross-platform CI ([52246007569](https://github.com/forceply/pgnvault/actions/runs/52246007569)), archive rehearsal ([52246002161](https://github.com/forceply/pgnvault/actions/runs/52246002161)), and paired qualification ([52245998707](https://github.com/forceply/pgnvault/actions/runs/52245998707)). Initial paired matrix 45/48; 1M semantic oracle reparse zero errors.
- Final 100K x86-64 compact Board96 single-thread and parallel timing exceptions (median +6.3% and +3.3%; p95 +10.5% and +7.4%) accepted by owner on 2026-12-28. ARM64 targeted rerun passed all 12 guardrails; overall final guardrails 22/24. The final correction affected disk-index correctness, not the core parsing tree.
- 10M bounded streaming is qualified separately; 10M disk-index and resident database use are not qualified.

## [0.2.0] — 2026-12-26

### Added
- **High-Performance Native PGN Writer (`pgnvault-core` `0.2.0`, MSRV `1.88`):** Added `NativePgnWriter`, `ChessBaseTagWriter`, `FusedChessBaseSink` (direct mainline emission with zero-replay branch pivot, deferred `[PlyCount "0"]` patching, atomic rollback), `TreeChessBaseSink`, `CanonicalMovetextEmitter`, `NativeOutputProfile` (`OriginalPassthrough`, `Canonical`, `ChessBaseCompatible`), `NativeEmissionBudget`, and `NativeEmissionError` (`#![forbid(unsafe_code)]`, zero `chessdb*`/`cbvault*` dependencies, verified 0 hot-path heap allocations across 1,000 warmed plain and annotated games).
- **Single-Pass Reusable Comment Arena (`pgnvault-core`):** Added `NativeAnnotationArena` supporting both `StoredOrder` and `EmissionOrder` with O(1) position lookup, bitmask-gated emission, NAG-only fast path, inline decimal formatting, and bulk byte-slice formatting.
- **Shared Lexical Boundary Splitting (`pgnvault-core`):** Added `split_game_ranges` and `split_games` backed by `scan_partition` with token-aware fallback for NUL-bearing malformed inputs.
- **Driver Streaming Canonical Adaptation (`pgnvault-driver` `0.2.0`, MSRV `1.89`):** Adapted `format_playable_record_pgn` to stream tags and movetext directly through `push_canonical_tag_bytes` and `CanonicalMovetextEmitter` with split before/after SAN.
- **MSRV Split & MIT Provenance Bundling:** Qualified `pgnvault-core` and default `pgnvault` on Rust `1.88` while keeping `pgnvault-driver` on Rust `1.89`; bundled verbatim MIT notices (`CBVault-MIT.txt`, `oschess-cb-bridge-MIT.txt`) and updated `THIRD_PARTY_NOTICES.md` and `docs/provenance.md`.

### Qualified Performance & Scale Evidence
- **Native PGN Emission (hosted 7-pair CBVault qualification, run `51977347213`, 392 raw observations across 28 cells vs. published CBVault `0.7.0`):**
  - 1M regular games (`realistic-1000000`, 4 primary cells): geometric wall-time reduction **23.46% on x86-64** (`1.31×`) and **30.22% on ARM64** (`1.43×`), with `4/4` primary cells CI95-supported ≥ 5% on both architectures.
  - 100K richly annotated games (`rich-100000`): **33.48%–51.47%** wall-time reduction across tested cells, up to **2.06×** speedup.
  - Byte-identical ChessBase-style PGN output to published CBVault `0.7.0` on tested corpora (`failures = 0`); peak RSS increase within **1.58%**.
- **PgnVault 0.1 Parsing & Replay Regression Matrix (hosted run `51974525944`):** `44/48` paired speedup gates pass (`24/24` at 100k, `20/24` at 1M) with exact `moves2` semantic digests and `pgn-reader + shakmaty` oracle reparse verification. The 4 pure-skip (`P0`) losses vs. `pgn-reader` at 1M (`0.69×/0.61×` x86-64, `0.83×/0.93×` ARM64) are unchanged from `0.1.0` and explicitly disclosed.
- **10M Bounded Streaming vs. 1M Resident Driver (reported separately):** 10M bounded streaming (`scan_partition_reader_with_observer` `727k/s`, `CertifiedGzipReader` `166k/s`, `CertifiedZstdReader` `173k/s`, `visit_pgn_reader` `192k/s`, `NativePgnWriter` `666k/s`) is qualified at ~2.5–3.7 MiB overhead (`0` errors). Resident `pgnvault-driver` (`PgnDatabase`) remains **1M-qualified** (`1,497 B` live / `3,131 B` peak per game at 100k → `~13.9 GiB` live / `~29.2 GiB` peak projected at 10M).

## [0.1.0] — 2026-12-25

### Added
- **`pgnvault-core` (`P0`–`P8`):** Native pure-Rust (`#![forbid(unsafe_code)]`) PGN structural scanner, tag extractor, 7-counter statistics, `Raw`/`Normalized` lexer, strict Edwards 1994 SAN resolver (`REQ-GC-01`) over `gigachess =0.6.0`, mainline + nested RAV semantic replay with legal-only EP `Board96` canonicalization and Chess960 support, `PassthroughWriter` and `CanonicalWriter`, bounded rolling-window streaming scanner (`scan_partition_reader_with_observer`), single-pass `PgnVisitor` (`visit_pgn_bytes`/`visit_pgn_reader`), and deterministic parallel `OneShot`/`Preindexed` execution carrying `PartitionSummary::scan_report` with speculative-split verification, exact fallback parity on malformed inputs, and execution-path tracing (`parallel_stats_with_trace`, `parallel_replay_with_trace`).
- **Standard Compression (`P7`):** Vetted pure-Rust permissive codecs (`flate2` `rust_backend`/`miniz_oxide` and `ruzstd` `std`+`hash`) with `CertifiedGzipReader`, `CertifiedZstdReader`, and `CompressionLimits` (stored/fixed/dynamic/multi-member gzip with single-member trailing-byte rejection; raw/RLE/compressed/multi-frame/skippable zstd; CRC32/ISIZE and xxHash64 checksum verification; decompressed-byte and window-size caps).
- **`pgnvault-driver` (`Q0`–`Q4`):** Direct PGN `ChessDB` driver over `chessdb =0.5.0` and `chessdb-exec =0.5.0` supporting `Compact`, `Checkpointed`, and `FullSnapshots` snapshot policies, in-memory metadata/ECO pruning, native annotations/variations, opening explorer, and prepared opening explorer.
- **Lossless Snapshot Export:** Complete snapshot-aware passthrough and canonical exports (`export_passthrough_for_snapshot`, `export_passthrough_to_writer`, `export_canonical_for_snapshot`, `export_canonical_to_writer`) anchoring the file-owned leading prefix (BOM, `%` escape lines, leading trivia) to the immutable original source bytes so passthrough survives `delete-all → insert` independently of reopening (empty export while zero active records exist). Preserves accepted non-empty tag text verbatim without trimming so live committed records match reopened snapshots, materializes implicit `[Variant "Chess960"]` tags on live records, and rejects non-round-trippable values prior to writing (`Score::BothLost`, empty `STR`/`ECO`/`Annotator`/`Source`, exact STR `"?"`, `WhiteElo`/`BlackElo` `0`, numeric `Entity.id`, `attributes.round`, structured `attributes.eco`, CRLF comments, conflicting `Variant`/Chess960 tags, illegal moves, `before`-move comments, and unknown `PgnVaultRecordKind` values).
- **File-Backed Lock-Coordinated Durability & Persisted Idempotency:** Two-phase workspace protocol (`open_path`, `open_with_workspace`, `open_with_workspace_config`, `gen-<G>.pgn` + SHA-256-checksummed `manifest.v1` + OS shared/exclusive `write.lock`) keeping the original `.pgn` file immutable, with `replace_via_backup` preserving any sole surviving `manifest.v1.bak` across replacement/retry failures, `Error::Corrupt` on invalid UTF-8 in `manifest.v1` or `manifest.v1.bak`, exclusive-lock-only orphan sweeping, full-payload SHA-256 idempotency fingerprints, FIFO receipt retention, strict read-snapshot isolation, and read-only enforcement on memory-only handles. Scoped to process-crash and fault-injection recovery (no unproven hardware power-loss durability claim).
- **Bounded Reader Ingestion:** `PgnDatabase::from_reader` (64 MiB default cap) and `from_reader_bounded` returning `Error::ResourceLimit` / `Error::Cancelled`.
- **Packaging & Provenance:** Publishable manifests for `pgnvault-core`, `pgnvault-driver`, and `pgnvault` (MSRV `1.89`, exact internal `=0.1.0` version+path edges, bundled `LICENSE`, crate-scoped `THIRD_PARTY_NOTICES.md`, and `licenses/*`; `pgnvault-testkit` remains private `publish = false`).
- **Commit-Time Reopen Budget Guard & Direct Canonical Formatting:** File-backed batch commits enforce all active `ResourceBudget` limits and verify serialized reopen round-trip under `ReplayConfig` before publishing `manifest.v1` or issuing any receipt (`Error::ResourceLimit`, including on idempotent retries). Exposed `pgnvault_driver::{format_playable_record_canonical, format_game_canonical}` for direct zero-intermediate-text canonical export from decoded ForcePly records (used by linked CBVault `--profile canonical`), and hardened `split_symbolic_nag` against multi-byte UTF-8 boundary slicing.
- **Commit-Time Reopen Budget Enforcement:** File-backed commits validate every active `ResourceBudget` dimension (including default 64 KiB tag-value limits, escaped tags, comments, RAV depth, moves/record, and serialized record size) and verify reopening under the handle's `ReplayConfig` before publishing `manifest.v1` or persisting any `CommitReceipt`.
- **Direct Canonical Formatting API:** Added `pgnvault_driver::format_playable_record_canonical` and `format_game_canonical` so downstream ForcePly drivers (including CBVault's opt-in canonical export profile) serialize decoded records directly without intermediate PGN rendering or reparse.
- **Room 2 Provenance & 1M Semantic Qualification:** Added `docs/cleanroom/ROOM2-PROVENANCE-AND-ORACLE-RECEIPT-20261221.md` and extended paired x86-64/ARM64 qualification (`scripts/qualify_paired_bench.sh`, `.github/workflows/qualify-paired-bench.yml`) to cover both `lichess-1m` (mandatory 1M gate with full `moves2` semantic digests, gzip/zstd streaming, passthrough/canonical export, `driver-scale` cold/warm queries + edit/export/reopen, and dense/messy/nonstandard fixtures) and `lichess-100k` regression tier.
- **Record-Kind Preservation on Replace & Bulk Durable Commits:** `Mutation::Replace` now preserves compatible PGN-representable attributes (`kind`, `annotator`, `source`) instead of degrading `RecordKind::Analysis` to `Game`, explicitly rejects non-PGN-representable attribute loss, and exposes `PgnDatabase::{commit_bulk_batch, commit_bulk_idempotent}` over the same single durable manifest protocol. Exact codec pins (`flate2 =1.1.11`, `ruzstd =0.9.1`) applied.
