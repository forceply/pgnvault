# PgnVault

ForcePly-native, pure-Rust (`#![forbid(unsafe_code)]`), MIT-licensed PGN processing core and direct `ChessDB` driver built over `gigachess =0.6.0` (`Board96` and canonical 16-bit `moves2`) and `chessdb =0.5.0` / `chessdb-exec =0.5.0`.

PGN remains the authoritative interchange format. Untouched source bytes are never mutated; optional indexes are disposable, and file-backed durable writes use an adjacent workspace with atomic manifest publication rather than inventing a proprietary replacement database format.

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
| `P0` | Lossless contiguous structural partition (BOM, `%` escape lines, gaps, CRLF) | `pgnvault_core::scan_partition`, `scan_partition_with_observer`, `visit_pgn_bytes` |
| `P1` | Tag extraction preserving input order + `LastWins` / `FirstWins` / `ErrorOnDuplicate` | `pgnvault_core::extract_record_tags`, `select_tag_value` |
| `P2` | Seven-counter statistics (`records`, `tags`, `san`, `nags`, `comments`, `variations`, `results`) | `pgnvault_core::compute_stats`, `count_record_stats` |
| `P3` | `LexMode::Raw` and `LexMode::Normalized` lexical projection, symbolic NAG splitting (`!`..`?!` -> `$1`..`$6`), CRLF/UTF-8/NUL diagnostics | `pgnvault_core::lex_record`, `visit_record_normalized` |
| `P4` / `P5` | Strict Edwards 1994 SAN (`REQ-GC-01`), legal-only EP `Board96` canonicalization, Standard & Chess960 (`SetUp`/`FEN`), arbitrarily nested RAV trees, deterministic annotation attachments | `pgnvault_core::replay_pgn`, `replay_record`, `resolve_san_strict` |
| `P6` | Byte-exact `PassthroughWriter` and Edwards 1994 §9 `CanonicalWriter` (STR order, canonical SAN, numeric `$N`, wrapping, strict error propagation) | `pgnvault_core::writer::{PassthroughWriter, CanonicalWriter}` |
| `P7` | Bounded streaming (`scan_partition_reader`, `visit_pgn_reader`), 8-dimension `ResourceBudget`, cooperative `CancelToken`, certified gzip (`flate2`/`miniz_oxide`, stored/fixed/dynamic/multi-member) and zstd (`ruzstd`, raw/RLE/compressed/multi-frame/skippable/checksum) with `CompressionLimits` | `pgnvault_core::source::*` |
| `P8` | Deterministic parallel `OneShot` and `Preindexed` execution (bit-identical across `1`, `4`, and `max` workers with verified speculative splits and automatic fallback) | `pgnvault_core::parallel::{parallel_stats, parallel_replay}` |
| `Q0`–`Q4` | Direct `ChessDB` driver over `Compact`, `Checkpointed { every_plies }`, and `FullSnapshots` policies; metadata/position/annotation/variation queries, opening explorer, prepared explorer, snapshot-aware streaming exports, and file-backed durable/idempotent batch commits | `pgnvault_driver::PgnDatabase`, `PgnSession` |

## Supported Input, Limits & Explicit Rejections

- **Supported input:** UTF-8 PGN (with optional offset-0 UTF-8 BOM, LF or CRLF, column-1 `%` escape lines, `{...}` and `;...` comments, numeric `$0`–`$255` and symbolic `!`..`?!` NAGs, arbitrarily nested RAVs, Standard and Chess960 `SetUp`/`FEN`), plus gzip (RFC 1952) and Zstandard (RFC 8878) streams.
- **Explicit error behavior:** NUL (`0x00`) always fails in both `Strict` and `Tolerant` modes. `ParseMode::Strict` rejects invalid UTF-8, `[FEN]` without `[SetUp "1"]`, malformed/ambiguous/illegal SAN, and invalid check/mate suffixes without fabricating output.
- **Explicit serializer rejections:** On batch write/export, `pgnvault-driver` explicitly rejects unrepresentable records instead of silently dropping data—including illegal moves, control characters/newlines in tag values, `}` or NUL in brace comments, NAG > 255, programmatic `before`-move comments (`Error::Unsupported`), and non-PGN `RecordAttributes` (`names`, `author`, `subround`, `time_controls`, `provenance`, `additional`).
- **Default resource budgets:** `ResourceBudget::default()` caps tags/record (`1,024`), tag name (`256 B`), tag value (`64 KiB`), comment (`1 MiB`), RAV depth (`64`), moves/record (`16,384`), working memory (`4 MiB`), and stream buffer (`64 KiB`). `CompressionLimits::default()` caps decompressed bytes (`512 MiB`) and zstd window (`8 MiB`). `PgnDatabase::from_reader` defaults to `64 MiB` (`from_reader_bounded` configures any cap).

## Durability, Source Immutability & Recovery

- **Memory-only handles** (`PgnDatabase::from_bytes`, `from_reader`) are strictly read-only: `max_batch_size()` returns `None`, durable writer profiles are not advertised, and write calls return `Error::ReadOnly`. They never issue false durable receipts.
- **File-backed handles** (`PgnDatabase::open_path`, `open_with_workspace`, `open_with_workspace_config`) never modify the original `.pgn` file. Commits execute under a cross-process OS advisory lock (`<workspace>/write.lock`) using a two-phase protocol:
  1. Serialize the complete active snapshot PGN to `gen-<G>.pgn.tmp.*`, `sync_all()`, and atomically rename to `gen-<G>.pgn`.
  2. Write a SHA-256-checksummed `manifest.v1.tmp.*` (recording source SHA-256, generation, active PGN digest, stable `GameId` slot mapping, and FIFO-bounded idempotency receipts with full-payload SHA-256 fingerprints), `sync_all()`, and atomically replace `manifest.v1` + directory fsync.
- Crashes before `manifest.v1` replacement leave the previous generation intact and orphan temporary files are swept on reopen. Tampering with `manifest.v1`, `gen-<G>.pgn`, or the original `.pgn` fails closed with `Error::Corrupt`.
- Read sessions (`PgnDatabase::read`) capture an immutable snapshot view (`snapshot`, `records`, `metadata_index`, `board96_anchors`) atomically so concurrent commits never leak into in-flight reads.

## Feature Flags & MSRV

- **MSRV:** Rust `1.89` (Edition 2024; required for stabilized `std::fs::File::lock`).
- **Features:** `driver` (on `pgnvault`, enables `pgnvault-driver`), `pext` (forwards to `gigachess/pext`), `replay-foundation` (forwards to `gigachess/replay-foundation`).

## Verification & Performance Evidence

Qualification receipts, independent parity checks, cross-platform CI results, and paired x86-64 / ARM64 equal-work benchmark evidence (including raw uncertainty intervals, peak RSS, and any disclosed regressions or exclusions) are recorded in [`docs/qualification/RELEASE-QUALIFICATION-RECEIPT.md`](docs/qualification/RELEASE-QUALIFICATION-RECEIPT.md).

PgnVault makes **no universal "fastest PGN library" claim**; any performance comparison is strictly scoped to the verified candidate revision, platforms, corpora, equal-work parity gates, and comparator versions documented in the qualification receipt.

## License & Provenance

MIT License — see [`LICENSE`](LICENSE) and [`THIRD_PARTY_NOTICES.md`](THIRD_PARTY_NOTICES.md). Zero copyleft runtime dependencies; zero `unsafe` code across workspace crates.
