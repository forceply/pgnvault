## ADDED Requirements
### Requirement: Explicit castling alias admission
PgnVault SHALL accept only homogeneous numeric-zero and lowercase aliases for kingside/queenside castling in tolerant notation mode, preserving independent SAN suffix, null-move and legality checks and canonical uppercase output.

#### Scenario: Strict and tolerant admission
- **WHEN** a legal standard or Chess960 castle uses a numeric-zero or lowercase alias
- **THEN** strict mode rejects it and tolerant notation resolves the same legal move as canonical SAN.
#### Scenario: Invalid tolerant input
- **WHEN** an alias is malformed, illegal, blocked, or bears an invalid suffix
- **THEN** the configured legality and suffix policies reject it without bypassing GigaChess checks.
#### Scenario: Branches and chunking
- **WHEN** alternate castling appears in a RAV or crosses a reader chunk boundary
- **THEN** the resolved Game matches its canonical representation, and branch-local move indicators remain validated.
#### Scenario: Canonical emission and index
- **WHEN** an admitted alias is canonically exported or indexed
- **THEN** emission uses uppercase SAN and tolerant index and resident query results match canonical input; pre-change tolerant indexes SHALL be invalidated.
