## ADDED Requirements

### Requirement: Full native PGN and ChessDB feature contract
PgnVault SHALL expose the full qualified P0–P8 and Q0–Q4 contracts and a public capability matrix, preserve single GigaChess and ChessDB nominal identities, and document any standard/variant or representation limits without advertising unsupported behavior.

#### Scenario: Core and driver produce equivalent correct output
- **WHEN** independently generated fixtures exercise structural scan, tags, statistics, lexing, semantic replay, comments, NAGs, variations, writers, streaming and parallel execution
- **THEN** outputs SHALL match the published profile and oracle where applicable, and sequential and parallel results SHALL agree deterministically at equal policy.

#### Scenario: Query results survive acceleration
- **WHEN** the same corpus and supported query run with compact, checkpointed, full snapshot and applicable index/fallback paths
- **THEN** record reads, counts, pages, witness/variation scopes and opening rows/statistics SHALL match the shared reference or independent oracle; unsupported operations SHALL return the documented error.

### Requirement: Lossless and snapshot-correct PGN export
The full release SHALL export all active games at the selected generation without silently discarding supported game content, and leave the original PGN unchanged.

#### Scenario: Original and mutated records round trip
- **WHEN** original and inserted games are inserted, replaced or deleted and the selected snapshot is exported via either mode and reparsed
- **THEN** all active games SHALL have matching moves, start positions, results, supported tags, variations and annotation attachment semantics; deleted games SHALL be absent, untouched bytes SHALL meet the documented passthrough contract, and unrepresentable content SHALL cause an explicit error.

### Requirement: Durable atomic editing and idempotency
The production write interface SHALL provide durable, atomic and cancellable insert, replace and delete batches and durable receipt retention as documented; ephemeral writes SHALL NOT claim durability.

#### Scenario: Crash, reopen and retry around the commit boundary
- **WHEN** power-loss and process-failure fixtures interrupt writes, flushes or publication before or after the durable boundary
- **THEN** reopen SHALL yield either the previous generation or the complete committed generation, never a partial batch; acknowledged receipts SHALL survive. Identical keys SHALL recover retained receipts, changed requests SHALL conflict, concurrent or stale writers SHALL not overwrite one another, and precommit cancellation or invalid input SHALL leave no committed changes.

### Requirement: Bounded streaming and standard compression
Public streaming import/export SHALL support ordinary PGN, gzip and zstd for the documented container profiles under explicit memory, disk, input/output, nesting, cancellation and diagnostic budgets.

#### Scenario: Nonseekable, compressed and faulty streams
- **WHEN** arbitrary read chunking, standard compressed blocks/frames, multi-member input where supported, malformed/truncated data, decompression limits, cancellation and slow consumers are exercised
- **THEN** equal-policy results SHALL match plain input, or a typed diagnostic SHALL describe the failure; the documented resource limits SHALL hold and a failed write/import SHALL not return a successful durable receipt.

### Requirement: CBVault integration and execution-mode parity
PgnVault SHALL separate equivalence requirements per mode and qualify CBVault ingestion at equal work.

#### Scenario: Canonical output differs only in formatting
- **WHEN** canonical writing reorders tags, wraps lines or normalizes comment delimiters or NAG spelling
- **THEN** independent comparison SHALL accept only meaning-preserving changes; untouched passthrough SHALL separately match source bytes.

#### Scenario: Workers split, reuse an index or fall back
- **WHEN** sequential, OneShot and Preindexed process the same input/profile/options across worker counts
- **THEN** ordered results, spans, replay, annotations, statistics, diagnostics and coverage SHALL match; unsafe splits SHALL fall back without loss or duplication. CBVault exporter worker parity SHALL be verified separately from ingestion using the same ChessBase source and writer options.

#### Scenario: CBVault ingest compares equivalent output
- **WHEN** CBVault ingests identical PGN through its current parser and PgnVault with matching policy, durability and output
- **THEN** final readback SHALL agree on supported game content, annotation attachment, order and rejections before throughput qualifies; byte-copy or ChessBase export timing SHALL NOT substitute for this evidence.

