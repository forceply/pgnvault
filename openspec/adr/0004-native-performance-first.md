# ADR 0004 — ForcePly-native performance-first core

Status: owner-endorsed architectural direction (2026-12-15); detailed implementation and provenance activation pending. Extends ADR 0001 without changing its acyclic dependency or canonical semantics rules.

## Decision
PgnVault is first a native ForcePly processing library and PGN driver. Independently consumable core modules are desired, engine-independent generic abstractions are not a requirement. The core may depend directly on GigaChess. Responsibilities do not impose execution boundaries: directly resolve SAN to canonical moves2, fuse Board96 replay and native predicate/annotation processing when measured beneficial, and avoid unnecessary generic representations, conversions, virtual dispatch, allocations and owning trees. Retain raw source and lexical APIs when explicitly requested, not as mandatory internal output. ChessDB/Exec own shared logical semantics; no alternate board/encoding/database engine. Preserve exact required correctness, explicit coverage, bounded resources and source authority.

## Performance and distribution
Highest practical performance and permissive licensing are principal differentiators. Stable delivery requires best-class external parity and measured leadership among qualified permissive references on principal comparable profiles, with additional direct query value. Prefer measurable end-to-end native advantage over API generality; benchmark alternatives before selecting a fused implementation. Report per-profile uncertainty, regressions, ties and unsupported cases; do not advertise unsupported universal leadership. Only the owner may approve a documented scope exception. No license or validation compromise for speed.

## Consequences
Move native semantic experiments into M1; do not freeze generic parser APIs first. Select actual crate boundaries after profiling and dependency review. Reuse qualified GigaChess primitives, coordinate any missing admission APIs upstream, and retain separate core access for CBVault and other consumers without concrete driver dependencies. No code or port authorization, no restricted handoff approval, no automatic closure of G.1–G.3.
