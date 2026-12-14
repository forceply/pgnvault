# ADR 0001 — Exploratory lifecycle and ecosystem boundaries

Status: Adopted as initial guardrail; implementation pending.

PgnVault is a research project, not a release commitment. GigaChess is the only chess computation dependency: Board96, canonical 16-bit moves2 and qualified SAN/replay. ChessDB owns logical game, annotation, capability and query contracts; native execution is permitted. Preserve a dependency DAG: low-level PGN services may be factored into a leaf crate if needed by CBVault, with a separate driver adapter; no CBVault/BlindBase dependency in core, no ChessDB dependency on concrete drivers. Do not duplicate shared semantics. Pin approved compatible versions and validate consumer integration before proposing migration.
