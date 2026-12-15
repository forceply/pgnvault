# Competitive PGN performance laboratory — research only

Owner correction: no production parser implementation or further S-series tuning until broad competitive measurement, provenance review, and a foundation decision. The lab is deliberately isolated from main; do not merge oracle dependencies or source into MIT production code. Restricted libraries execute only through public API/CLI adapters in the benchmark lane. No restricted implementation source or upstream fixtures may be inspected by implementation agents. Any later restricted-source research requires a separate researcher and independent reviewer-approved standalone behavior/algorithm specification and quantitative targets. Source copying is permitted only from cleared permissive files and dependency closure.

## Workload contract
- B0 game count / skip: count only; range allocation or other extra work disclosed. Never rank against SAN parsing.
- B1 mainline lexical traversal: count games, mainline plies and ordered per-game ply-count fingerprint; no legality requirement. Different SAN token representations are disclosed. Counts are preliminary parity, not full semantic equivalence.
- B2 mainline replay/decoded moves: same count/fingerprint, legal SAN replay with an independent engine where supported. An owning decoded-move array and streaming visitor are distinct output profiles. Stronger move-identity and terminal-position fingerprints required before final ranking.
- B3 full annotation/variation traversal, B4 owning lossless tree, B5 writing, B6 compressed/streaming, B7 queries and parallel scaling: required follow-on adapters; do not claim equivalence to B0–B2.
- pgn-extract CLI check is a separate semantic-validation product workload (process timing includes I/O, diagnostics and additional work). It is not ranked against visitor-only callbacks.

## Protocol
Same architecture, same job, same resident corpus bytes, rotated rounds, raw timing and process RSS/CPU via GNU time, explicit failures/unsupported cases. Input read outside adapter timer except CLI, report whole-process wall separately. Pin upstream commit/package, record toolchain and lockfile; compare only same output/contract with verified parity. No claim that timing a counter establishes parser correctness. Multi-platform, full SAN/position and annotation parity are acceptance gates, not optional. One-worker default; freeeve receives one worker and GOMAXPROCS=1. Full scale and parallel modes follow screening.

## Corpus policy
Lichess CC0 official complete game archives; independently check export layout and final result. Existing CBVault public benchmark corpus is separately authorized and hash-pinned in its native manifest, source CC0 plus original annotations. Reuse approved assets and export pinned CBVault, record hashes and source expected mainline/variation counts. No commercial Mega or private dataset on public CI. Private gold may only be processed locally with owner permission. Only compact summaries, locks and metadata are artifacts; no binaries, restricted source or raw game data.

## Initial adapters
pgn-reader + Shakmaty 0.29.2/0.30.3 (GPL, skip/lexical/legal), Disservin chess-library (MIT, visitor lexical/legal candidate), freeeve/pgn v3 (MIT, owning decoded output), python-chess (GPL, semantic visitor), pgn-extract (GPL, standalone CLI), CBVault splitter (internal count/range baseline). No copying or foundation selection. Broad candidate inventory and adapter queue are mandatory; more performant native candidates, older forks and obscure parsers may win. The first wave is not the complete lab.

## Wave 2
Includes exact development revision of pgn-reader/Shakmaty a5e14dd26c20d95bf41be0bb5e9165400e345fe6 alongside released versions; Rust 1.99.0 for both, same runner. Adds openpgn fixed-array parser (no RAV support), chessnote owning game parser, @echecs/pgn 5.0.0, @mliebelt/pgn-parser 1.5.0, chessops 0.15.2 (GPL oracle). Whole-database materialized trees are separate profiles. Resource limits and mismatches remain explicit. Adds extreme CBVault corpus (10,000 games, over 10M variation plies) to initial screening. pgn-extract explicit build target and ELF lookup correct prior executable discovery failure. No algorithm source from GPL projects is inspected or incorporated.

## Wave 3
Adds full variation lexical and legal visitor traversal for the two pgn-reader versions. The legal visitor saves the position before each move and restores parent state across RAVs. Compare total and mainline ply counts against independently pinned corpus manifests; comment/NAG/variation counts are diagnostic, not yet fully qualified. Adds esca 0.4.1 owning-tree API (separate permissive workspace; all plies counted). pgn-extract 26-08 official archive SHA-256 pinned; correct build/bin output and documented report flags. Adds CBVault standard million-game corpus to the matrix. No new PgnVault parser code. Failed adapters stay visible.

## Native candidates lane
Pinned Hyvok/chessparser (21ccccb3) and fwttnnn/libpgn (502bc029) run as isolated original public-API adapters. Hyvok's GameIterator measures streaming file reads and owned board snapshots (different profile from pgn-reader's resident visitor); libpgn counts mainline and all alternative plies in its materialized tree. Both must pass corpus parity; any unsupported input or API mismatch remains a failed screen, not evidence of inferior algorithms. The lane runs on Lichess 25K and CBVault smoke/rich with released and development pgn-reader and esca reference adapters. Only selected adapters build in this lane.
