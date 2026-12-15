## ADDED Requirements

### Requirement: Direct authoritative PGN access
The driver SHALL support direct read-only ordinary PGN without conversion or persistent indexes. Stream and seekable capabilities SHALL be explicit.
#### Scenario: Unindexed seekable file
- **GIVEN** a lawful valid PGN corpus and no sidecar
- **WHEN** the caller lists, filters, retrieves and exports games
- **THEN** results match independent game identities and source bytes where raw-copy is requested.

### Requirement: Shared chess semantics
The codec and driver SHALL use qualified GigaChess and ChessDB logical contracts without alternate board or query semantics.
#### Scenario: Rich game tree
- **GIVEN** annotated standard and Chess960 games with FEN, nested variations, comments and NAGs
- **WHEN** decoded and queried
- **THEN** canonical moves, branch identities, positions and annotation payloads match independent expected outputs.
#### Scenario: Unsupported coverage
- **GIVEN** a predicate or variant outside the advertised capabilities
- **WHEN** requested
- **THEN** an explicit unsupported result is returned, not silently reduced coverage.

### Requirement: Byte-oriented bounded parsing
Explicit-length input, error policies, limits and cancellation SHALL prevent silent truncation and unbounded implicit buffering.
#### Scenario: Short reads and malformed input
- **GIVEN** fixtures split at every byte boundary including NUL, huge comment and truncated tag
- **WHEN** parsed under a documented policy
- **THEN** equivalent valid outputs or deterministic typed diagnostics and recovery coverage are produced.

### Requirement: Source-preserving and canonical output
Raw-copy and canonical writer SHALL have separate contracts.
#### Scenario: Round trip
- **GIVEN** games with original whitespace, duplicate/unknown tags and annotations
- **WHEN** raw-exported or canonicalized
- **THEN** raw-copy preserves exact selected bytes and canonical roundtrip satisfies documented independent semantic expectations.

### Requirement: Optional acceleration is disposable
Any later acceleration SHALL remain disposable and validated against the authoritative source revision. Implementation is gated by qualify-pgn-acceleration-and-release.
#### Scenario: Changed source
- **GIVEN** an index created for one source revision
- **WHEN** source changes or cache is corrupted
- **THEN** stale results cannot be served; fallback or rebuild is explicit.

### Requirement: Measured and provenance-gated delivery
Candidate promotion SHALL require independent correctness, equivalent-work performance and provenance approval.
#### Scenario: Candidate acceptance
- **GIVEN** exact paired benchmarks and independent correctness evidence
- **WHEN** a component or public performance claim is proposed
- **THEN** measured comparable outputs, uncertainty, pins and attribution are retained and applicable reviewer/owner approval obtained before reuse, migration or release.

### Requirement: ForcePly-native performance-first execution
The independently usable core SHALL permit direct use of qualified GigaChess and native moves2/Board96 processing. Modularity SHALL NOT require generic token/SAN objects, alternate move encoding, intermediate owning trees, or dynamic dispatch on native hot paths. Raw event APIs SHALL be explicit selectable outputs, not mandatory internal boundaries.
#### Scenario: Native semantic consumption
- **GIVEN** a caller requests canonical moves2, native replay or query results
- **WHEN** processing a lawful corpus
- **THEN** the implementation may fuse lexical recognition and native semantics, avoids unnecessary materialization/conversions, and retains exact applicable output and validation obligations.
#### Scenario: Architectural candidate comparison
- **GIVEN** alternative direct and staged paths with equivalent work
- **WHEN** choosing the production path
- **THEN** independent paired throughput, latency, allocation and resource measurements justify the selected design; no generic abstraction is preferred solely for portability to other chess engines.

### Requirement: Competitive performance leadership
Stable release SHALL require measured parity with the best credible qualified external reference irrespective of license and measured leadership among qualified permissive references on principal comparable workloads, subject only to explicit owner-approved scoped exceptions.
#### Scenario: Qualification and claims
- **GIVEN** matched outputs, fair compiler settings, exact source/corpus pins, paired runs and a predeclared measurement uncertainty rule
- **WHEN** comparing performance across principal profiles and platforms
- **THEN** parity and leadership are assessed per comparable profile, no material regression is hidden by aggregation, and claims describe only demonstrated results; ties or failures are disclosed. Additional query capabilities do not waive parser gates.
