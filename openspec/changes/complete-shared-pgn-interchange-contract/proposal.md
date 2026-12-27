## Why
PlyByte 0.3.0 qualification reported that shared PgnVault 0.2.0 lex/SAN read and emitter write are 4.6x and 5.5x faster than its private PGN module on a pinned 5,000-game annotated workload, but found four contract gaps. The owner wants PgnVault to own PGN syntax and serialization across ForcePly, rather than maintain parallel parsers. Validate the reported gaps independently.

## What Changes
Complete the independently reusable read/write/streaming contract for u16 numeric NAG extensions, explicit null-move policy, branch-local move indicator validation and streaming event parity including before-move comment attachment. Provide checked representability through the native driver where relevant. Coordinate with harden-native-pgn-tag-fidelity; use the existing lexical/replay/native emission architecture and GigaChess/ChessDB types.

## Capabilities
### New Capabilities
- `shared-pgn-interchange`: loss-aware PGN interchange, explicitly defined standards and extension policies, complete streaming and resident event equivalence.

### Modified Capabilities
None until the qualified implementation is selected.

## Impact
A subsequent independently published PgnVault release allows PlyByte and BlindBase to eliminate private PGN parsing/emission in separate integration candidates. Evaluate CBVault and ScidVault against the same API. No format-specific ChessBase/SCID/PlyByte binary handling enters PgnVault. Preserve exact byte passthrough and existing valid output. No merge, tag, publish, migration or archive without owner approval.

## Ecosystem Authority
Bound by ForcePly ADR-001 ([001-single-pgn-implementation.md](https://github.com/forceply/.github/blob/main/docs/adr/001-single-pgn-implementation.md)): PgnVault owns document-level PGN parsing, streaming, validation, serialization, and PGN-backed database queries across compatible native Rust ForcePly consumers, while remaining standalone and MIT-licensed with zero dependency on physical format drivers.
