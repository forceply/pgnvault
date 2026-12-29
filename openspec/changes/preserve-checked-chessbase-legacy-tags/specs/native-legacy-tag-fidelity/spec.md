## ADDED Requirements

### Requirement: Explicit checked legacy-fidelity tags
PgnVault SHALL offer an explicitly selected checked legacy-fidelity native tag policy, distinct from the existing canonical and checked native policies, preserving valid historical styled bytes without allowing malformed boundaries or silent literal escape loss.

#### Scenario: Existing valid historical interior slash
- **WHEN** the native metadata value is `Staunton\Owen`, whose historical single-slash output strictly reparses to the intended value
- **THEN** checked legacy-fidelity output retains the exact historical serialized bytes, while existing checked policy remains unchanged

#### Scenario: Unsafe or lossy slash sequence
- **WHEN** a terminal slash or another literal slash/quote combination would cause an invalid quoted tag or lose a literal source character under the defined styled semantics
- **THEN** emit a documented reversible representation or return a typed representability error, never a successful invalid/lossy record

#### Scenario: Control or forged tag content
- **WHEN** a source tag value contains NUL, CR, LF, DEL, or another control disallowed by the selected policy
- **THEN** return a typed error and restore output to the prior record boundary without publishing a partial or extra record

### Requirement: Shared ownership and qualification
PgnVault SHALL retain tag compatibility and validation ownership independently of physical database formats, with verified valid legacy byte fidelity and separate evidence for intentional malformed/lossy corrections in downstream native exports.

#### Scenario: Downstream binary producer
- **WHEN** CBVault uses the published checked legacy policy for decoded native metadata
- **THEN** the policy is invoked from the shared library, independent classic/2CBH legitimate exports preserve exact legacy bytes, and ordered native worker output is qualified before release
