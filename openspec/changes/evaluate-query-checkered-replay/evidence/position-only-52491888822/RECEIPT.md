# Position-only private replay qualification

**Engineering candidate, not a release authorization.** Exact measured commit 83d6a5522949dc9017166fe12e1e3768ecd5901f, baseline published Rust 0.4.0 commit 9e63e018fe5be55bae7132c815b9a9462a278155, [hosted paired run 52491888822](https://github.com/forceply/pgnvault/actions/runs/52491888822). The broader original 29245086f9c6093f07d09a9671d307ebddef2be0 experiment is rejected due measured loss on x64 opening queries; both resident and disk first-mainline-occurrence routines restored verbatim. No private hash-stale state escapes; private QueryBoard only exposes admitted forward play and pinned ReplayState observation, not exact opening probes or public boards.

Four independent jobs, each six interleaved ABBA/BAAB blocks, 96 raw process observations, 672 lane measurements, exact same pinned corpus/locked dependency graph and benchmark harness from normalized build paths. The full returned Debug bytes are compared across all runs by the harness; independent raw audit verifies per-lane digest and length and recalculates SHA256 from the identity bytes. All exact output identities match the baseline and original experiment on the same corpus across both hosts. Paired A/B ratio above 1 is faster; 95% Student t interval on six paired log means. p95 is nearest-rank (max of 12 samples per arm).

| Lane | x64 100k | ARM 100k | x64 1M | ARM 1M |
|---|---:|---:|---:|---:|
| Position count | 1.0213 [1.0037,1.0392] | 1.0756 [1.0220,1.1321] | 1.0714 [1.0619,1.0810] | 1.0616 [1.0210,1.1037] |
| Position page with total | 1.0202 [0.9981,1.0428] | 1.0669 [1.0110,1.1259] | 1.0563 [1.0509,1.0618] | 1.0541 [1.0136,1.0962] |
| Ordinary opening | 1.0227 [0.9820,1.0652] | 1.0170 [0.9910,1.0438] | 1.0011 [0.9925,1.0098] | 1.0067 [0.9983,1.0151] |
| Opening preparation | 1.0087 [0.9479,1.0733] | 1.0498 [1.0071,1.0943] | 0.9986 [0.9702,1.0279] | 1.0184 [1.0037,1.0334] |
| Prepared opening query | 1.0072 [0.9834,1.0315] | 1.0463 [1.0102,1.0837] | 1.0138 [0.9589,1.0717] | 1.0389 [0.9483,1.1382] |
| Metadata guard | 0.9996 [0.9718,1.0282] | 1.0201 [0.9918,1.0492] | 0.9990 [0.9749,1.0238] | 1.0115 [0.9942,1.0290] |
| Admission | 0.9962 [0.9668,1.0265] | 1.0095 [0.9885,1.0310] | 1.0065 [0.9994,1.0137] | 1.0046 [0.9870,1.0225] |
| Whole process wall | 1.0074 | 1.0321 | 1.0230 | 1.0227 |

Position count 1M x64 median 2988.675→2781.674 ms and ARM 2216.836→2124.772 ms; position page 1M x64 2950.115→2794.241 ms, ARM 2203.615→2126.933 ms. All position medians improve. x64 100k page is inconclusive; ARM old-arm duplicate controls are broader than candidate controls due outliers. No universal speed claim. Opening and metadata guard p95 worst increase +2.52%; total-process p95 unchanged or lower; CPU p95 unchanged or lower; RSS worst p95 change below +0.01%. Whole process CPU paired ratios 1.0037/1.0216/1.0079/1.0180.

Raw uncompressed SHA256 (in same host order):
- 671a3710c2d64b0b0339a0a881449e01190e5c3c1528e10f2a302a5844acf6cd
- 1b64d14a2d259a576f9bc45a1192fc66b92a8a2f6a7718c2fc39461e6406cc2e
- 5202d3a98cf27f381a8ddb367102544ec12694499305f5380761fc5c5156e340
- 9bb5e2d957c7c01380339f068b697758b494a2a3415935c26cc81faee0af3ad9

The ZIP checksums independently matched GitHub metadata during read-only cloud download. Raw compressed copies, CPU, Rust version and binary SHA files are preserved here. Exact narrow native CI 52491888679 passed release/full tests and MSRV; all three OS format checks failed due one multiline assertion in cfg(test), subsequently fixed by actual rustfmt and verified with local fmt --check. No production source byte changed after timing. Strict native CI of the follow-up commit is required; no additional broad benchmark is warranted for test-only formatting. OpenSpec strict local validation passed.

This result uses pinned GigaChess 0.6.0 and ChessDB/Exec 0.5.0. **No dependent publication** before actual new GigaChess Rust release and explicit owner approval. Re-audit new GigaChess transition/checker contract and exact dependency graph, requalify actual new published dependency pair against current released baseline before eventual downstream release decision. No version, archive or tag created.
