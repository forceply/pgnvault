## ADDED Requirements

### Requirement: Checked native metadata serialization
A checked native PGN emission path SHALL produce representable tags or explicit typed errors before publishing a record. Invalid metadata SHALL NOT produce silent incomplete or malformed successful PGN. Original passthrough SHALL remain exact and valid existing styled output SHALL preserve its proven compatibility semantics.

#### Scenario: Unrepresentable native tag value
- **WHEN** a producer supplies a tag value containing an unrepresentable control byte or unsafe quote boundary
- **THEN** checked emission returns a typed failure or a documented independently qualified loss-aware representation
- **AND** no partial or silently malformed successful record is emitted.

#### Scenario: Native valid metadata
- **WHEN** a producer supplies valid tags, escapes and legal move facts
- **THEN** native output reparses with preserved selected profile semantics and existing valid gold remains byte-identical
- **AND** worker counts do not change output ordering or diagnostics.
