## ADDED Requirements

### Requirement: Conservative exact either-player rejection

The native disk-indexed PgnVault driver SHALL reuse existing authoritative folded White/Black STR index hashes to reject provably nonmatching records only in a positive conjunct containing the exact supported either-colour player expression. It SHALL retain the existing full ChessDB evaluator for possible matches, hash collisions, uncertain records, unsupported expression forms, errors and cancellation. The original source and on-disk index format SHALL remain unchanged.

#### Scenario: Sparse exact either-player query
- **WHEN** a valid nonmissing exact folded name is queried on either player colour and a record's exact stored White and Black fingerprints both differ
- **THEN** the initial candidate MAY skip only record construction, parsing and replay after preserving baseline-required raw PGN span reads and per-record checksum validation
- **AND** it SHALL use the full original path where construction success or exact earlier error behavior cannot be proved
- **AND** membership/count, ordered IDs/pages, exact errors/order and cancellation SHALL match the complete original evaluator.

#### Scenario: Possible match or uncertain index fact
- **WHEN** either stored fingerprint matches, or the index fact is non-exact, malformed or otherwise not authoritative
- **THEN** the driver SHALL use the original full evaluator and existing error/projection safeguards
- **AND** fingerprint equality SHALL NOT be treated as proof of membership.

#### Scenario: Expression shape or needle is unsupported
- **WHEN** the disjunction occurs under negation/unrelated OR, the branches have different names or modes, the needle is missing or invalid, or earlier evaluation errors cannot be preserved
- **THEN** the driver SHALL preserve the original exact query path.

### Requirement: Integrity-preserving opt-in experiment

The initial candidate SHALL be internal test-only opt-in, preserving baseline-required raw span reads, checksums, error order and cancellation. It SHALL NOT alter public query types, runtime defaults or the existing integrity contract. A full original path SHALL remain whenever construction/error parity is not established.

#### Scenario: Corruption in a would-be rejected record
- **WHEN** a record would be rejected by the new OR necessary condition but its raw PGN span or slice integrity would fail on the baseline path, including a mutation outside the runtime sampled source window
- **THEN** the initial experiment SHALL preserve the original raw span and checksum validation and the same error observation/order
- **AND** true no-read rejection SHALL remain disabled pending separate independently reviewed proof of unchanged integrity and adversarial error parity.

### Requirement: Measured equivalent workflow qualification

The candidate SHALL be evaluated with unchanged canonical corpus, precise query semantics, source order, complete membership digest and error behavior against the exact baseline. Query-count and ordered-page timings SHALL use identical workload and index preparation settings; any optimization claim requires raw paired receipts and separate preparation/resource evidence, including equivalent raw-byte/checksum work and independently measured construction/parse/replay counters.

#### Scenario: Qualification results do not support optimization
- **WHEN** correctness, order, errors or resource constraints differ, or performance is not demonstrably improved without unacceptable control regressions
- **THEN** the candidate SHALL remain unqualified and no package or downstream release SHALL be implied.
