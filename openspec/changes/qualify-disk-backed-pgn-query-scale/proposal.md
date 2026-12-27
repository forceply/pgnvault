## Why
PgnVault 0.2 qualifies 10M bounded streaming but resident driver query/storage at 1M. Bragd 0.3.1 and Coxswain disclose disk-backed compressed postings and bounded scratch merge techniques; these are inspirations for a measured capability, not proof of our gains.

## What Changes
Evaluate a disposable, rebuildable disk-based index for original PGN sources and bounded ChessDB query execution. Preserve PGN as sole authoritative durable source, original byte passthrough, GigaChess Board96/moves2 and ChessDB query contract. No alternative game database format or migration.

## Capabilities
### New Capabilities
- `bounded-pgn-query-scale`: Evaluate a disposable, rebuildable disk-based index for original PGN sources and bounded ChessDB query execution. Preserve PGN as sole authoritative durable source, original byte passthrough, GigaChess Board96/moves2 and ChessDB query contract. No alternative game database format or migration.

### Modified Capabilities
None until independently qualified implementation.

## Impact
A separately reviewed proposal; no release or current consumer migration.

## Ecosystem Authority
Bound by ForcePly ADR-001 ([001-single-pgn-implementation.md](https://github.com/forceply/.github/blob/main/docs/adr/001-single-pgn-implementation.md)): PgnVault owns document-level PGN parsing, streaming, validation, serialization, and PGN-backed database queries across compatible native Rust ForcePly consumers, while remaining standalone and MIT-licensed with zero dependency on physical format drivers.
