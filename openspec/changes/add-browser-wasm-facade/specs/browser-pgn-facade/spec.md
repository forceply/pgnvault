## ADDED Requirements
### Requirement: Single native PGN browser facade
The browser facade SHALL expose structural split, ordered headers, lexical movetext inspection, typed Game parse/replay and checked serialization through the existing PgnVault implementation, not a second parser or writer.
#### Scenario: Full logical interchange
- **WHEN** a caller parses legal PGN containing tags, before/after comments, multilevel RAVs and 16-bit NAGs
- **THEN** the full shared Game tree SHALL match native parsing and include the start position and exact source tag/range projection.
#### Scenario: Fragments and publisher dialect
- **WHEN** a caller explicitly selects a valid start FEN, optional-result or supported publisher policy
- **THEN** the shared native parser SHALL apply the same policy and reject unsupported malformed SAN rather than silently erase it.
### Requirement: Bounded byte-oriented operations
Input/output SHALL be bounded and errors SHALL be typed. Source offsets SHALL be decoded UTF-8 half-open byte ranges.
#### Scenario: Lossless split and bounded refusal
- **WHEN** a UTF-8 PGN with BOM, CRLF and Unicode is split or an oversized/invalid source is submitted
- **THEN** valid ranges preserve source bytes and invalid/oversized input is explicitly refused or diagnostics identify incomplete lexical coverage; no silent truncation is presented as success.
### Requirement: Host-portable package initialization
The same package SHALL initialize once asynchronously in supported Node and browser hosts, with synchronous operations thereafter. No SDK filesystem/storage or network requests beyond caller-selected WASM initialization SHALL be used.
#### Scenario: Independently qualified package
- **WHEN** package rehearsal executes native parity fixtures, browser and Node tests and package archive inspection
- **THEN** it records exact version, hashes, sizes, cold/warm measurements and failures, and does not publish automatically.
