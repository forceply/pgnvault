## 1. Implementation
- [x] Adopt remaining PR #4 castling compatibility while preserving existing null-move policy.
- [x] Add backward-compatible strict and tolerant notation entrypoints to shared Game readers and route relevant semantic replay/database ingestion through one resolver.
- [x] Keep canonical output and stale tolerant index detection.
- [x] Specialize the default strict SAN hot path once per record, with explicit general-policy parity test.
## 2. Qualification
- [x] Add standard/Chess960, strict/tolerant, malformed, suffix, RAV, chunked reader, canonical roundtrip and indexed query regressions.
- [x] Local full workspace default/all-feature tests, strict Clippy and format checks.
- [x] Hosted focused direct 0.3.0 replay comparison (x64/ARM64), full paired guardrails, CI and non-publishing rehearsal on final SHA.

Qualified release: `80a9afdf59f10754ad64880544331a5fb3f42b98`; CI 52272108273, rehearsal 52272107056, focused 52272108409, paired 52272110506 (targeted x64 repeat), publish 52275930797. All registry checksums verified.
