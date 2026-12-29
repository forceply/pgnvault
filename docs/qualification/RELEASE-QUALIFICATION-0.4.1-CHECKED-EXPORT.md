# Shared checked PGN export: paired qualification receipt (Rust 0.4.1 candidate)

**Scope:** only the successful checked transition in PgnVault-driver `interchange::emit_line` (complete logical document and movetext). Baseline main `edce31c7878017239302be41d02a2b9857d62b5e` matches the published 0.4.0 driver's interchange.rs byte-for-byte. Qualified candidate `fbe7a60eadae2c4aac023976018e687332bbf3cb`; GigaChess =0.6.0 unchanged. [Raw hosted run](https://github.com/forceply/pgnvault/actions/runs/52469549157) both Linux x64 AMD EPYC 9V74 and ARM64 Neoverse-N2, Rust 1.97.1. Six ABBA/BAAB blocks, 24 process samples per cell, 480 total observations, and 24 separately instrumented allocation observations. Geometric mean of paired per-block medians, two-sided log-ratio t interval (95%, df=5). Timing excludes fixture load, file output and SHA; actual process CPU/RSS includes these. No benchmark-only source shortcuts.

## Real 25k games (1,658,987 plies), absolute median ms and paired speedup (old/new)

| Operation | Linux x64 old → new ms | x64 × [95% CI] | Linux ARM64 old → new ms | ARM64 × [95% CI] |
|---|---:|---:|---:|---:|
| Shared document writer | 199.68 → 180.44 | 1.1089 [1.1037,1.1142] | 194.86 → 170.01 | 1.1474 [1.1413,1.1535] |
| Shared movetext writer | 152.22 → 134.21 | 1.1273 [1.1074,1.1475] | 158.29 → 134.08 | 1.1807 [1.1788,1.1826] |
| Actual PlyByte logical exporter | 201.71 → 180.52 | 1.1175 [1.1120,1.1230] | 200.26 → 175.64 | 1.1414 [1.1387,1.1441] |
| Actual PlyByte read+export | 413.69 → 393.78 | 1.0507 [1.0475,1.0538] | 428.18 → 402.91 | 1.0628 [1.0608,1.0647] |
| Parser guard | 308.57 → 309.15 | 0.9978 [0.9926,1.0031] | 272.93 → 273.89 | 0.9971 [0.9883,1.0061] |

PlyByte was exact public `c1e48a94d69cf13ce845af015b51bbe142011088` (0.3.0), using its public native `plybyte_core::pgn::{read_pgn,write_pgn}` code. Its released dependency is 0.3.2; both comparison arms were repinned identically to baseline/candidate PgnVault 0.4.0 path sources. Comparison lock SHA-256 `64673cdffa5c0e1270abb8b2f96055c9cddac145accb7a990db735f8d111309a`; only pgnvault-core/driver 0.3.2→0.4.0 and their dependency edges differ from original lock, one GigaChess identity; no downstream production repin. Complete output SHA-256 both architectures and all arms `11e7a7ddd5a53bef4fd65128bff2c0b68a30d5f699070dd795cd6774b8d41271` (19,038,498 bytes); movetext SHA `169742bf0cc4fb6340df8c9af58462ef61bd4da47ee135b6a7ff67327b28dd38` (10,280,794 bytes, explicit harness separators only).

## Generated rich 6k games (25,000 total plies incl variations)

| Operation | x64 × [95% CI] | ARM64 × [95% CI] |
|---|---:|---:|
| Shared document | 1.1342 [1.1181,1.1505] | 1.0932 [1.0735,1.1134] |
| Shared movetext | 1.1991 [1.1126,1.2924] | 1.1208 [1.0844,1.1583] |
| Actual PlyByte logical exporter | 1.1286 [1.1050,1.1527] | 1.0923 [1.0791,1.1057] |
| Actual PlyByte read+export | 1.0301 [1.0225,1.0378] | 1.0326 [1.0203,1.0451] |
| Parser guard | 0.9872 [0.9746,0.9999] | 1.0086 [0.9737,1.0448] |

Rich fixture includes before/after comments, nested variations, extended NAG, null, standard and Chess960 castling, en passant and promotion. SHA-256 document `2be8cece9bea871ef45094de8e2b7a87758eb738d2b31dbd39848cb244bd31e0` (698,000 bytes), movetext `dac3d2c94dd16812430d8bfcacb24c8d4406a4558b1815efaddaf8066092bc50` (238,000 bytes). x64 rich parser guard nominal ~1.3% loss, upper CI 0.9999, same-binary ranges overlap (A/A .998–1.029, B/B .983–1.010), absolute median 21.68→21.76 ms. Parsing source unchanged; not a material regression or claim of universal speedup. Some very short rich trials have broad null controls, so use the real 25k results as the headline.

## Allocations and resource scope

Allocation requests (including reallocations) and cumulative requested bytes identical for both arms, both architectures: real document 827,377 / 145,347,579 B; real movetext 173,198 / 67,678,263 B; parse 905,646 / 488,011,757 B; rich document 54,014 / 11,904,343 B; rich movetext 22,013 / 1,384,235 B; parse 75,013 / 33,316,912 B. No allocation throughput gain claimed. Allocation instrumentation in separate executable; downstream process memory/CPU recorded, not instrumented allocation count. Real document process peak RSS ~299.5–299.8 MiB (loaded owned games); actual combined streaming downstream ~41.5–41.9 MiB both arms. No material RSS change. Scope does not imply 1M writer speed, pure parser gains, passthrough or native CBVault/SCID binary exporter performance.

## Correctness and release boundaries

- All 720,896 Move2 words (65,536 × 11 exact normal/check/special/960 positions) interrogated through both pinned GigaChess legality APIs, with rollback/caches unchanged on refusal. Both shared writer APIs verify invalid nested variation, null rejected policy/illegal null in check, malformed tree and cancellation without writing partial bytes. Successful output hashes agree in every timed and allocation run.
- [Exact native CI](https://github.com/forceply/pgnvault/actions/runs/52469549060) 5/5 passed on Linux, Windows, macOS, MSRV1.88/1.89 and release tests/bench compilation. [Browser WASM](https://github.com/forceply/pgnvault/actions/runs/52469526509) 1/1 nonpublishing success on preceding identical runtime and test source. Native version-stamped release package qualification remains separate.
- Uncompressed paired JSON SHA-256 ARM `a9dc097ae1ba40eed732813f2ef16267685ea196ea75c6184aa53df1ad151230`, x64 `bf69dcd2f48974832a4f843bdb99eda8ac8c953ce0f1272d2412e17bb906110f`. [Archived raw observations](checked-export-0.4.1/).
- This report supports qualified native writer optimization, not automatic publication; npm 0.4.1 contains native 0.4.0 and remains unchanged. No source code from external competitors or private corpus used.
