# pgn-foundation-research Specification

## Purpose
Establish evidence-based and provenance-qualified selection of a high-performance native PGN foundation. Preserve discovery, independent matched-workload qualification and owner approval requirements throughout the successor development changes.

## Requirements

### Requirement: Broad reproducible discovery
The research SHALL search broadly across programming languages, registries, public hosting services, code search, obscure and recent projects, forks, archived implementations and applications, documenting search coverage, candidates, exclusions and limitations rather than treating the initial seed list as complete.

#### Scenario: A promising obscure implementation is discovered
- **WHEN** an independent search identifies a potentially relevant PGN implementation
- **THEN** the ledger records its URL, exact revision, scope, provenance, capabilities and disposition before foundation selection.

### Requirement: Provenance-qualified reuse
The project SHALL permit direct copying, porting or forking only after documented license, source ancestry, file-level notice and dependency qualification, and SHALL isolate restricted-source research from implementation.

#### Scenario: A permissive project contains uncertain source
- **WHEN** a candidate advertises a permissive license but file-level ancestry remains uncertain
- **THEN** its code is excluded until reviewed and cleared.

#### Scenario: A restricted competitor leads a benchmark
- **WHEN** a GPL or otherwise restricted candidate outperforms admissible implementations
- **THEN** it is used as a pinned external behavioral oracle with a reviewer-approved clean-room handoff, not an implementation source.

### Requirement: Equal-work independent correctness
Research prototypes SHALL preserve exact game boundaries, logical metadata, legal replay, annotations and variation coverage for their declared supported modes, with explicit diagnostics and no silent omissions.

#### Scenario: A faster scanner omits required output
- **WHEN** a candidate skips annotations, validation or another requested operation
- **THEN** it is excluded from that equal-work comparison and measured only in its declared mode.

### Requirement: Reproducible performance qualification
Research SHALL compare current CBVault and applicable ecosystem baselines, leading admissible and black-box competitors, and candidate prototypes on fixed lawful inputs with paired timings, resource measurements and reproducible receipts.

#### Scenario: An improvement is proposed for adoption
- **WHEN** a candidate is proposed as a canonical foundation
- **THEN** representative current CBVault PGN workloads demonstrate a meaningful reproducible improvement without credible relevant regression, independent parity passes, and downstream value is evidenced; otherwise it remains experimental.

### Requirement: Shared ecosystem integration
The design SHALL use qualified GigaChess Board96 and canonical moves2 and ChessDB logical contracts, retain native execution freedom, and avoid circular dependencies or competing storage and chess semantics.

#### Scenario: A PGN consumer is migrated
- **WHEN** a subsequent approved change integrates CBVault, BlindBase or PlyBridge
- **THEN** consumer-specific parity, performance, source fidelity and rollback gates are satisfied before migration.

### Requirement: Exploratory lifecycle
The research SHALL produce a documented go/no-go recommendation and SHALL NOT authorize publication, stable API freeze or production consumer migration.

#### Scenario: No prototype meets the adoption gate
- **WHEN** evidence fails to establish the required improvement or provenance
- **THEN** the dossier recommends iteration, narrowed scope or no-go with unresolved blockers.
