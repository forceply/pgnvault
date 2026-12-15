# Permanent laboratory coverage ledger

Status: partial qualification; HOLD. A passing subprofile is not full
workload admission. Historical timing epoch results support correctness only.
The following are the required workload families, with known retained evidence
and explicit uncovered obligations. No restricted rebuild is authorized here.

| Family | Qualified subprofile | Outstanding |
|---|---|---|
| P0 | Canonical range identity, 25K/100K/rich/extreme/1M | Arbitrary grammar, malformed recovery, current internal pin |
| P1 | Four selected raw headers, skip request | General escaped/duplicate tag policy, selective predicate matrix |
| P2 | Seven exact counters on canonical corpus | Restricted panel, malformed/edge policies |
| P3 | Ordered lexical payloads, canonical corpus and fixtures | All diagnostic/chunk boundaries, restricted panel |
| P4 | Pretokenized standard moves2, five FEN/Chess960 fixtures | Fused PGN-to-legal moves2, full-position parity, current internal pin |
| P5 | Pretokenized variation words and branch-restoration fixtures | Annotation attachment, arbitrary roots beyond curated fixtures |
| P6 | Native CBH/2CBH exact export | Native PGN round-trip and canonical writer |
| P7 | File and compressed-pipe ordered SAN projection | Arbitrary chunking, diagnostic equivalence, bounded memory proof |
| P8 | Native parallel export | Native parallel parse scheduling, preparation/merge/aggregate RSS |
| Q0 | Classic CBH result/year selection, first page and retrieval | 2CBH identities, warm session, additional metadata semantics |
| Q1 | Square occupancy and persistence | Exact position and transpositions, variant roots |
| Q2 | Queen count, pawn structure and compound predicates | Alternatives, mirrors, temporal/variation/annotation coverage |
| Q3 | Root continuation score buckets and two ID pages | Non-root/transposed search, rating aggregates and ranked pages |
| Q4 | Prepared root execution including preparation | Independent repeat, cache persistence/reopen/invalidation and amortization |

Cross-cutting outstanding requirements: current ForcePly version approval,
restricted oracle admission and matched panel, reviewer-approved thresholds,
portable hosted performance runners (all four gate-test platforms now passed;
performance runners still Linux-only), complete build provenance,
allocation/first-result timing, aggregate memory, required tier matrix,
independent acceptance and release gating. No OpenSpec task is claimed closed.

## Repeat checkpoint

Two independent Q3 opening runs (49539123704 and 49539200885) passed
correctness and build/input-integrity gates. Three pairs are incompatible
under the proposed strict hardware-class rule; the matched ARM64 rich pair
is inconclusive because of A/A2 noise. No speedup is promoted.
Corrected-epoch P4 and P5 runs (49539206598 and 49539211048) passed all
12 hosted jobs and all 144 measured executions. Exact-position membership
and transposition profiles remain open.

## Corrected scale and writer checkpoint

Runs 49551410658 (18 groups / 216 executions) and 49551416210 (8 groups /
144 executions) passed exact parity. Both use blocking-wait-v2. All 18
scale groups satisfy the proposed noise criterion; all eight writer groups
show directional improvement requiring independent repeat. No performance
promotion. All 196 retained paired groups / 2,520 executions validate.

The fixed core matrix in core_matrix.py independently enumerates 62 required
partial-baseline groups on Linux x64 and ARM64, including P0–P5, P7 and the
P6/P8 native-export subprofile. All 62 are present and valid. Missing receipts,
wrong epochs, wrong comparator pins or wrong role/architecture fail this
checkpoint gate. It verifies retained evidence, not new benchmark execution.
It does not imply full OpenSpec coverage, restricted-panel admission, exact-head
qualification, or approval to defer any remaining workload.

Scaffold run 49551411911 failed overall: Linux and Windows passed, macOS
cancelled. No macOS performance claim or cross-platform gate closure.

## Core fixture extension

P5 FEN-rooted promotion, en-passant and Chess960 branch restoration fixtures
pass locally. Full-corpus tagged-stream validation has been implemented but
requires hosted results. P7 refill-capacity challenge passed 28 of 42 checks;
4096-capacity configuration failed and its support status is unverified.
Arbitrary chunk/diagnostic coverage remains open. macOS gate runner label
changed to macos-latest, which has succeeded for scaffold jobs, not yet for
the new gate test run. No platform requirement waived.

## Hosted core fixture closure

Exact head 81387d5b5ed3e5923c94ae45eecddfe13363d1fc: runs 49594039479
(P5), 49594039508 (P4), 49594039544 (P1/P7), 49594039522 (gate tests)
and 49594039528 (scaffold) completed 23/23 jobs successfully. All 120
semantic/tree fixture observations and all 12 tagged-stream projections
passed. Each corpus's framed digest agrees across rebuilds and architectures.
The fixed 62-group gate now binds these observations to the independent
historical gold digests and fixture expectations. The macOS test-gate
blocker is resolved; cross-OS performance is not qualified. Across retained
paired receipts: 220 groups, 2,808 executions, no receipt validation failures.
No restricted oracle or production dependency has been admitted.
