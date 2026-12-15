# Competitive lab run 49427481764 — evidence

Run: https://github.com/forceply/pgnvault/actions/runs/49427481764
Exact benchmark revision: a4c05337db6b4ce7f7ec291aa2ddec08aae451a0
10/10 corpus/architecture job receipts captured. All successful measured cases validated against independently generated corpus counts. This is screening evidence, not implementation approval.

| Platform / corpus | Adapter | Profile | Status | MB/s | Median process peak RSS MiB |
|---|---|---|---|---:|---:|
| arm-100k | cbvault | B0-ranges | measured | 1205.4 | 76.2 |
| arm-100k | pgn-reader | B0-skip | measured | 1815.7 | 74.6 |
| arm-100k | pgn-reader | B1-lexical | measured | 487.4 | 74.7 |
| arm-100k | disservin | B1-lexical | measured | 316.0 | 124.0 |
| arm-100k | pgn-reader | B2-legal | measured | 161.2 | 75.3 |
| arm-100k | disservin | B2-legal | measured | 124.5 | 124.0 |
| arm-100k | freeeve | B2-owning | measured | 68.9 | 239.3 |
| arm-100k | python-chess | B2-legal | deferred-slow-scale | — | — |
| arm-100k | pgn-extract | CLI-check | build-failed | — | — |
| ubuntu-24.04-arm-cbvault-rich | cbvault | B0-ranges | measured | 1431.7 | 162.8 |
| ubuntu-24.04-arm-cbvault-rich | pgn-reader | B0-skip | measured | 4027.2 | 161.2 |
| ubuntu-24.04-arm-cbvault-rich | pgn-reader | B1-lexical | measured | 498.0 | 161.2 |
| ubuntu-24.04-arm-cbvault-rich | disservin | B1-lexical | measured | 228.5 | 244.0 |
| ubuntu-24.04-arm-cbvault-rich | pgn-reader | B2-legal | measured | 249.3 | 162.0 |
| ubuntu-24.04-arm-cbvault-rich | disservin | B2-legal | measured | 151.1 | 244.0 |
| ubuntu-24.04-arm-cbvault-rich | freeeve | B2-owning | measured | 146.2 | 402.6 |
| ubuntu-24.04-arm-cbvault-rich | python-chess | B2-legal | deferred-slow-scale | — | — |
| ubuntu-24.04-arm-cbvault-rich | pgn-extract | CLI-check | build-failed | — | — |
| ubuntu-24.04-arm-cbvault-smoke | cbvault | B0-ranges | measured | 1236.2 | 17.0 |
| ubuntu-24.04-arm-cbvault-smoke | pgn-reader | B0-skip | measured | 2080.3 | 16.5 |
| ubuntu-24.04-arm-cbvault-smoke | pgn-reader | B1-lexical | measured | 423.3 | 16.5 |
| ubuntu-24.04-arm-cbvault-smoke | disservin | B1-lexical | measured | 278.8 | 19.8 |
| ubuntu-24.04-arm-cbvault-smoke | pgn-reader | B2-legal | measured | 136.9 | 17.2 |
| ubuntu-24.04-arm-cbvault-smoke | disservin | B2-legal | measured | 105.4 | 19.8 |
| ubuntu-24.04-arm-cbvault-smoke | freeeve | B2-owning | measured | 60.4 | 73.9 |
| ubuntu-24.04-arm-cbvault-smoke | python-chess | B2-legal | measured | 0.8 | 110.4 |
| ubuntu-24.04-arm-cbvault-smoke | pgn-extract | CLI-check | build-failed | — | — |
| ubuntu-24.04-arm-lichess-1m | cbvault | B0-ranges | measured | 1260.9 | 905.6 |
| ubuntu-24.04-arm-lichess-1m | pgn-reader | B0-skip | measured | 2150.3 | 890.2 |
| ubuntu-24.04-arm-lichess-1m | pgn-reader | B1-lexical | measured | 547.2 | 890.3 |
| ubuntu-24.04-arm-lichess-1m | disservin | B1-lexical | measured | 340.7 | 964.0 |
| ubuntu-24.04-arm-lichess-1m | pgn-reader | B2-legal | measured | 191.2 | 891.0 |
| ubuntu-24.04-arm-lichess-1m | disservin | B2-legal | measured | 143.9 | 964.0 |
| ubuntu-24.04-arm-lichess-1m | freeeve | B2-owning | measured | 88.0 | 1888.0 |
| ubuntu-24.04-arm-lichess-1m | python-chess | B2-legal | deferred-slow-scale | — | — |
| ubuntu-24.04-arm-lichess-1m | pgn-extract | CLI-check | build-failed | — | — |
| ubuntu-24.04-arm-lichess-25k | cbvault | B0-ranges | measured | 1462.0 | 20.3 |
| ubuntu-24.04-arm-lichess-25k | pgn-reader | B0-skip | measured | 1849.6 | 19.9 |
| ubuntu-24.04-arm-lichess-25k | pgn-reader | B1-lexical | measured | 529.8 | 19.9 |
| ubuntu-24.04-arm-lichess-25k | disservin | B1-lexical | measured | 338.7 | 34.0 |
| ubuntu-24.04-arm-lichess-25k | pgn-reader | B2-legal | measured | 199.1 | 20.6 |
| ubuntu-24.04-arm-lichess-25k | disservin | B2-legal | measured | 163.7 | 34.0 |
| ubuntu-24.04-arm-lichess-25k | freeeve | B2-owning | measured | 86.4 | 114.1 |
| ubuntu-24.04-arm-lichess-25k | python-chess | B2-legal | measured | 1.4 | 112.5 |
| ubuntu-24.04-arm-lichess-25k | pgn-extract | CLI-check | build-failed | — | — |
| ubuntu-latest-cbvault-rich | cbvault | B0-ranges | measured | 1161.8 | 163.3 |
| ubuntu-latest-cbvault-rich | pgn-reader | B0-skip | measured | 5115.3 | 161.8 |
| ubuntu-latest-cbvault-rich | pgn-reader | B1-lexical | measured | 506.0 | 161.8 |
| ubuntu-latest-cbvault-rich | disservin | B1-lexical | measured | 260.5 | 245.3 |
| ubuntu-latest-cbvault-rich | pgn-reader | B2-legal | measured | 245.5 | 162.5 |
| ubuntu-latest-cbvault-rich | disservin | B2-legal | measured | 166.6 | 245.3 |
| ubuntu-latest-cbvault-rich | freeeve | B2-owning | measured | 137.9 | 392.2 |
| ubuntu-latest-cbvault-rich | python-chess | B2-legal | deferred-slow-scale | — | — |
| ubuntu-latest-cbvault-rich | pgn-extract | CLI-check | build-failed | — | — |
| ubuntu-latest-cbvault-smoke | cbvault | B0-ranges | measured | 1083.2 | 17.4 |
| ubuntu-latest-cbvault-smoke | pgn-reader | B0-skip | measured | 2578.9 | 17.0 |
| ubuntu-latest-cbvault-smoke | pgn-reader | B1-lexical | measured | 480.5 | 17.1 |
| ubuntu-latest-cbvault-smoke | disservin | B1-lexical | measured | 222.6 | 20.4 |
| ubuntu-latest-cbvault-smoke | pgn-reader | B2-legal | measured | 131.2 | 17.7 |
| ubuntu-latest-cbvault-smoke | disservin | B2-legal | measured | 95.5 | 20.4 |
| ubuntu-latest-cbvault-smoke | freeeve | B2-owning | measured | 54.3 | 76.8 |
| ubuntu-latest-cbvault-smoke | python-chess | B2-legal | measured | 0.9 | 112.7 |
| ubuntu-latest-cbvault-smoke | pgn-extract | CLI-check | build-failed | — | — |
| ubuntu-latest-lichess-1m | cbvault | B0-ranges | measured | 1044.6 | 906.2 |
| ubuntu-latest-lichess-1m | pgn-reader | B0-skip | measured | 2645.9 | 890.9 |
| ubuntu-latest-lichess-1m | pgn-reader | B1-lexical | measured | 627.5 | 891.0 |
| ubuntu-latest-lichess-1m | disservin | B1-lexical | measured | 251.6 | 965.3 |
| ubuntu-latest-lichess-1m | pgn-reader | B2-legal | measured | 182.9 | 891.5 |
| ubuntu-latest-lichess-1m | disservin | B2-legal | measured | 129.8 | 965.3 |
| ubuntu-latest-lichess-1m | freeeve | B2-owning | measured | 83.0 | 1897.2 |
| ubuntu-latest-lichess-1m | python-chess | B2-legal | deferred-slow-scale | — | — |
| ubuntu-latest-lichess-1m | pgn-extract | CLI-check | build-failed | — | — |
| ubuntu-latest-lichess-25k | cbvault | B0-ranges | measured | 906.3 | 20.8 |
| ubuntu-latest-lichess-25k | pgn-reader | B0-skip | measured | 2010.2 | 20.4 |
| ubuntu-latest-lichess-25k | pgn-reader | B1-lexical | measured | 479.4 | 20.5 |
| ubuntu-latest-lichess-25k | disservin | B1-lexical | measured | 198.7 | 35.3 |
| ubuntu-latest-lichess-25k | pgn-reader | B2-legal | measured | 135.5 | 21.1 |
| ubuntu-latest-lichess-25k | disservin | B2-legal | measured | 98.4 | 35.3 |
| ubuntu-latest-lichess-25k | freeeve | B2-owning | measured | 51.8 | 118.2 |
| ubuntu-latest-lichess-25k | python-chess | B2-legal | measured | 0.9 | 114.7 |
| ubuntu-latest-lichess-25k | pgn-extract | CLI-check | build-failed | — | — |
| x64-100k | cbvault | B0-ranges | measured | 851.7 | 76.6 |
| x64-100k | pgn-reader | B0-skip | measured | 2051.7 | 75.1 |
| x64-100k | pgn-reader | B1-lexical | measured | 487.8 | 75.2 |
| x64-100k | disservin | B1-lexical | measured | 201.2 | 125.3 |
| x64-100k | pgn-reader | B2-legal | measured | 127.5 | 75.8 |
| x64-100k | disservin | B2-legal | measured | 92.9 | 125.3 |
| x64-100k | freeeve | B2-owning | measured | 58.2 | 228.2 |
| x64-100k | python-chess | B2-legal | deferred-slow-scale | — | — |
| x64-100k | pgn-extract | CLI-check | build-failed | — | — |

Measured count/fingerprint profiles: 74. Failed adapter/profile observations: 10.
B0 CBVault materializes ranges while pgn-reader counts only; B1 raw SAN strings and parsed SAN are not identical outputs. B2 visitors and owning decoded arrays have different costs. Rich corpora mainline measurements skip variation work. Whole-process RSS includes resident input and copies. No exact move-identity, lossless annotation or independent provenance clearance yet.
