# Archival disposition

Archived by owner direction as superseded with transfer, not all tasks complete. See docs/research/consolidation/RESEARCH-CLOSURE.md for exact task-to-successor mapping. Unchecked obligations remain binding in successors.

## 1. Discovery and provenance
- [ ] 1.1 Establish research roles/worktrees, provenance boundaries, approved internal handoff and public-data rules.
- [ ] 1.2 Execute broad multi-language multi-platform discovery from design R0, including obscure/recent repositories, code search, registries, forks and application parsers; record queries and pagination.
- [ ] 1.3 Expand through independent discovery paths and citation/dependency chains; document coverage saturation, gaps, duplicates and exclusions.
- [ ] 1.4 Pin candidate versions, audit source ancestry, licenses, files, dependencies, notices and fixtures; classify reuse vs external oracle.
- [ ] 1.5 Inventory CBVault, GigaChess, ChessDB/Exec, approved BlindBase, PlyBridge and PlyByte PGN-related functionality; identify reusable code and exact baseline revisions.

## 2. Baseline and correctness
- [ ] 2.1 Freeze lawful corpus manifest and independent expected outputs; include malformed/annotated/variation/Chess960/chunk boundary cases.
- [x] 2.2 Build matched-workload benchmark harness with resource accounting, raw samples, commands, compiler and machine receipts.
- [ ] 2.3 Measure current CBVault splitting/writing, GigaChess semantic codec and other applicable internal baselines, independently of application write overhead.
- [ ] 2.4 Measure strongest permissive candidates and best-in-class restricted executables, including current pgn-reader and pgn-extract where applicable; no source crossover.
- [ ] 2.5 Review independent semantic parity and establish target matrix and adoption criteria before optimizing.

## Mandatory pre-implementation gate (owner correction)
- [ ] G.1 Complete the competitive lab across all credible discovery leads, including permissive and restricted projects, current and historically important versions. Every lead must have an adapter/result or a justified exclusion. Do not substitute repository stars or author claims for measured evidence.
- [ ] G.2 Run actual CC0 Lichess and qualified CBVault PGN corpora at 25K/100K/1M, rich/extreme annotations and scale where supported. Separate count/skip, lexical, semantic, full variations, tree, write, streaming and parallel workloads; preserve errors, RSS, exact output parity and raw paired results.
- [ ] G.3 Identify measured winners per workload; independently audit exact permissive paths and dependency closure, or isolate restricted research and require screened clean-room handoffs. Owner approves foundation decision before any further implementation experiment.
- Prior S0-S2 are historical exploratory evidence only. Stop further S-series tuning; do not interpret their baseline-only gains as competitive qualification.

## 3. Isolated experiments (blocked until G.1–G.3)
- [ ] 3.1 Extract admissible internal baseline and test scanner/tokenizer candidates and licensed ports against it.
- [ ] 3.2 Investigate structural scanning, parallel scheduling, streaming, compression and metadata extraction; retain failed experiments.
- [ ] 3.3 Investigate GigaChess SAN/moves2/fused replay and full annotation/variation semantics using qualified revisions only.
- [ ] 3.4 Investigate native ChessDB selective query, opening explorer, optional indexes and cache economics; no second native storage engine.
- [ ] 3.5 Investigate writer and source-preserving operations with CBVault baseline parity and performance.
- [ ] 3.6 Qualify winners at 25k/100k/1M and larger where warranted, single/four/max worker, native cross-platform; publish sanitized reproducible evidence.
- [ ] 3.7 Verify meaningful CBVault improvements and downstream applicability; identify any regressions and blockers.

## 4. Decision and handoff
- [ ] 4.1 Produce dependency DAG, package-boundary options, canonical semantics and consumer migration/rollback plan for CBVault, BlindBase and PlyBridge.
- [ ] 4.2 Deliver complete research ledger, notices, benchmark dossier, correctness evidence, candidate comparison, and go/no-go recommendation.
- [ ] 4.3 Independent reviewer verifies provenance, parity and performance; owner explicitly decides implementation scope. Do not publish, migrate consumers or archive this change without approval.
