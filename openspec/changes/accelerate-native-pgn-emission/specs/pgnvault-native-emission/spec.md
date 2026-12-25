# Native PGN emission

## ADDED Requirements

### Requirement: Native writer directly consumes borrowed decoded games

PgnVault SHALL provide reusable native PGN emission in its core without mandatory ChessDB, CBVault, intermediate PGN text or a second chess representation.

#### Scenario: Direct borrowed native producer
- **WHEN** a native producer supplies GigaChess move and position facts with ordered tag and annotation projections
- **THEN** the writer SHALL emit the selected profile without an obligatory owning Game or text reparse
- **AND** unsupported or corrupt source data SHALL be reported through the producer/writer error contract

### Requirement: Output profiles remain semantically distinct

PgnVault SHALL distinguish original-byte passthrough, canonical Edwards output and ChessBase-compatible native serialization.

#### Scenario: Binary source compatibility
- **WHEN** a qualified native adapter emits ChessBase-compatible PGN
- **THEN** output and diagnostics SHALL match the pinned CBVault 0.7.0 reference on every admitted record
- **AND** different worker counts SHALL emit identical bytes in the same order

#### Scenario: Existing PGN content and canonical writer
- **WHEN** a caller uses untouched PGN passthrough or canonical emission
- **THEN** 0.1.0 byte preservation, canonical semantics, explicit rejections and durability SHALL remain qualified

### Requirement: Native emission is resource bounded and measurable

PgnVault SHALL preserve reuse, explicit budgets and typed errors while avoiding unnecessary replay and allocation.

#### Scenario: Large and complex inputs
- **WHEN** a caller streams millions of games or deeply annotated records
- **THEN** writer scratch and worker buffering SHALL remain bounded by documented per-record and worker budgets
- **AND** resource limits or cancellation SHALL not produce silently incomplete successful records

### Requirement: Meaningful performance improvement precedes integration release

PgnVault SHALL qualify native export against an exact published CBVault baseline with byte-identical output and paired end-to-end measurements.

#### Scenario: Primary paired performance matrix
- **WHEN** both implementations export admitted 100k and 1M native corpora in paired runs
- **THEN** individual wall time, CPU, peak RSS, parity and confidence intervals SHALL be recorded
- **AND** the proposed performance gate SHALL be satisfied or owner review SHALL hold the coordinated release

#### Scenario: 10M resource qualification
- **WHEN** the 0.2 writer and existing PGN driver are exercised at the deferred 10M tier
- **THEN** streaming, resident input and full driver lifecycle resource results SHALL be separately reported
- **AND** unqualified scale SHALL remain an explicit release decision rather than an inferred success
