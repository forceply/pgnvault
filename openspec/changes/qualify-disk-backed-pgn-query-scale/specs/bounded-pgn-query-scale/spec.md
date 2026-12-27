## ADDED Requirements
### Requirement: Qualification gate 1
The implementation SHALL satisfy the following contract: All rows, ordering, counts, pagination, witnesses, annotations and explorer results match the authoritative scan.

#### Scenario: Independent qualification of gate 1
- **WHEN** the corresponding supported, adversarial and boundary-case tests are exercised
- **THEN** the contract is independently verified and recorded, or the capability remains unqualified.

### Requirement: Qualification gate 2
The implementation SHALL satisfy the following contract: At 1M and 10M report peak total RSS, scratch, build time, query latency and cold/warm disk I/O; 10M streaming must not be conflated with query readiness.

#### Scenario: Independent qualification of gate 2
- **WHEN** the corresponding supported, adversarial and boundary-case tests are exercised
- **THEN** the contract is independently verified and recorded, or the capability remains unqualified.

### Requirement: Qualification gate 3
The implementation SHALL satisfy the following contract: Stale, missing or invalid index is detected with no false negatives or silent fallback; preserve source bytes and atomic writes.

#### Scenario: Independent qualification of gate 3
- **WHEN** the corresponding supported, adversarial and boundary-case tests are exercised
- **THEN** the contract is independently verified and recorded, or the capability remains unqualified.
