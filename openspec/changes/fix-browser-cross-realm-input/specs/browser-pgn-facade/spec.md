## ADDED Requirements
### Requirement: Realm-independent byte admission
The browser and Node facade SHALL admit well-formed strings and intrinsic Uint8Array views from any accessible JavaScript realm, preserving exact bytes and resource budgets. Other typed array element types and spoofed view tags SHALL be rejected.

#### Scenario: Mixed JavaScript realms
- **WHEN** a valid Uint8Array or string encoded by a TextEncoder from another realm is supplied
- **THEN** the input is parsed identically to a same-realm byte buffer without fallback parsing

#### Scenario: Invalid view masquerades as bytes
- **WHEN** a non-byte typed array presents a spoofed Uint8Array symbol tag
- **THEN** the operation fails with invalid_options
