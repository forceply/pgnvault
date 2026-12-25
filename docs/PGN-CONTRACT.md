# PgnVault technical contract

ForcePly-native, pure-Rust (`#![forbid(unsafe_code)]`), MIT-licensed PGN processing core and direct `ChessDB` driver built over `gigachess =0.6.0` (`Board96` and canonical 16-bit `moves2`) and `chessdb =0.5.0` / `chessdb-exec =0.5.0`.

PGN remains the authoritative interchange format. Untouched source bytes are never mutated; optional indexes are disposable, and file-backed durable writes use an adjacent workspace with lock-coordinated two-phase manifest publication rather than inventing a proprietary replacement database format.

## Crates

| Crate | Purpose | Dependencies |
|---|---|---|
| `pgnvault-core` | Native PGN scanner, tag extractor, 7-counter stats, raw/normalized lexer, strict Edwards 1994 SAN & RAV replay, passthrough/canonical writers, bounded streaming, gzip/zstd codecs, and deterministic parallel execution (`P0`–`P8`) | `gigachess =0.6.0`, `flate2` (`rust_backend`), `ruzstd` (`std`, `hash`) — zero `chessdb` or `cbvault` dependency |
| `pgnvault-driver` | Direct PGN `ChessDB` driver (`Q0`–`Q4`): `RecordBrowse`, `RecordRead`, `BorrowedHeader`/`Mainline`/`Variations`, `QueryPages`, `QueryWitnesses`, `SearchCount`, `OpeningStatistics`/`Rows`/`Count`, `PreparedOpeningExplorer`, snapshot-aware lossless exports, and file-backed `DurableBatchWriter` / `IdempotentBatchWriter` | `pgnvault-core`, `gigachess =0.6.0`, `chessdb =0.5.0`, `chessdb-exec =0.5.0` |
| `pgnvault` | Facade crate re-exporting `pgnvault-core` (and `pgnvault-driver` behind optional `driver` feature) | `pgnvault-core`, optional `pgnvault-driver` |

`pgnvault-testkit` is kept private (`publish = false`) inside the repository workspace.

## Capability & Profile Matrix

| Profile | Contract | Implementation |
|---|---|---|
| `P0` | Lossless contiguous structural partition (BOM, `%` escape lines, gaps, CRLF), carrying full `scan_report: CoverageReport` on `PartitionSummary` | `pgnvault_core::scan_partition`, `scan_partition_with_observer`, `visit_pgn_bytes` |
| `P1` | Tag extraction preserving input order + `LastWins` / `FirstWins` / `ErrorOnDuplicate` | `pgnvault_core::extract_record_tags`, `select_tag_value` |
| `P2` | Seven-counter statistics (`records`, `tags`, `san`, `nags`, `comments`, `variations`, `results`) | `pgnvault_core::compute_stats`, `count_record_stats` |
| `P3` | `LexMode::Raw` and `LexMode::Normalized` lexical projection, symbolic NAG splitting (`!`..`?!` -> `$1`..`$6`), CRLF/UTF-8/NUL diagnostics | `pgnvault_core::lex_record`, `visit_record_normalized` |
| `P4` / `P5` | Strict Edwards 1994 SAN (`REQ-GC-01`), legal-only EP `Board96` canonicalization, Standard & Chess960 (`SetUp`/`FEN`), arbitrarily nested RAV trees, deterministic annotation attachments | `pgnvault_core::replay_pgn`, `replay_record`, `resolve_san_strict` |
| `P6` | Byte-exact `PassthroughWriter` and Edwards 1994 §9 `CanonicalWriter` (STR order, canonical SAN, numeric `$N`, wrapping, strict error propagation) | `pgnvault_core::writer::{PassthroughWriter, CanonicalWriter}` |
| `P7` | Bounded streaming (`scan_partition_reader`, `visit_pgn_reader`), 8-dimension `ResourceBudget`, cooperative `CancelToken`, certified gzip (`flate2`/`miniz_oxide`, stored/fixed/dynamic/multi-member, single-member trailing-byte rejection) and zstd (`ruzstd`, raw/RLE/compressed/multi-frame/skippable/checksum) with `CompressionLimits` | `pgnvault_core::source::*` |
| `P8` | Deterministic parallel `OneShot` and `Preindexed` execution (bit-identical stats, replay records, and `CoverageReport` across `1`, `4`, and `max` workers, carrying `PartitionSummary::scan_report` and falling back cleanly on split-verification or structural errors) | `pgnvault_core::parallel::{parallel_stats, parallel_replay, parallel_stats_with_trace, parallel_replay_with_trace}` |
| `Q0`–`Q4` | Direct `ChessDB` driver over `Compact`, `Checkpointed { every_plies }`, and `FullSnapshots` policies; metadata/position/annotation/variation queries, opening explorer, prepared explorer, snapshot-aware streaming exports, and file-backed durable/idempotent batch commits | `pgnvault_driver::PgnDatabase`, `PgnSession` |

