## ADDED Requirements
### Requirement: Checked canonical header-only serialization
The driver SHALL expose header-only writing that shares complete canonical Game header validation, emits exactly tags and a configured blank separator, and does not pretend to validate absent movetext.
#### Scenario: Preserve independently validated movetext
- **WHEN** a caller serializes a representable Header and Start
- **THEN** output SHALL equal the corresponding full canonical Game prefix and contain no movetext or result token outside its tags
- **AND** a caller MAY append independently validated original movetext bytes whose start and result agree
#### Scenario: Reject invalid header before output
- **WHEN** header facts, reserved tags, supplemental name/value or start cannot be emitted faithfully, or cancellation is already requested
- **THEN** the operation SHALL fail without writing to the sink
### Requirement: Lossless closing-brace comment serialization
Canonical writers SHALL retain brace spelling when representable and use a semicolon followed by a mandatory configured line ending for a representable single-line comment containing a literal closing brace.
#### Scenario: Full tree attachment parity
- **WHEN** root, before-move, after-move and nested variation comments contain a closing brace
- **THEN** canonical emission SHALL preserve exact comment text, order and attachment through resident and arbitrarily chunked streaming reparses and durable reopen
- **AND** no subsequent token, result or variation close SHALL be consumed as comment text
#### Scenario: Unrepresentable comments
- **WHEN** a closing-brace comment contains a line break or any comment contains NUL
- **THEN** canonical logical writers SHALL explicitly reject it without silently splitting, escaping or dropping content
