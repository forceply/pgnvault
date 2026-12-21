## Why

PgnVault's native parser and ChessDB driver are merged, but green CI is not a release qualification. At `30eb4ba84f10231552062c5c2117ab8831e83b04`, an isolated one-move PGN probe showed both exporters omit replacements and serialize inserted games without movetext; a successful batch receipt did not survive reopening the source. The database's Read constructor buffers to EOF, built-in gzip and zstd paths accept only stored/raw blocks, package manifests disable publishing, and the competitor results are from a different revision.

## What Changes

- Ship a full first release, not a read-only or experimental subset: native PGN processing P0–P8 and direct ChessDB Q0–Q4 behavior as defined in the synthesis, including read/search/explorer, annotations/variations, full import/compression/export, durable and idempotent batch editing, indexes, and all documented snapshot policies. Reconcile traceability against the frozen synthesis before API freeze.
- Close lossy export, persistence, isolation, resource, portability, and dependency/packaging gaps. Qualify CBVault ingest, BlindBase accessible import/export, and PlyBridge interchange with minimal real consumer paths. Do not require production migrations or all consumer features.
- Add explicit CBVault import and parallel-output parity gates. Separate byte-preserving passthrough, canonical writing, ChessBase-to-PGN export and PgnVault scheduling from the equal-work CBVault ingestion benchmark.
- Retain ForcePly GigaChess Board96/moves2 and ChessDB semantics; preserve original PGN and use disposable indexes. Do not introduce a second chess engine or proprietary replacement database format.
- Qualify correctness separately from performance. A “fastest” claim requires independently verified wins on the stated workloads, competitors, versions and hardware, with equal output and resource constraints. Do not silently narrow the matrix after results. If the claim fails, optimize and rerun or return to the owner for an explicit decision; do not publish under this change as if it passed.

## Capabilities

### New Capabilities
- `pgnvault-production-release`: Full production behavior, recovery, cross-platform packaging and correctness-first performance qualification.

### Modified Capabilities
- None in the current base spec directory. This integrates, and does not supersede without an explicit decision, the normative synthesis and source-authority ADRs.

## Impact

Affects `pgnvault-core`, `pgnvault-driver`, `pgnvault`, testkit, release CI and the permanent benchmark lab. No package publication, tag, merge to a consumer, or transfer of restricted sources is authorized by this proposal. Release requires a signed-off, immutable candidate and explicit owner approval.

## Export Compatibility

Keep CBVault’s existing default. Distinguish original-byte passthrough, generated ChessBase-style output, and explicitly selectable canonical PGN.

## 0.1.0 Release Gate Decisions (Owner Update — 2026-12-21)

- **Mandatory 1,000,000-game release gate:** Qualifying `0.1.0` requires passing the 1M-game public corpus (`lichess-1m`) on Linux x86-64 and ARM64 with complete semantic digests and diagnostic reports alongside the 100k regression tier and dense-annotation, messy-input, and nonstandard-start fixtures. The 10M scale/resource tier remains an explicit open gate for owner disposition unless executed.
- **Linked CBVault integration (required for 0.1.0):** Working CBVault integration (`itshak/cbvault` branch `feat/pgnvault-export-profiles-and-ingest`, linked OpenSpec change `pgnvault-export-profiles-and-ingest`) is a coordinated release dependency, not a post-release follow-up. CBVault preserves its ChessBase-style PGN default, adds opt-in canonical PGN via PgnVault (no intermediate text conversion), qualifies three-way export parity and persisted PGN ingest parity, and stays a read-only ChessBase reader.