## Supported Input, Limits & Explicit Rejections

- **Supported input:** UTF-8 PGN (with optional offset-0 UTF-8 BOM, LF or CRLF, column-1 `%` escape lines, `{...}` and `;...` comments, numeric `$0`–`$255` and symbolic `!`..`?!` NAGs, arbitrarily nested RAVs, Standard and Chess960 `SetUp`/`FEN`), plus gzip (RFC 1952) and Zstandard (RFC 8878) streams.
- **Duplicate tags:** Core tag extraction preserves every occurrence in input order. Logical `PgnDatabase` projection defaults to `DuplicateTagPolicy::LastWins`; configure `DuplicateTagPolicy::ErrorOnDuplicate` to reject ambiguous duplicate tags explicitly.
- **Verbatim tag text, STR sentinel & reserved tags:** Accepted non-empty STR text fields (`Event`, `Site`, `Round`, `White`, `Black`) and optional text fields (`ECO`, `Annotator`, `Source`) are preserved verbatim without trimming so committed records match reopened snapshots. Per Edwards 1994 §9, exact `"?"` in STR text fields maps to `None` on parse and `None` serializes as `"?"`; exact `Some("?")` or empty `Some("")` values are rejected on write. `PgnVaultRecordKind` is a reserved persistence tag accepting `Game` or `Analysis` (unknown values fail closed with `Error::Invalid`).
- **Explicit error behavior:** NUL (`0x00`) always fails in both `Strict` and `Tolerant` modes. `ParseMode::Strict` rejects invalid UTF-8, `[FEN]` without `[SetUp "1"]`, malformed/ambiguous/illegal SAN, and invalid check/mate suffixes without fabricating output.
- **Explicit serializer rejections (validated before writing):** On batch write/export, `pgnvault-driver` rejects values that cannot round-trip cleanly instead of silently dropping or normalizing them—including illegal moves, `Score::BothLost` (`0-0`, `Error::Unsupported`), empty `STR`/`ECO`/`Annotator`/`Source`, `WhiteElo`/`BlackElo` `Fact::Value(0)`, numeric `Entity.id`, `attributes.round`, structured `attributes.eco`, control characters/newlines in tag values, CRLF or `}` or NUL in brace comments, NAG > 255, conflicting `Variant`/Chess960 tags, programmatic `before`-move comments (`Error::Unsupported`), and non-PGN `RecordAttributes` (`names`, `author`, `subround`, `time_controls`, `provenance`, `additional`).
- **Default resource budgets & commit-time reopen guard:** `ResourceBudget::default()` caps tags/record (`1,024`), tag name (`256 B`), tag value (`64 KiB`), comment (`1 MiB`), RAV depth (`64`), moves/record (`16,384`), working memory (`4 MiB`), and stream buffer (`64 KiB`). File-backed batch commits enforce the handle's active `ResourceBudget` and verify serialized reopen round-trip under `ReplayConfig` before publishing `manifest.v1` or issuing a receipt (rejecting over-budget edits such as a 65,537-byte `Event` tag with `Error::ResourceLimit`). `CompressionLimits::default()` caps decompressed bytes (`512 MiB`) and zstd window (`8 MiB`). `PgnDatabase::from_reader` intentionally caps buffered stream ingest at `64 MiB` (`DEFAULT_MAX_READER_BYTES`); for corpora above `64 MiB` (such as 1M-game PGN archives), use `PgnDatabase::open_path` / `open_with_workspace`, `PgnDatabase::from_reader_bounded`, or `pgnvault_core` streaming APIs (`visit_pgn_reader`, `scan_partition_reader`, `scan_gzip_stream_with_limits`, `scan_zstd_stream_with_limits`).

## Passthrough Splice Contract, Durability & Recovery

