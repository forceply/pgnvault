## ADDED Requirements

### Requirement: Frozen ForcePly-native PGN foundation specification
The synthesis deliverable SHALL freeze all observable behavioral contracts (`N01`–`N12`), profile work definitions (`P0`–`P8`, `Q0`–`Q4`), opportunity dispositions (`O01`–`O16`), acyclic crate/API boundaries, first-party dependency/notice closures (`AMEND-DEPS-001`), and matched qualification procedures prior to any production parser implementation.

#### Scenario: Independent native architecture without forbidden dependencies
- **GIVEN** the frozen workspace architecture in `design.md` and `AMEND-DEPS-001`
- **WHEN** `pgnvault-core` and `pgnvault-driver` dependency graphs are resolved
- **THEN** `pgnvault-core` SHALL depend directly on pinned `gigachess = "=0.6.0"` (`default-features = false`) with zero concrete `cbvault` or `chessdb` dependency, zero second chess engine, and single nominal identities for `gigachess = "=0.6.0"` and `chessdb = "=0.5.0"` across the workspace.

#### Scenario: Evidence-gated progression to core implementation
- **GIVEN** the verified `PGNVAULT-CLEANROOM-1.0.0` packet, pinned crates.io MIT archives, completed Gate `G-API-1` symbol audit, and sealed `SYNTHESIS-DOSSIER.sha256`
- **WHEN** `synthesize-native-pgn-foundation` is proposed for acceptance
- **THEN** independent synthesis reviewer acceptance (including ratification of `AMEND-DEPS-001`), owner disposition on `REQ-GC-01`, and explicit owner approval SHALL all be recorded; unresolved gates or unverified claims SHALL block entry into `implement-native-pgn-core`.
