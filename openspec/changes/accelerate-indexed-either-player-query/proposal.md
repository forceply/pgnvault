# Accelerate indexed exact either-player queries

## Why

PlyBridge's same-corpus, strict logical readback benchmark on PgnVault 0.4.1 exposes a large, repeated user-workflow gap in exact folded player queries. A selected game subset with a named player in either colour is a standard chess database search, not a microbenchmark. The 50,000 real CC0 games contained 78 matching games and 75 matching both player and position. PgnVault query-count medians were 0.921 s and 1.061 s respectively; first-page medians 0.687 s and 0.738 s. On the authored 100,000-game corpus, the same workflows matched 1,563 and 1,168 games at 0.501 s and 0.354 s. Existing exact per-record White/Black folded hashes appear unused in this OR expression. The source-level cause is specific and testable, not yet measured as a causal optimization result.

## What changes

Evaluate a bounded internal prefilter for the existing positive exact folded either-side player expression in disk-indexed PgnVault. Reuse existing validated record-entry hashes to identify proven nonmatches. The initial opt-in, test-only experiment retains every raw PGN span and slice-checksum verification the baseline would perform, and skips only demonstrably safe record construction, parsing and replay. Keep the original full path whenever a construction error, earlier error ordering, eligibility, collision, non-exact/undecodable record or unsupported expression cannot be proved safe. True no-read rejection is explicitly deferred until the existing integrity contract and adversarial error parity are independently proved; it is not part of the initial optimization.

- No new public query type, parser, storage format, index section, migration, or dependence on other physical format drivers.
- No changes to truth semantics, errors, cancellation, record identity, page ordering, or complete query verification.
- Do not weaken the pinned-source integrity contract: open-time full SHA-256 and per-query bounded seals do not replace per-record raw checks on the baseline path. No public feature or default behavior change during the test-only experiment.
- Compare exact current driver baseline to the isolated candidate in equal-work paired trials; only admit an optimization that improves actual workloads with durable correctness and resource evidence.
- This narrow proposal complements existing bounded disk-backed query work; it does not reopen general index architecture research.

## Capabilities

### New Capabilities
- `indexed-either-player-query`: conservative reuse of existing disk-indexed STR fingerprints for the precisely recognized positive either-player expression.

### Modified Capabilities
None externally. Existing ChessDB query/session contracts and on-disk index layout remain unchanged.

## Impact

Native `pgnvault-driver` disk-indexed query count, ID-page and applicable opening explorer paths only. Candidate implementation and downstream adoption require qualification. Publication, release version selection and any broader OR optimization are out of scope.

## Ecosystem Authority

ForcePly ADR-001: PgnVault is the sole shared PGN implementation; ChessDB owns query semantics and GigaChess owns legal board/move computation. Do not import other physical drivers or restricted-source implementation material.
