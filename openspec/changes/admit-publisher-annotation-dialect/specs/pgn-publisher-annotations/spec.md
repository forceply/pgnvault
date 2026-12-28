## ADDED Requirements

### Requirement: Explicit bounded publisher annotation admission
The library SHALL expose an additive opt-in publisher annotation policy
without modifying default strict/tolerant parsing or existing config literals.

#### Scenario: Known standalone evaluation annotations
- **WHEN** opt-in input contains a documented standalone evaluation symbol between legal SAN tokens
- **THEN** parsing recognizes it as an annotation with exact original source span, preserves move and variation semantics, and emits an unambiguous numeric NAG or explicit raw annotation representation.

#### Scenario: Unknown malformed move is not an annotation
- **WHEN** input includes unknown lexical words or malformed SAN such as Qz9
- **THEN** the policy may admit only exact bounded caller-provided words, never arbitrary malformed SAN or inferred prose; unadmitted tokens remain diagnosed or rejected according to the configured parsing policy.

#### Scenario: Untouched source and canonical output
- **WHEN** a recognized publisher annotation is read and written
- **THEN** original-byte passthrough retains exact source bytes and canonical emission preserves meaning with normalized numeric NAG or validated brace comment, without silently dropping annotation content.

### Requirement: Shared bounded and indexed semantics
Owned, borrowed, bounded streaming and shared-Game reader, writer and driver
paths SHALL expose consistent opted-in annotation semantics and resource limits.

#### Scenario: Chunked and indexed parity
- **WHEN** input is fragmented at every byte boundary, read through resident or disk-backed drivers, or replayed with nested RAVs
- **THEN** normalized annotations, semantic moves and attachments agree, cancellation/resource limits fail explicitly, and an incompatible sidecar policy fingerprint is rejected while the default fingerprint remains stable.

#### Scenario: Unchanged defaults
- **WHEN** a consumer continues to use existing strict or tolerant APIs
- **THEN** behavior, public config-literal compatibility, parity and existing performance gates are preserved.
