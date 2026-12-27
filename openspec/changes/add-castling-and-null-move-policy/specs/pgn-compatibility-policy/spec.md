## ADDED Requirements

### Requirement: Opt-in tolerant castling notation on import with canonical export
PgnVault SHALL preserve strict Edwards 1994 castling (`O-O`, `O-O-O`) by default and SHALL provide an explicit `CastlingNotation::Tolerant` policy that accepts `0-0`, `0-0-0`, `o-o`, and `o-o-o` (with standard `+`/`#` suffix validation) on import and replay while emitting canonical `O-O` and `O-O-O` on write.

#### Scenario: Numeric-zero and lowercase castling in standard and Chess960 games
- **WHEN** `CastlingNotation::Tolerant` is configured and a PGN contains `0-0`, `0-0-0+`, `o-o`, or `o-o-o#`
- **THEN** replay and `PgnDatabase` ingest resolve the exact legal castling `moves2` word and validate check/mate suffixes
- **AND** canonical PGN output emits uppercase `O-O` / `O-O-O`
- **AND** `CastlingNotation::Strict` continues rejecting all non-`O` castling spellings as `SanError::Malformed`.

### Requirement: Explicit analysis null-move policy across core and driver
PgnVault SHALL reject null moves by default (`NullMovePolicy::Reject`) and SHALL provide `NullMovePolicy::AllowAnalysis` to accept `--` and `Z0` as `gigachess::Move::NULL` when legal, reject passes while in check as `SanError::Illegal`, reject suffixed null tokens (`--+`, `--#`, `Z0+`, `Z0#`) as `SanError::Malformed`, and round-trip canonical `--` through `CanonicalWriter` and `PgnDatabase` commits.

#### Scenario: Analysis null move in mainline and RAV
- **WHEN** `NullMovePolicy::AllowAnalysis` is configured and a PGN contains legal `--` or `Z0` passes (mainline or variation)
- **THEN** `replay_record` and `PgnDatabase` evolve board state via `gigachess::Move::NULL` (clearing en passant, flipping turn, advancing clocks)
- **AND** `CanonicalWriter` and `PgnDatabase::commit_bulk_batch` emit canonical `--` and reopen identically
- **AND** a null move while the side to move is in check fails with `SanError::Illegal`.
