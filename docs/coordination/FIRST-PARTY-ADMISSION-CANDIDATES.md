# First-party dependency admission candidates — 2026-12-15

Coordination preparation only; no dependency selected, installed into PgnVault, or admitted to Room 2. Existing independent reviewer HOLD and original synthesis gates remain binding.

## Published package receipts

Read crates.io version metadata and downloaded exact published crate archives from static.crates.io. SHA-256 of each archive matched registry metadata. Inspected normalized Cargo.toml and embedded .cargo_vcs_info.json without executing package code. All packages declare MIT and Rust 1.88. Source revision is embedded package metadata, not independent proof that every archived file equals the corresponding Git tree.

| Crate | Version | Embedded Git revision | Verified package SHA-256 |
|---|---|---|---|
| gigachess | 0.5.1 | 76dab009047e4e852b204f230fa4eb25ac49e82c | 22c969da2e614fc4d78290ac210ccd406aa9c7d739896bdca9e9d16819118c5c |
| chessdb | 0.4.0 | 86bdaeb75f037595f6a580a410e8b636ea8bb2b3 | 414dad2a1bce899dd3c95665aa1a43255601736b22d05b665ea32795d511f119 |
| chessdb-exec | 0.4.0 | 86bdaeb75f037595f6a580a410e8b636ea8bb2b3 | f5621c91bc37b9afe07a6db670b26c59b5fae70af28036591ce9cf7d5c356d3a |
| chessdb-conformance | 0.4.0 | 86bdaeb75f037595f6a580a410e8b636ea8bb2b3 | 4f18927bac090b9e799236d9689ad2971c7871d55e55cf2ab738d54f5c44d5f0 |
| cbvault | 0.6.0 | 1833ee88e2c6ceab53e8ad470e2fe2abadc0e4a9 | 3ca7c234efa9720d7088f5295aa239cbc86461fd687bcc676d326f83ce033fab |

The three ChessDB packages resolve to the forceply/chessdb repository; GigaChess and CBVault are currently itshak/gigachess-rs and itshak/cbvault. Registry reports these as latest stable versions at inspection. GigaChess 0.6.0 is not published at this checkpoint.

## Shared identity and proposed scope

- GigaChess 0.5.1: no default feature; parallel and pext optional. Core native semantic dependency candidate.
- ChessDB 0.4.0: depends on GigaChess 0.5.1 with default features disabled; optional serde. Shared logical contract candidate.
- ChessDB Exec 0.4.0: depends on ChessDB 0.4.0 and GigaChess 0.5.1; native/reference execution candidate.
- ChessDB Conformance 0.4.0: depends on ChessDB 0.4.0. Independent test-only candidate.
- CBVault 0.6.0: exactly pins GigaChess =0.5.1, ChessDB =0.4.0 (serde) and Exec =0.4.0, plus cbvault-chess and cbvault-format =0.6.0. Existing baseline/consumer only; no dependency from PgnVault core to concrete CBVault.
- Manifest versions establish compatibility of declared requirements, not actual resolved dependency/feature identity. Resolve and inspect the real lock once the independent synthesis environment is admitted.

## Notice and source admission

GigaChess archive includes LICENSE, THIRD_PARTY_NOTICES.md and licenses/UltraChess-MIT.txt; preserve and review applicable notices, existing approved first-party provenance and any transitive obligations. ChessDB packages contain LICENSE and NOTICE. CBVault contains LICENSE; separately inspect its companion packages and existing repository provenance/notice requirements if admitted. No blanket first-party clearance, no new external source imports.

## Future independent synthesis tasks

1. Reviewer approves exact package/archive scope and source provenance, including archive-to-source reconciliation, runtime/dev/build/feature dependency closure and distribution notices.
2. In the admitted independent workspace resolve exact coherent package versions; inspect cargo metadata and cargo tree -d/-e features for nominal identity and accidental restricted dependencies. Keep independent oracle packages out of production dependency closure.
3. Verify actual approved APIs for byte-oriented SAN admission, canonical moves2, Board96 replay, Chess960/FEN, annotation and query capabilities. Identify missing upstream primitives as requirements only; do not presume API or optimize by copying restricted competitor material.
4. Qualify actual end-to-end native paths against frozen baseline and external comparable outputs, including shared version changes separately. No use of unpublished 0.6.0 or other research candidate without explicit admission and qualification.
5. Keep core usable without concrete drivers, preserve acyclic dependency graph, no mandatory generic token/tree transformation. Do not create a new Cargo workspace, production code, or dependency lock until owner-approved synthesis admission.

## Outstanding coordination gates

Room 1-W three targeted HOLD items; Room 1-P formal reviewer intake; applicable core lab acceptance and staged residual scope; approved merged immutable clean specification; verified sequential archive/access/context separation; owner admission. This package inventory is preparatory only, does not close any OpenSpec task or authorize implementation.
