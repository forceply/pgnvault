# Synthesize reviewed specifications into the ForcePly-native design

## Why
Establish an independently synthesized, MIT-targeted, maximum-performance ForcePly-native Rust foundation for PgnVault (`forceply/pgnvault`) under procedural Room 2 isolation, freezing all normative behavioral, correctness, dependency, and qualification contracts prior to writing production parser code.

## Scope
- Freeze all normative behavioral contracts (`N01`–`N12`) across profiles `P0`–`P8` and `Q0`–`Q4` from the verified `PGNVAULT-CLEANROOM-1.0.0` packet and ADR 0004.
- Define the acyclic crate/module architecture (`pgnvault-core`, `pgnvault-driver`, `pgnvault`, test-only `pgnvault-testkit`) with direct `gigachess 0.6.0` (`Board96`, canonical `moves2`, optional `replay-foundation`) integration, explicit source-authority/lifetime/ownership contracts, and fused vs. staged execution paths.
- Establish complete requirement-to-test traceability and an independently authored expanded golden fixture plan (`C01`–`C08`, `G01`–`G12`).
- Close first-party MIT dependency, feature, single-nominal-identity, and notice obligations under `AMEND-DEPS-001` (`gigachess =0.6.0`, `chessdb =0.5.0`, `chessdb-exec =0.5.0`; `chessdb-conformance =0.5.0` test-only; `cbvault 0.7.0` baseline/consumer-only), backed by completed symbol-level API audit `G-API-1`.
- Specify the `blocking-wait-v2` staged-vs-fused experiment matrix (`E01`–`E08`), memory/latency/streaming/parallel budgets, neutral external oracle request specs, risk/exclusion/deferred ledgers, and clean handoff boundaries to `implement-native-pgn-core`, `implement-native-pgn-driver`, and `qualify-pgn-acceleration-and-release`.

## Gate
- **Entry (Verified):** 12/12 candidate checksums OK (zero `.git`), `PGNVAULT-CLEANROOM-1.0.0` `MANIFEST.sha256` (`378d6702a9977cb906ae9701808edf65512466a30b5545605b548e9d62b1029d`) 7/7 OK, 5/5 crates.io MIT archive pins verified (both initial Dec 15 and amended Dec 16 releases), 4 allowlisted public lab files verified, and symbol-level API audit `G-API-1` completed.
- **Exit (Required before `implement-native-pgn-core`):** Independent Synthesis Reviewer acceptance of this sealed dossier and `AMEND-DEPS-001`, owner disposition on `REQ-GC-01` (strict SAN resolution in `pgnvault-core::san` vs. upstream `gigachess 0.6.1`), and explicit owner approval to launch `implement-native-pgn-core` (starting with `pgnvault-testkit` before production parser code).