- **Passthrough splice contract:** Untouched databases export byte-for-byte identical original bytes. After mutations, the file-owned leading prefix from the original immutable source (offset-0 UTF-8 BOM, pre-record `%` escape lines, leading trivia) is preserved whenever at least one active record exists—including after `delete-all → insert`, with or without reopening between operations (export is empty while zero active games exist). Untouched original records preserve their exact trimmed bytes and adjacent inter-record gaps; mutated/inserted records serialize canonically with `\n\n` boundaries; trailing file bytes are preserved verbatim when the original final record remains untouched at the end, and otherwise normalized to a single trailing `\n`.
- **Memory-only handles** (`PgnDatabase::from_bytes`, `from_reader`) are strictly read-only: `max_batch_size()` returns `None`, durable writer profiles are not advertised, and write calls return `Error::ReadOnly`. They never issue durable receipts.
- **File-backed handles** (`PgnDatabase::open_path`, `open_with_workspace`, `open_with_workspace_config`) never modify the original `.pgn` file. Opens acquire a shared OS lock (`File::lock_shared()` on `<workspace>/write.lock`) and never delete workspace files. Commits acquire an exclusive OS lock (`File::lock()`) and run a two-phase write protocol:
  1. Serialize the complete active snapshot PGN to `gen-<G>.pgn.tmp.*`, call `sync_all()`, and rename to `gen-<G>.pgn`.
  2. Write a SHA-256-checksummed `manifest.v1.tmp.*` (recording source SHA-256, generation, active PGN digest, stable `GameId` slot mapping, and FIFO-bounded idempotency receipts with full-payload SHA-256 fingerprints), call `sync_all()`, replace `manifest.v1` (+ workspace directory `sync_all()` on Unix), and sweep superseded `*.tmp.*` / `gen-*.pgn` / `gen-*.pgn.bak` / `manifest.v1.bak` (only when `manifest.v1` exists) strictly under the exclusive write lock.
- **Windows backup-replace preservation & invalid UTF-8:** On Windows replace fallback, a sole surviving `manifest.v1.bak` is never deleted during replacement or retry failures; if `manifest.v1` is absent and `manifest.v1.bak` is present, reopen recovers the last acknowledged generation from `manifest.v1.bak`. Invalid UTF-8, bad checksums, or missing/mismatched digests in `manifest.v1`, `manifest.v1.bak`, `gen-<G>.pgn`, or the original `.pgn` fail closed with `Error::Corrupt`.
- **Durability scope note:** Recovery is verified against process-interruption, fault-injection, and OS replacement-failure tests on Linux, macOS, and Windows CI. File writes invoke `sync_all()` (plus directory `sync_all()` on Unix; Windows does not perform portable directory `fsync` here). Hardware power-loss durability has not been experimentally demonstrated and is not claimed.
- **Read-snapshot isolation:** Read sessions (`PgnDatabase::read`) capture an immutable snapshot view (`snapshot`, `records`, `metadata_index`, `board96_anchors`) atomically so concurrent commits never leak into in-flight reads.

## Feature Flags & MSRV

- **MSRV:** Rust `1.89` (Edition 2024; required for stabilized `std::fs::File::lock` / `lock_shared`).
- **Features:** `driver` (on `pgnvault`, enables `pgnvault-driver`), `pext` (forwards to `gigachess/pext`), `replay-foundation` (forwards to `gigachess/replay-foundation`).

## Verification & Performance Evidence

Qualification receipts, Room 2 provenance/oracle reconciliation, independent parity checks, cross-platform CI results, and measured Linux x86-64 / ARM64 benchmark tables (including raw uncertainty intervals, p95 latency, peak RSS, and disclosed limitations/exclusions) are maintained in `docs/qualification/RELEASE-QUALIFICATION-RECEIPT.md` and `docs/cleanroom/ROOM2-PROVENANCE-AND-ORACLE-RECEIPT-20261221.md` in the repository (`forceply/pgnvault`).

Release `0.1.0` is qualified on 1 million games (`lichess-1m` plus `lichess-100k` on Linux x86-64 and ARM64), with reproducible mainline move parity (`moves2` semantic digests — not complete-record equality from a `moves2` digest alone), `1.40–1.42×` single-threaded and `2.90–4.28×` four-worker resident-input legal replay versus the tested single-threaded `pgn-reader + shakmaty` reference on 1M games, alongside dense-annotation, messy-input, and nonstandard-start fixtures and linked CBVault `0.8.0` export/ingest parity. Full `≥10M`-game driver qualification is explicitly deferred to the `0.2.0` roadmap; PgnVault makes no universal "fastest PGN library" claim.

## License & Provenance

MIT License — see `LICENSE` and `THIRD_PARTY_NOTICES.md` bundled in each crate package (repository: `forceply/pgnvault`). Zero copyleft runtime dependencies; zero `unsafe` code across workspace crates.
