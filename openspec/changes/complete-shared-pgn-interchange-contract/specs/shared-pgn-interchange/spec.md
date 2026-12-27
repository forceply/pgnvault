## ADDED Requirements
### Requirement: Explicit numeric annotation and null-move policy
The parser, stream visitor and writer SHALL preserve representable numeric NAGs and explicit supported analysis null moves without silent loss, while reporting unsupported standard-only or illegal inputs.

#### Scenario: Extended annotation range
- **WHEN** allowed PGN extension mode receives $300 and supported null moves
- **THEN** complete typed records round-trip without truncation or omission
- **AND** overflow and invalid context return typed diagnostics.

### Requirement: Branch-local move and comment fidelity
Strict parsing SHALL validate move indicators against each variation's own board state and preserve before-move versus after-move comment attachment.

#### Scenario: Invalid indicators and rich variation
- **WHEN** mismatched, duplicated, black-start and nested variation indicators are parsed
- **THEN** strict invalid inputs reject explicitly and valid positions and attachment coordinates match an independent oracle.

### Requirement: Equivalent streaming and resident interchange
All supported entry points SHALL expose equivalent logical event and diagnostic semantics with bounded resource consumption.

#### Scenario: Arbitrary chunk boundaries
- **WHEN** the same annotated PGN is parsed as a contiguous buffer and with chunk splits inside indicators, NAGs, comments and null moves
- **THEN** the complete logical tree, attachment facts and error semantics agree, subject to declared resource limits.

### Requirement: Shared downstream PGN ownership
The qualified library SHALL provide a standalone typed PGN read/write interface sufficient for downstream consumers without importing their source-format-specific binary logic.

#### Scenario: PlyByte native interchange
- **WHEN** the released shared interface is adopted by a downstream driver
- **THEN** all supported PGN logical records and output contracts remain equivalent and the separate production PGN parser/writer can be removed
- **AND** any unsupported representation fails explicitly before publication.
