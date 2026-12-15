# Implement native PGN driver (proposed, blocked pending owner decision)

## Why
Independent review rejects wholesale parser adoption and establishes a competitive but demanding performance envelope. A standalone tokenizer race is insufficient justification; make PGN an actual ChessDB source with reusable parser services and end-to-end query value.

## Scope
Integrate the independently qualified native core into a direct read-only ChessDB driver, shared queries and raw/canonical export. Core implementation is separately tracked in implement-native-pgn-core; optional acceleration and release in qualify-pgn-acceleration-and-release. A generic parser or intermediate tree is not a prerequisite. Native performance and permissive licensing take precedence over engine-independent abstraction. Qualify before adding mutability or consumer migration. See design and docs/research/consolidation/2026-12-15-FOUNDATION-DECISION.md.

## Dependencies and constraints
Respect existing ADRs, exact approved GigaChess and ChessDB/Exec revisions, original bytes authoritative, no required sidecar. No restricted source, tests or unapproved handoffs. Separate research and implementation roles. Independent native code by default, no blanket permissive reuse. Do not close prior research change automatically.

## Performance acceptance
Target at least parity with the best qualified comparable implementations regardless of license and demonstrable leadership among permissive implementations on principal workloads. Higher-level queries complement rather than replace parser leadership. Independent paired evidence and explicit owner exceptions govern stable release.

## Activation
Requires accepted establish-pgn-cleanrooms, qualify-pgn-competitive-lab, synthesize-native-pgn-foundation and implement-native-pgn-core. Archived research residual requirements remain in successor changes. Owner approves driver scope separately. No production changes, publication or consumer migration authorized by this proposal.
