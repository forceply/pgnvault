# Competitive lab status — research only

Owner direction remains: no implementation or source copying before full competitive lab, independent provenance review and owner foundation approval.

| Lane | Immutable candidate | Hosted run | Status at capture |
|---|---|---|---|
| Wave 1 | a4c05337db6b4ce7f7ec291aa2ddec08aae451a0 | 49427481764 | 10/10 jobs, all receipts; pgn-extract unresolved |
| Wave 2 | 153ae24a10bb1c42b6d63b04309e820e4e7d98b1 | 49427856924 | Four receipts captured; extreme pending |
| Wave 3 | 6a02f4dcb683e0dd1a1d840b4c6047c80a26a9e3 | 49428701236 | Full variations, esca, CBVault standard, pgn-extract repair, running |
| Native candidates | bfd0fb83bb3353114cd42ea512698f24d54c5829 | 49428933405 | Hyvok and libpgn, alongside esca and pgn-reader reference, submitted |

First wave confirmed pgn-reader as measured leader on skip, parsed SAN and legal visitor profiles. On 1M real Lichess games (67,507,026 plies), x64 2,645.85 MB/s skip, 627.51 lexical, 182.92 legal. ARM64 2,150.31, 547.24, 191.16 respectively. CBVault range output and freeeve owned move output cost more work. No winner across every profile yet.

Mandatory remaining work: exact move identity and final positions, annotation/variation event parity, same-output skip/range, owning output and streaming comparators, GigaChess SAN/moves2 baseline, historical mmap pgn-reader releases, parallel and compressed workload, full native/query/writer benchmarks, complete candidate adapter/exclusion ledger and qualified permissive path audit. No inference of source eligibility from measured speed or repository-level license. Restricted source remains inaccessible to implementation roles; only public interface oracle execution in the lab.

## Next qualification checkpoint
Wave 2 completed 6/6, extreme included. Wave 3 four completed receipts at capture; complete variation lexical and legal replay on CBVault rich matches 17,353,987 plies. pgn-extract 26-08 now builds and executes; exit-only profile not qualified for semantic ranking. esca owning-tree profile passes total count, not exact annotation identity. Native lane completed 6/6, Hyvok missing spdlog and libpgn abort/segfault unresolved. Hyvok repair 9844967ed0e1d94198faf60f6a1b46f37c1d89cb adds declared logging dependency and records installed versions.

New semantic lane research/competitive-lab-semantic at e95744cf0b3b75a1034fa90d59a22273c66b361a: identical pretokenized SAN input, separate GigaChess 0.5.1 and Shakmaty 0.30.3 workspaces, canonical moves2 output with exact SHA-256 parity each paired round, excludes PGN traversal and output I/O, three corpora/two architectures. Initial adapter start-position API corrected. No results accepted yet. No production implementation.

## Semantic and historical checkpoint
- Exact SAN comparison 49429740501 completed 6/6, 72 samples; per-corpus canonical moves2 stream hashes identical across engines, all rounds and architectures. GigaChess 0.5.1 time reduction 8.37–17.97% vs Shakmaty 0.30.3. Pretokenized mainline standard-start workload only; not final board state, annotation, end-to-end PGN or current development Shakmaty comparison. GigaChess remains baseline.
- Historical and streaming lane 31cc08592a7f459c8f99514ccb53c93e74b02be5, run 49430513025: pgn-reader 0.9.0 (resident slice), 0.26.0 (buffered), 0.29.2 and current pinned development; file stream and max-64-byte memory read profiles for current versions. Author documented historical regression in https://github.com/niklasf/rust-pgn-reader/issues/12. No historical performance claim until receipts.
- Hyvok repair run 49429744563 completed 6/6. Builds now pass; JSON decoding of mixed stdout still fails. Result-line isolation submitted in history lane. libpgn remains crash/unresolved. No source clearance.
- Wave 3 ARM64 CBVault standard 1M full lexical/legal count parity received; x64 and extreme receipts pending at capture.
- All further implementation remains frozen pending competitive lab completion, independent provenance review and owner approval. No copying or publication.

## Obscure competitor checkpoint
- Initial run 49432428929 (4e35763db13d685e0c99a1c763a8953c82b3205a), six core candidates, four Lichess receipts captured. minipgn full lexical count/fingerprint parity passed: ARM64 25K 470.61 vs pgn-reader 442.33 MB/s, 100K 470.42 vs 437.18; x64 25K 504.11 vs 530.21, 100K 506.48 vs 578.75. No exact event/annotation equivalence or source eligibility established. Candidate remains promising, not universally faster.
- SHAHMAT owning resolved moves passes count screening but slower than visitor profiles; Rookt game counts match, reported half_move_count zero, metadata only. UltraChess build workspace error; repaired upstream example adapter submitted.
- winapi AGPL statistics and pgn-lexer GPL count upstream CLI observations received, first timing only. Repeated explicit count validation and UltraChess retry run 49432730362 (a968d86304d2660f7e6eee8a330d1eceb4388e35). No GPL/AGPL source copied.
- Application lane 49432572213 (e9af6edbc2f07c2e4e169bcd098af5ad82d3c894): Iron, Python binding, RustyChess, Chal. All submitted; no completed measurements at capture. Other discovered applications (RookStudio, PGNIX, compressed extractors, forks) still need adapters or justified disposition. Prioritize equivalent-output measures; no adoption before exact path provenance and owner approval.

## Obscure qualification and matched statistics
- Repaired native run 49432730362 completed 6/6. UltraChess owns tree (37–65 MB/s) and mainline replay (19–29 MB/s) passing counts. minipgn remains competitive on ARM64; winapi five repeated CLI statistics screens pass games, total SANs, outcomes. Raw counters and wall timings preserved. Rookt metadata game-count only, not move equivalence.
- Application lane 49432572213 completed 4/4, binding 1/4-worker owning output passed counts (40–132 MB/s parse-only), input prep separately measured. Chal actually generates synthetic 20K games, not real corpus qualification. Iron native compile error; RustyChess Windows target path repaired in retry 49433686243. No performance rank for failed adapters or synthetic Chal.
- New matched seven-counter matrix 49433660723 (97ca6a4a29f87ee72f457686d76c5da8a691931c) compares minipgn, release/dev pgn-reader resident/file and winapi mmap CLI, independent canonical event counts, common wall time and internal time separately. Any counter mismatch blocks ranking. Three real corpora × two architectures.
- Historical, full variation, parallel/compressed, repaired native and application receipts consolidated. minipgn preliminary source eligibility screen in docs/research/provenance/MINIPGN-PRELIMINARY.md. Independent provenance clearance still required. No implementation/copied source approved.

## Matched statistics decision checkpoint
Run 49433660723 completed 6/6; all 36 configurations and 180 samples match all seven independently computed aggregate counters. Winapi mmap fastest in all six whole-process comparisons, 3.8–55.2% faster than best released/development pgn-reader file/resident profile (rounding); streaming pgn-reader retains ~1.6–2.2 MiB peak RSS, winapi mmap ~76–489 MiB including mapped input pages. Not exact lexical payload or legality equivalence. minipgn remains a candidate for permissive components, not an accepted foundation.
Exact minipgn raw lexical event lane branch research/competitive-lab-event-parity at 69cd3de0c1d44d157a7f3138e06cded936aa2320 submitted. Independent restricted research and permissive provenance review assignments prepared under docs/research/assignments; no independent reviewer or implementer has been launched by this commit. All implementation gates remain open.
