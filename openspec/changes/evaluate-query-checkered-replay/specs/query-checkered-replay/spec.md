## ADDED Requirements

### Requirement: Private logical-only query replay

The native driver SHALL preserve exact query semantics while restricting any hash-stale traversal board to audited private logical-only observations.

#### Scenario: Validated position and opening traversal

- **WHEN** a validated move stream is replayed for logical query or opening selection
- **THEN** all position predicates, terminal classifications, witnesses, legal en passant and variant castling semantics remain identical to the full-hash transition

#### Scenario: Public or persistent state

- **WHEN** a caller obtains a record, Board96 snapshot, export or other persistent state
- **THEN** the result remains fully valid, including hash where applicable, and no private hash-stale state escapes

#### Scenario: Evidence and error preservation

- **WHEN** query replay encounters cancellation, errors or branches
- **THEN** the existing error, cancellation and occurrence contract remains unchanged, with verified paired real-workload performance and no material regression before acceptance
