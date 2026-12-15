# ADDED Requirements

## Requirement: Direct authoritative PGN access
The driver SHALL support direct read-only ordinary PGN without conversion or persistent indexes. Stream and seekable capabilities SHALL be explicit.
### Scenario: Unindexed seekable file
- **GIVEN** a lawful valid PGN corpus and no sidecar
- **WHEN** the caller lists, filters, retrieves and exports games
- **THEN** results match independent game identities and source bytes where raw-copy is requested.

## Requirement: Shared chess semantics
The codec and driver SHALL use qualified GigaChess and ChessDB logical contracts without alternate board or query semantics.
### Scenario: Rich game tree
- **GIVEN** annotated standard and Chess960 games with FEN, nested variations, comments and NAGs
- **WHEN** decoded and queried
- **THEN** canonical moves, branch identities, positions and annotation payloads match independent expected outputs.
### Scenario: Unsupported coverage
- **GIVEN** a predicate or variant outside the advertised capabilities
- **WHEN** requested
- **THEN** an explicit unsupported result is returned, not silently reduced coverage.

## Requirement: Byte-oriented bounded parsing
Explicit-length input, error policies, limits and cancellation SHALL prevent silent truncation and unbounded implicit buffering.
### Scenario: Short reads and malformed input
- **GIVEN** fixtures split at every byte boundary including NUL, huge comment and truncated tag
- **WHEN** parsed under a documented policy
- **THEN** equivalent valid outputs or deterministic typed diagnostics and recovery coverage are produced.

## Requirement: Source-preserving and canonical output
Raw-copy and canonical writer SHALL have separate contracts.
### Scenario: Round trip
- **GIVEN** games with original whitespace, duplicate/unknown tags and annotations
- **WHEN** raw-exported or canonicalized
- **THEN** raw-copy preserves exact selected bytes and canonical roundtrip satisfies documented independent semantic expectations.

## Requirement: Optional acceleration is disposable
### Scenario: Changed source
- **GIVEN** an index created for one source revision
- **WHEN** source changes or cache is corrupted
- **THEN** stale results cannot be served; fallback or rebuild is explicit.

## Requirement: Measured and provenance-gated delivery
### Scenario: Candidate acceptance
- **GIVEN** exact paired benchmarks and independent correctness evidence
- **WHEN** a component or public performance claim is proposed
- **THEN** measured comparable outputs, uncertainty, pins and attribution are retained and applicable reviewer/owner approval obtained before reuse, migration or release.
