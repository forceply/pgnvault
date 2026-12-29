# Released PgnVault npm 0.4.2 — public competitive qualification receipt

Exact research harness revision [18c54c6](https://github.com/forceply/pgnvault/tree/18c54c66cf4bc26a43f8e8bbbf2aa7a9f291a58a/benchmarks/wasm-competitive-042), [hosted run 52573410421](https://github.com/forceply/pgnvault/actions/runs/52573410421) 4/4 success. All 400 independent process observations (100 per config, three complete passes each) verified, SHA256SUMS checked. Output digests exact in all matched lanes and repetitions. Actual registry packages locked by npm integrity; no runtime change.

Warm medians below in ms, paired geometric mean peer/PgnVault (95% interval in aggregate.json), higher means PgnVault faster. All cold import/init, first complete pass and RSS retained separately. Complete workflows only under their declared common projection; no rich-tree speed claim, browser speed claim or universal fastest claim.

## board96-moves2-1000

| Runtime / architecture | PgnVault ms | Peer | Peer ms | PgnVault speedup (95% CI) |
|---|---:|---|---:|---:|
| ubuntu-24.04-arm-node22 | 110.85 | giga | 34.34 | 0.309× [0.302, 0.318] |
| ubuntu-24.04-arm-node22 | 110.85 | pgnparser | 141.46 | 1.282× [1.260, 1.303] |
| ubuntu-24.04-arm-node22 | 110.85 | mliebelt | 226.08 | 2.056× [1.962, 2.153] |
| ubuntu-24.04-arm-node22 | 110.85 | echecs | 178.70 | 1.616× [1.596, 1.637] |
| ubuntu-24.04-arm-node22 | 110.85 | ops | 117.61 | 1.053× [1.028, 1.078] |
| ubuntu-24.04-arm-node24 | 128.15 | giga | 52.88 | 0.413× [0.408, 0.419] |
| ubuntu-24.04-arm-node24 | 128.15 | pgnparser | 223.18 | 1.736× [1.704, 1.768] |
| ubuntu-24.04-arm-node24 | 128.15 | mliebelt | 382.11 | 2.986× [2.960, 3.013] |
| ubuntu-24.04-arm-node24 | 128.15 | echecs | 291.51 | 2.267× [2.257, 2.277] |
| ubuntu-24.04-arm-node24 | 128.15 | ops | 158.52 | 1.232× [1.222, 1.242] |
| ubuntu-latest-node22 | 101.81 | giga | 41.82 | 0.410× [0.404, 0.416] |
| ubuntu-latest-node22 | 101.81 | pgnparser | 142.88 | 1.401× [1.378, 1.425] |
| ubuntu-latest-node22 | 101.81 | mliebelt | 233.67 | 2.295× [2.244, 2.347] |
| ubuntu-latest-node22 | 101.81 | echecs | 199.20 | 1.957× [1.904, 2.010] |
| ubuntu-latest-node22 | 101.81 | ops | 127.79 | 1.249× [1.225, 1.273] |
| ubuntu-latest-node24 | 108.29 | giga | 48.62 | 0.444× [0.438, 0.451] |
| ubuntu-latest-node24 | 108.29 | pgnparser | 185.41 | 1.691× [1.634, 1.750] |
| ubuntu-latest-node24 | 108.29 | mliebelt | 320.36 | 2.951× [2.908, 2.995] |
| ubuntu-latest-node24 | 108.29 | echecs | 244.97 | 2.285× [2.207, 2.366] |
| ubuntu-latest-node24 | 108.29 | ops | 141.10 | 1.301× [1.296, 1.307] |

## checked-roundtrip-193

| Runtime / architecture | PgnVault ms | Peer | Peer ms | PgnVault speedup (95% CI) |
|---|---:|---|---:|---:|
| ubuntu-24.04-arm-node22 | 30.45 | giga | 9.13 | 0.307× [0.274, 0.344] |
| ubuntu-24.04-arm-node22 | 30.45 | chessjs | 925.63 | 30.238× [28.375, 32.223] |
| ubuntu-24.04-arm-node22 | 30.45 | ops | 20.95 | 0.677× [0.620, 0.740] |
| ubuntu-24.04-arm-node22 | 30.45 | echecs | 41.33 | 1.357× [1.288, 1.429] |
| ubuntu-24.04-arm-node22 | 30.45 | cm | 1553.68 | 50.917× [47.579, 54.490] |
| ubuntu-24.04-arm-node24 | 48.45 | giga | 16.32 | 0.331× [0.300, 0.366] |
| ubuntu-24.04-arm-node24 | 48.45 | chessjs | 1296.29 | 26.129× [23.719, 28.783] |
| ubuntu-24.04-arm-node24 | 48.45 | ops | 33.60 | 0.676× [0.613, 0.746] |
| ubuntu-24.04-arm-node24 | 48.45 | echecs | 62.04 | 1.252× [1.120, 1.398] |
| ubuntu-24.04-arm-node24 | 48.45 | cm | 2421.91 | 48.820× [44.239, 53.876] |
| ubuntu-latest-node22 | 32.47 | giga | 10.73 | 0.344× [0.312, 0.380] |
| ubuntu-latest-node22 | 32.47 | chessjs | 975.72 | 30.355× [28.341, 32.511] |
| ubuntu-latest-node22 | 32.47 | ops | 23.31 | 0.728× [0.659, 0.804] |
| ubuntu-latest-node22 | 32.47 | echecs | 58.08 | 1.776× [1.565, 2.016] |
| ubuntu-latest-node22 | 32.47 | cm | 1745.48 | 54.189× [49.727, 59.053] |
| ubuntu-latest-node24 | 38.26 | giga | 16.93 | 0.454× [0.424, 0.486] |
| ubuntu-latest-node24 | 38.26 | chessjs | 1100.76 | 29.524× [28.117, 31.003] |
| ubuntu-latest-node24 | 38.26 | ops | 29.50 | 0.798× [0.765, 0.833] |
| ubuntu-latest-node24 | 38.26 | echecs | 53.35 | 1.414× [1.346, 1.484] |
| ubuntu-latest-node24 | 38.26 | cm | 2029.37 | 54.107× [51.389, 56.970] |

## endpoint-200

| Runtime / architecture | PgnVault ms | Peer | Peer ms | PgnVault speedup (95% CI) |
|---|---:|---|---:|---:|
| ubuntu-24.04-arm-node22 | 27.37 | giga | 10.65 | 0.398× [0.376, 0.421] |
| ubuntu-24.04-arm-node22 | 27.37 | echecs | 47.97 | 1.788× [1.699, 1.881] |
| ubuntu-24.04-arm-node22 | 27.37 | mliebelt | 59.51 | 2.238× [2.119, 2.362] |
| ubuntu-24.04-arm-node22 | 27.37 | pgnparser | 36.06 | 1.354× [1.294, 1.417] |
| ubuntu-24.04-arm-node22 | 27.37 | chessjs | 987.35 | 37.083× [35.176, 39.094] |
| ubuntu-24.04-arm-node22 | 27.37 | cm | 1651.87 | 61.983× [59.026, 65.088] |
| ubuntu-24.04-arm-node22 | 27.37 | ops | 23.09 | 0.887× [0.846, 0.930] |
| ubuntu-24.04-arm-node24 | 35.97 | giga | 16.78 | 0.459× [0.431, 0.489] |
| ubuntu-24.04-arm-node24 | 35.97 | echecs | 66.64 | 1.849× [1.743, 1.962] |
| ubuntu-24.04-arm-node24 | 35.97 | mliebelt | 94.56 | 2.573× [2.441, 2.713] |
| ubuntu-24.04-arm-node24 | 35.97 | pgnparser | 55.81 | 1.548× [1.459, 1.643] |
| ubuntu-24.04-arm-node24 | 35.97 | chessjs | 1382.31 | 37.689× [35.902, 39.566] |
| ubuntu-24.04-arm-node24 | 35.97 | cm | 2562.10 | 69.789× [66.861, 72.845] |
| ubuntu-24.04-arm-node24 | 35.97 | ops | 36.77 | 1.006× [0.956, 1.060] |
| ubuntu-latest-node22 | 29.96 | giga | 13.26 | 0.449× [0.405, 0.498] |
| ubuntu-latest-node22 | 29.96 | echecs | 65.62 | 2.209× [2.073, 2.354] |
| ubuntu-latest-node22 | 29.96 | mliebelt | 68.50 | 2.315× [2.209, 2.427] |
| ubuntu-latest-node22 | 29.96 | pgnparser | 42.22 | 1.424× [1.307, 1.551] |
| ubuntu-latest-node22 | 29.96 | chessjs | 1044.13 | 35.195× [33.377, 37.111] |
| ubuntu-latest-node22 | 29.96 | cm | 1802.24 | 61.175× [58.719, 63.734] |
| ubuntu-latest-node22 | 29.96 | ops | 27.88 | 0.937× [0.874, 1.005] |
| ubuntu-latest-node24 | 33.02 | giga | 18.61 | 0.549× [0.494, 0.611] |
| ubuntu-latest-node24 | 33.02 | echecs | 63.93 | 1.877× [1.677, 2.102] |
| ubuntu-latest-node24 | 33.02 | mliebelt | 80.32 | 2.363× [2.117, 2.637] |
| ubuntu-latest-node24 | 33.02 | pgnparser | 51.46 | 1.475× [1.320, 1.648] |
| ubuntu-latest-node24 | 33.02 | chessjs | 1198.25 | 35.270× [30.112, 41.311] |
| ubuntu-latest-node24 | 33.02 | cm | 2163.28 | 62.780× [54.909, 71.779] |
| ubuntu-latest-node24 | 33.02 | ops | 32.73 | 0.947× [0.865, 1.035] |

## Disposition

- ForcePly Board96 + Move2 import, 1,000 games / 66,020 mainline plies: PgnVault 101.81–128.15ms; 1.053–1.301× vs chessops+GigaChess with all four confidence intervals above 1; 1.282–2.986× vs other syntax-parser + GigaChess stacks. Pure GigaChess single-record path 34.34–52.88ms, PgnVault loses all four (0.309–0.444×).
- Endpoint inspection, 200 games / 13,421 plies: no confirmed PgnVault win against chessops; ARM Node22 loss (0.887×), remaining three inconclusive. PgnVault beats other tested peers, including chess.js and cm-pgn which materialize additional history. Own GigaChess faster (0.398–0.549×).
- Checked read+write 193 plain games: PgnVault loses all four against chessops (0.676–0.798×) and GigaChess (0.307–0.454×), wins vs echecs+Giga and history-materializing chess.js / cm-pgn. All exact selected semantic outputs match, not byte formatting.
- Cold package import/initialization is larger for PgnVault in most comparisons; no warm speedup applied to cold. For native conversion lane, cold PgnVault+GigaChess 25.80–43.97ms vs chessops+GigaChess 17.19–30.15ms. First complete pass is retained in raw.
- Rich authored roundtrip PgnVault 4/4 exact across all four runners. Peers differ in comment whitespace, placement, semicolon handling or variation support; no rich export performance ranking. Separate reproducible GigaChess producer observations linked in parent README.

The local 200-game single-host screen is retained as historical development evidence (old Intel Xeon E5-1620 v2); do not pool with hosted estimates.

Gzip files are lossless compressed raw JSONL; original job SHA256SUMS apply after decompression. This evidence does not release or republish any package.
