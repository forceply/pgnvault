## Why
An independent downstream discovery audit identified newline-bearing native metadata as a failure mode. A fresh external consumer of exact published `pgnvault-core =0.2.0` reproduced native ChessBase-style output that its own parser rejects. This is a native emission correctness gap, distinct from original-byte passthrough and canonical strict rejection.

## What changes
Provide a checked native tag emission contract with explicit compatibility policy, truthful typed failures and atomic per-record output. Admit literal backslashes and control characters only under independently demonstrated valid, loss-aware encoding rules. Coordinate CBVault native consumers and BlindBase; keep PgnVault standalone and avoid rewriting CBVault-specific binary metadata.

## Non-goals
No changes to untouched passthrough, canonical contract, valid historical styled bytes, or unrelated performance/format support. No release or downstream repin without independent qualification and owner authorization.

## Ecosystem Authority
Bound by ForcePly ADR-001 ([001-single-pgn-implementation.md](https://github.com/forceply/.github/blob/main/docs/adr/001-single-pgn-implementation.md)): PgnVault owns document-level PGN parsing, streaming, validation, serialization, and PGN-backed database queries across compatible native Rust ForcePly consumers, while remaining standalone and MIT-licensed with zero dependency on physical format drivers.
