# Change: Accelerate native PGN emission for PgnVault 0.2.0

## Why

PgnVault 0.1.0 is published. CBVault's proposed 0.8.0 opt-in canonical export and transactional PGN ingestion are technically useful but do not accelerate its existing ChessBase-style export. The owner postponed that release on 2026-12-25 and wants the next coordinated release justified by measurable acceleration of actual PGN creation. Moving the old writer into another crate alone is not a performance improvement.

The previous design's default path deliberately delegates to CBVault's established writer. PgnVault passthrough reconstructs existing PGN source bytes; CBH/2CBH contains binary records, not original PGN bytes. A native ChessBase-compatible emission profile is a distinct operation, not passthrough or canonicalization.

## What changes

- Establish a reusable, native, borrowed PGN emission foundation in `pgnvault-core`: direct formatting from GigaChess-backed decoded data, with explicit canonical and ChessBase-compatible output profiles. Preserve the existing lossless passthrough and canonical contracts.
- Prototype and measure a read-only CBVault adapter. Reuse highly optimized permissive writer components only with recorded provenance; preserve the native decoder and its checked Board96/moves2 execution.
- Optimize the actual dominant export costs (decode/walk, SAN, move-tree materialization, metadata and annotation projection, buffering and worker scheduling) where evidence supports it. No mandatory logical `Game` allocation, intermediate PGN, parse/replay cycle, or dependency on ChessDB Driver for core emission.
- Complete end-to-end qualification on exact public 25k, 100k and 1M native corpora plus special/malformed configurations and bounded 10M scale experiments. Preserve prior PgnVault 0.1.0 correctness, parser, streaming and durability behavior.
- Prepare version 0.2.0 and coordinated CBVault release only after independent evidence of meaningful speedup and exact output parity. A separate companion OpenSpec change, `adopt-pgnvault-native-emission` in itshak/cbvault, owns its native adapter and release.

## Non-goals

No ChessBase file writing, new chess engine, alternate storage/board model, compulsory canonical output, changes to established default output, broad query redesign, new dependencies on CBVault in PgnVault, restricted-source reuse, or release merely to claim architectural unification. Existing 0.1.0 and CBVault 0.7.0 tags remain untouched. The prior CBVault 0.8 candidate is held as research evidence; its optional canonical/ingestion facade is not a mandatory migration.

## Impact

- PgnVault core writer/profile API, reusable per-game scratch and fused producer integration; optionally a driver adapter using the same emission kernels.
- CBVault, as the first real high-throughput consumer; existing public export API stays compatible wherever possible.
- Future consumers can emit canonical PGN from native moves/annotations without paying for a complete ChessDB model or a redundant round trip.
- Version and release changes are conditional on the performance and compatibility gates below, not authorized by this proposal.
