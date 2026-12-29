## Why

Published CBVault 0.9.1 owns physical ChessBase decoding and uses PgnVault Core's native ChessBase-style writer. A pure dependency convergence to published `pgnvault-core =0.4.0` preserves this architecture, but the new `CheckedTagPolicy::ChessBaseChecked` cannot replace the established writer blindly: it doubles all literal backslashes, including valid legacy values whose old bytes already decode correctly. CBVault requires valid historical PGN bytes to remain unchanged. The checked policy is still needed for malformed tag boundaries and control characters. This is an upstream PGN representability problem, not a physical database or app feature.

## What Changes

- Add an explicitly named checked **legacy-fidelity** policy alongside existing strict/checked policies, preserving established valid legacy tag bytes and documented ChessBase-specific bracket/figurine/initial formatting.
- Reject unsafe control bytes and invalid data atomically; encode genuine terminal/lossy escape cases reversibly or return a typed error if representation remains ambiguous.
- Define and test the exact policy distinction with independent strict scanner/reparse, byte-level golden fixtures, loss-aware behavior and actual CBVault classic/2CBH producer tests through a separately qualified published dependency update.
- Keep all PGN tag validation, compatibility decisions, encoding, and output semantics inside PgnVault. Keep CBVault proprietary binary decoding separate. Preserve the existing checked and untrusted raw APIs unchanged unless explicitly approved.

## Impact

- Affected specs: native-legacy-tag-fidelity
- Affected code: PgnVault Core native writer/tag-policy and existing lexical projection/reparse tests; no physical format dependencies.
- Existing hardened checked-tag API remains valid for canonicalized output. This change addresses the additional historical exact-byte requirement.
- No modification to the frozen 0.4.1 release candidate, no dependency migration or publication without explicit owner approval.
