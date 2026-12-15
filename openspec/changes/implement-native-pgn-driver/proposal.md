# Implement native PGN driver (proposed, blocked pending owner decision)

## Why
Independent review rejects wholesale parser adoption and establishes a competitive but demanding performance envelope. A standalone tokenizer race is insufficient justification; make PGN an actual ChessDB source with reusable parser services and end-to-end query value.

## Scope
Stage independently consumable ForcePly-native byte/semantic core with early fused GigaChess SAN/moves2/replay, direct read-only driver, shared search, canonical and raw-copy output, optional source-validated acceleration. A generic parser or intermediate tree is not a prerequisite. Native performance and permissive licensing take precedence over engine-independent abstraction. Qualify before adding mutability or consumer migration. See design and docs/research/consolidation/2026-12-15-FOUNDATION-DECISION.md.

## Dependencies and constraints
Respect existing ADRs, exact approved GigaChess and ChessDB/Exec revisions, original bytes authoritative, no required sidecar. No restricted source, tests or unapproved handoffs. Separate research and implementation roles. Independent native code by default, no blanket permissive reuse. Do not close prior research change automatically.

## Performance acceptance
Target at least parity with the best qualified comparable implementations regardless of license and demonstrable leadership among permissive implementations on principal workloads. Higher-level queries complement rather than replace parser leadership. Independent paired evidence and explicit owner exceptions govern stable release.

## Activation
Owner must explicitly approve scoped implementation and gate disposition. G.1–G.3 remain open; either finish them or document owner-approved narrowing with remaining requirements preserved as later gates. No production changes, publication or consumer migration authorized by this proposal.