### Requirement: Equal-work fastest qualification
Public performance claims SHALL be limited to preregistered workloads where the exact release artifacts meet independent correctness, budget and head-to-head performance gates.

#### Scenario: Paired benchmark review
- **WHEN** an independent reviewer checks the pinned matrix, equal-output receipts and x86-64/ARM64 paired results
- **THEN** every claimed primary cell SHALL beat all eligible comparators by the preregistered margin with 95% paired confidence above parity; regressions SHALL be disclosed, non-equivalent rows SHALL be excluded with reasons, and missing or failed evidence SHALL block the proposed claim and release pending owner decision.

### Requirement: Release artifact and downstream qualification
The full first release SHALL be reproducibly packaged, provenance-cleared, verified from clean consumers and explicitly authorized for publication.

#### Scenario: Candidate reaches release review
- **WHEN** packaging and the CBVault, BlindBase and PlyBridge smoke/round-trip paths are exercised for the same immutable candidate
- **THEN** checksums, shipped license/notice inventory, dependency resolutions, feature and platform tests, documented API scope, corrective path and independent release receipt SHALL agree; no tag or registry publish SHALL occur without owner approval.

### Requirement: Explicit PGN export profiles
The CBVault integration SHALL preserve the existing export default and expose canonical export as an explicit choice. Both generated profiles SHALL use the same decoded game data, without intermediate text conversion. Original-byte passthrough SHALL require retained original PGN.

#### Scenario: Binary source export
- **WHEN** CBVault exports CBH/2CBH without original PGN text
- **THEN** it SHALL generate the chosen profile, not claim passthrough; byte equivalence with ChessBase SHALL be claimed only for documented, verified version/options/fixture combinations.

#### Scenario: Both writers omit the same content
- **WHEN** generated exports are compared against each other and independent source evidence
- **THEN** missing representable content or incorrect annotation attachment SHALL fail even if both writers agree; unrepresentable or unknown content SHALL be diagnosed, or rejected in strict mode. The frozen canonical profile SHALL emit identical bytes for the same ordered records and options across workers and supported platforms.

### Requirement: Commit-time reopen budget enforcement
File-backed batch commits SHALL enforce the handle's active `ResourceBudget` and verify that every newly serialized record reopens identically under the handle's `ReplayConfig` before publishing `manifest.v1` or issuing a `CommitReceipt`.

#### Scenario: Over-budget write is rejected without receipt
- **WHEN** a caller submits an edit exceeding any active budget dimension (including a 65,537-byte `Event` tag under default 64 KiB limits, escaped tag expansion, comments, RAV depth, moves per record, or serialized record size)
- **THEN** the commit SHALL fail with `Error::ResourceLimit`, leave the previously acknowledged generation readable, and issue no success receipt (including on an idempotent retry).

### Requirement: Mandatory 1M-game semantic qualification gate
The `0.1.0` release candidate SHALL pass 1,000,000-game qualification on Linux x86-64 and ARM64 with complete semantic digests and diagnostic verification across parsing, replay, streaming plain/gzip/zstd, passthrough/canonical export, cold/warm driver queries, edit-export-reopen, and dense/messy/nonstandard-start fixtures, alongside the 100k regression tier and linked CBVault scale export and persisted-ingest parity.

#### Scenario: 1M-game semantic qualification passes across architectures
- **WHEN** the 1,000,000-game (`lichess-1m`) and 100,000-game (`lichess-100k`) paired qualification matrices run on Linux x86-64 and ARM64 with dense, messy, and Chess960/nonstandard-start fixtures
- **THEN** every semantic replay, compressed legal stream, independent canonical reparse, and cold-reopened driver export SHALL match the exact authoritative `moves2` semantic digests with zero oracle errors, paired regressions against the prior baseline SHALL be measured and disclosed, and any unmet `>=10M` scale gate SHALL remain explicitly open for owner disposition.
