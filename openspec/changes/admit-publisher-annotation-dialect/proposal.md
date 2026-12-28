# Admit a bounded publisher annotation dialect

## Why

Real PGN movetext sometimes contains standalone legacy evaluation marks
(e.g. =, -/+, -+) or explicitly identified unbraced annotations between
legal SAN tokens. PgnVault 0.3.2 tolerant replay can recover legal plies
but emits SanMalformed for these marks and drops their annotation meaning.
A native consumer currently has to distinguish these from genuinely invalid
moves. Per ForcePly ADR-001 and ADR-006 this is shared PGN semantics and
belongs in PgnVault, not a consumer-side secondary lexer.

## What Changes

- Introduce an explicit, additive, opt-in publisher-dialect input policy,
  orthogonal to strict/tolerant legality and SAN/castling/null policies.
- Recognize a finite documented catalog of standalone evaluation marks
  with exact byte spans. Canonical numeric NAGs are used only where the
  symbol maps unambiguously to the standard NAG meaning; otherwise preserve
  the exact raw spelling as an explicitly typed annotation/comment.
- Preserve original bytes in passthrough, legal move stream, branch-local
  attachment, annotations, source offsets, and diagnostics. Unknown/malformed
  SAN remains an error: recovery never silently turns unknown tokens into
  chess annotations. Unbraced prose must be explicitly admitted by a bounded
  caller vocabulary; do not match arbitrary lowercase alphabetic text.
- Integrate owned/borrowed lexical events, replay, bounded streaming, shared
  Game interchange, and resident/disk-driver admission (including index
  fingerprint), without extending PgnVault into binary format decoding.
- Default strict/tolerant behavior and public config literals remain
  unchanged. No downstream workarounds, no runtime dependency additions.

## Impact

Core lexer, semantic/streaming readers, source preservation and opt-in driver
policy. Add regression fixtures from synthetic games only. No physical game
format changes, publication or release authorization.
