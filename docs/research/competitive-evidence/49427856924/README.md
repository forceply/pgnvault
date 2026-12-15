# Competitive lab run 49427856924 — evidence

Run: https://github.com/forceply/pgnvault/actions/runs/49427856924
Exact benchmark revision: 153ae24a10bb1c42b6d63b04309e820e4e7d98b1
4/6 corpus/architecture job receipts captured. All successful measured cases validated against independently generated corpus counts. This is screening evidence, not implementation approval.

| Platform / corpus | Adapter | Profile | Status | MB/s | Median process peak RSS MiB |
|---|---|---|---|---:|---:|
| ubuntu-24.04-arm-cbvault-smoke | cbvault | B0-ranges | measured | 1245.9 | 17.0 |
| ubuntu-24.04-arm-cbvault-smoke | pgn-reader | B0-skip | measured | 2033.3 | 16.5 |
| ubuntu-24.04-arm-cbvault-smoke | pgn-reader | B1-lexical | measured | 442.9 | 16.6 |
| ubuntu-24.04-arm-cbvault-smoke | disservin | B1-lexical | measured | 279.3 | 19.8 |
| ubuntu-24.04-arm-cbvault-smoke | pgn-reader | B2-legal | measured | 138.3 | 17.2 |
| ubuntu-24.04-arm-cbvault-smoke | disservin | B2-legal | measured | 105.9 | 19.8 |
| ubuntu-24.04-arm-cbvault-smoke | freeeve | B2-owning | measured | 60.3 | 74.0 |
| ubuntu-24.04-arm-cbvault-smoke | python-chess | B2-legal | measured | 0.8 | 110.4 |
| ubuntu-24.04-arm-cbvault-smoke | pgn-reader-dev | B0-skip | measured | 2056.8 | 16.5 |
| ubuntu-24.04-arm-cbvault-smoke | pgn-reader-dev | B1-lexical | measured | 441.8 | 16.5 |
| ubuntu-24.04-arm-cbvault-smoke | pgn-reader-dev | B2-legal | measured | 158.8 | 17.2 |
| ubuntu-24.04-arm-cbvault-smoke | openpgn | B1-bounded-lexical | execution-failed | — | — |
| ubuntu-24.04-arm-cbvault-smoke | chessnote | B1-owning-tree | measured | 15.3 | 65.8 |
| ubuntu-24.04-arm-cbvault-smoke | js | B1-owning-echecs | execution-failed | — | — |
| ubuntu-24.04-arm-cbvault-smoke | js | B1-owning-mliebelt | measured | 3.8 | 594.7 |
| ubuntu-24.04-arm-cbvault-smoke | js | B1-owning-chessops | execution-failed | — | — |
| ubuntu-24.04-arm-cbvault-smoke | pgn-extract | CLI-check | build-failed | — | — |
| ubuntu-24.04-arm-lichess-25k | cbvault | B0-ranges | measured | 1213.3 | 20.3 |
| ubuntu-24.04-arm-lichess-25k | pgn-reader | B0-skip | measured | 1881.0 | 19.8 |
| ubuntu-24.04-arm-lichess-25k | pgn-reader | B1-lexical | measured | 515.8 | 20.0 |
| ubuntu-24.04-arm-lichess-25k | disservin | B1-lexical | measured | 313.8 | 34.0 |
| ubuntu-24.04-arm-lichess-25k | pgn-reader | B2-legal | measured | 166.0 | 20.6 |
| ubuntu-24.04-arm-lichess-25k | disservin | B2-legal | measured | 124.1 | 34.0 |
| ubuntu-24.04-arm-lichess-25k | freeeve | B2-owning | measured | 66.0 | 99.4 |
| ubuntu-24.04-arm-lichess-25k | python-chess | B2-legal | measured | 1.0 | 112.5 |
| ubuntu-24.04-arm-lichess-25k | pgn-reader-dev | B0-skip | measured | 1848.4 | 19.8 |
| ubuntu-24.04-arm-lichess-25k | pgn-reader-dev | B1-lexical | measured | 511.0 | 19.8 |
| ubuntu-24.04-arm-lichess-25k | pgn-reader-dev | B2-legal | measured | 187.4 | 20.6 |
| ubuntu-24.04-arm-lichess-25k | openpgn | B1-bounded-lexical | execution-failed | — | — |
| ubuntu-24.04-arm-lichess-25k | chessnote | B1-owning-tree | execution-failed | — | — |
| ubuntu-24.04-arm-lichess-25k | js | B1-owning-echecs | execution-failed | — | — |
| ubuntu-24.04-arm-lichess-25k | js | B1-owning-mliebelt | measured | 4.2 | 579.8 |
| ubuntu-24.04-arm-lichess-25k | js | B1-owning-chessops | execution-failed | — | — |
| ubuntu-24.04-arm-lichess-25k | pgn-extract | CLI-check | build-failed | — | — |
| ubuntu-latest-cbvault-smoke | cbvault | B0-ranges | measured | 1037.5 | 17.4 |
| ubuntu-latest-cbvault-smoke | pgn-reader | B0-skip | measured | 2825.4 | 17.0 |
| ubuntu-latest-cbvault-smoke | pgn-reader | B1-lexical | measured | 494.6 | 17.0 |
| ubuntu-latest-cbvault-smoke | disservin | B1-lexical | measured | 222.9 | 20.3 |
| ubuntu-latest-cbvault-smoke | pgn-reader | B2-legal | measured | 136.1 | 17.7 |
| ubuntu-latest-cbvault-smoke | disservin | B2-legal | measured | 102.6 | 20.3 |
| ubuntu-latest-cbvault-smoke | freeeve | B2-owning | measured | 59.3 | 73.1 |
| ubuntu-latest-cbvault-smoke | python-chess | B2-legal | measured | 0.9 | 112.6 |
| ubuntu-latest-cbvault-smoke | pgn-reader-dev | B0-skip | measured | 2893.4 | 17.0 |
| ubuntu-latest-cbvault-smoke | pgn-reader-dev | B1-lexical | measured | 498.7 | 17.0 |
| ubuntu-latest-cbvault-smoke | pgn-reader-dev | B2-legal | measured | 157.6 | 17.7 |
| ubuntu-latest-cbvault-smoke | openpgn | B1-bounded-lexical | execution-failed | — | — |
| ubuntu-latest-cbvault-smoke | chessnote | B1-owning-tree | measured | 20.0 | 66.9 |
| ubuntu-latest-cbvault-smoke | js | B1-owning-echecs | execution-failed | — | — |
| ubuntu-latest-cbvault-smoke | js | B1-owning-mliebelt | measured | 4.7 | 695.3 |
| ubuntu-latest-cbvault-smoke | js | B1-owning-chessops | execution-failed | — | — |
| ubuntu-latest-cbvault-smoke | pgn-extract | CLI-check | build-failed | — | — |
| ubuntu-latest-lichess-25k | cbvault | B0-ranges | measured | 1451.6 | 20.8 |
| ubuntu-latest-lichess-25k | pgn-reader | B0-skip | measured | 2880.9 | 20.4 |
| ubuntu-latest-lichess-25k | pgn-reader | B1-lexical | measured | 771.4 | 20.5 |
| ubuntu-latest-lichess-25k | disservin | B1-lexical | measured | 271.5 | 35.3 |
| ubuntu-latest-lichess-25k | pgn-reader | B2-legal | measured | 193.2 | 21.1 |
| ubuntu-latest-lichess-25k | disservin | B2-legal | measured | 138.8 | 35.3 |
| ubuntu-latest-lichess-25k | freeeve | B2-owning | measured | 82.6 | 112.4 |
| ubuntu-latest-lichess-25k | python-chess | B2-legal | measured | 1.0 | 115.1 |
| ubuntu-latest-lichess-25k | pgn-reader-dev | B0-skip | measured | 2882.2 | 20.4 |
| ubuntu-latest-lichess-25k | pgn-reader-dev | B1-lexical | measured | 774.3 | 20.4 |
| ubuntu-latest-lichess-25k | pgn-reader-dev | B2-legal | measured | 236.6 | 21.0 |
| ubuntu-latest-lichess-25k | openpgn | B1-bounded-lexical | execution-failed | — | — |
| ubuntu-latest-lichess-25k | chessnote | B1-owning-tree | execution-failed | — | — |
| ubuntu-latest-lichess-25k | js | B1-owning-echecs | execution-failed | — | — |
| ubuntu-latest-lichess-25k | js | B1-owning-mliebelt | measured | 6.3 | 674.7 |
| ubuntu-latest-lichess-25k | js | B1-owning-chessops | execution-failed | — | — |
| ubuntu-latest-lichess-25k | pgn-extract | CLI-check | build-failed | — | — |

Measured count/fingerprint profiles: 50. Failed adapter/profile observations: 18.
B0 CBVault materializes ranges while pgn-reader counts only; B1 raw SAN strings and parsed SAN are not identical outputs. B2 visitors and owning decoded arrays have different costs. Rich corpora mainline measurements skip variation work. Whole-process RSS includes resident input and copies. No exact move-identity, lossless annotation or independent provenance clearance yet.

Development pgn-reader/Shakmaty improves the measured legal replay profile. OpenPGN exits 2 on all four captured corpora, not a valid speed result. ChessNote succeeds on CBVault smoke but fails on Lichess. mliebelt owning-tree mainline count passes; echecs and chessops fail adapter execution, chessops API argument mismatch repaired in wave 3. pgn-extract failed because the explicit Makefile target did not exist; official release uses all and build/bin/pgn-extract, pinned archive and repair submitted in wave 3. Extreme jobs pending at capture.
