# Tasks (`synthesize-native-pgn-foundation`)

## Completed by Room 2 Synthesis Architect
- [x] Read `/etc/ai-agents/{AGENTS.md,CLEANUP.md}` and pass `/usr/local/bin/ai-disk-check`.
- [x] Verify 12/12 `candidate/` checksums against `CANDIDATE-SHA256SUMS` (zero `.git`) and 7/7 `PGNVAULT-CLEANROOM-1.0.0` documents against `MANIFEST.sha256` (`378d6702a9977cb906ae9701808edf65512466a30b5545605b548e9d62b1029d`).
- [x] Verify SHA-256 archive pins, VCS SHAs, Cargo manifests, feature graphs, and notices for both initial (`0.5.1`/`0.4.0`/`0.6.0`) and owner-directed amended (`AMEND-DEPS-001`: `gigachess 0.6.0`, `chessdb 0.5.0`, `chessdb-exec 0.5.0`, `chessdb-conformance 0.5.0`, `cbvault 0.7.0`) crates.io MIT releases, plus the 4 allowlisted public lab files.
- [x] Complete Gate `G-API-1` symbol-level API audit against unpacked `gigachess 0.6.0`, `chessdb 0.5.0`, and `chessdb-exec 0.5.0` (`REQ-GC-02..05` and `REQ-CDB-01..02` satisfied; `REQ-GC-01` strict SAN gap documented with two clean resolution options).
- [x] Freeze independent native architecture, acyclic crate/module graph, source-authority/lifetime model, fused-vs-staged execution paths, and all normative contracts (`N01`–`N12`).
- [x] Complete `N01`–`N12` to `P0`–`P8` / `Q0`–`Q4` / `O01`–`O16` traceability and expanded original golden fixture plan (`C01`–`C08`, `G01`–`G12`).
- [x] Specify `blocking-wait-v2` experiment matrix (`E01`–`E08`), `pgnvault-testkit` foundation, memory/latency/parallel budgets, neutral external oracle request spec (`ORACLE-REQUEST-SPEC.json`), and risk/exclusion/deferred ledgers.
- [x] Materialize OpenSpec updates, `SYNTHESIS-DOSSIER.md`, `ORACLE-REQUEST-SPEC.json`, `REVIEWER-PROMPT.md`, and immutable `SYNTHESIS-DOSSIER.sha256` into `synthesis-out/` without modifying `candidate/` or `packet/`.

## Remaining Acceptance Gates (Next Steps — Outside Room 2 Synthesis Role)
- [ ] **Independent Synthesis Reviewer Audit:** Separate reviewer verifies `SYNTHESIS-DOSSIER.sha256`, audits all 6 deliverables + clean-room compliance, ratifies `AMEND-DEPS-001` (`0.6.0`/`0.5.0`/`0.7.0`), and issues formal `ACCEPT` disposition.
- [ ] **Owner Decision on `REQ-GC-01` & Stage Promotion:** Owner chooses Option A (strict SAN grammar + `Board` bitboard admission in `pgnvault-core::san` on `gigachess 0.6.0`, zero upstream wait) or Option B (add `resolve_san_typed` in `gigachess 0.6.1` first), and grants explicit approval to launch `implement-native-pgn-core`.
- [ ] **Restricted Oracle Lane Activation (required before core promotion):** Lab operator completes `ADMISSION.md §4` harmless representative dry-run + access-denial attestation to lift oracle `HOLD`.
