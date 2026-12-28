# Admit tolerant castling notation

## Why
PR #4 (commit 4dd671b89e0d4e4cdb9c6ed50deaa34221baf2e9, GitHub author itshak; original git author tongrix) proposed analysis null moves and tolerant castling spelling. Published 0.3.0 already supplied null-move handling. The remaining import compatibility belongs upstream in PgnVault rather than BlindBase or PlyByte, per ForcePly [ADR-006](https://github.com/forceply/.github/blob/main/docs/adr/006-native-upstream-first-and-versioning.md) and ADR-001.

## What Changes
- Accept homogeneous numeric-zero and lowercase castling aliases only when opted in.
- Keep strict default and all legality, check/mate suffix, null and branch-local policies.
- Use additive APIs compatible with existing public config literals. Existing tolerant mode adopts aliases; a castling-only option on shared Game readers preserves strict structure.
- Canonical emission remains uppercase. Old tolerant disk-index sidecars must be rebuilt, strict fingerprints stay unchanged.

## Impact
Core semantic SAN, replay/writer, driver resident/disk and shared Game readers. No dependency additions or downstream parser.
