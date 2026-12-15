# Competitive lab 49432572213

Revision: e9af6edbc2f07c2e4e169bcd098af5ad82d3c894
Run: https://github.com/forceply/pgnvault/actions/runs/49432572213
4/4 completed hosted receipts.

## lab-ubuntu-24.04-arm-cbvault-smoke

| Candidate | Mode | Status | Internal MB/s | Wall MB/s |
|---|---|---|---:|---:|
| rustychess | upstream-check-cli | build-failed | — | — |
| chal | upstream-import-cli | cli-observed | — | — |
| binding | pre-split-owning-1-worker | measured | 50.26 | — |
| binding | pre-split-owning-4-workers | measured | 114.93 | — |
| iron | unchecked-python-visitor | build-failed | — | — |
| pgn-reader | lexical | measured | 372.53 | — |
| pgn-reader | full | measured | 368.06 | — |
| pgn-reader | legal | measured | 131.85 | — |
| pgn-reader-dev | lexical | measured | 374.42 | — |
| pgn-reader-dev | full | measured | 370.42 | — |
| pgn-reader-dev | legal | measured | 144.87 | — |

## lab-ubuntu-24.04-arm-lichess-25k

| Candidate | Mode | Status | Internal MB/s | Wall MB/s |
|---|---|---|---:|---:|
| rustychess | upstream-check-cli | build-failed | — | — |
| chal | upstream-import-cli | cli-observed | — | — |
| binding | pre-split-owning-1-worker | measured | 56.68 | — |
| binding | pre-split-owning-4-workers | measured | 124.80 | — |
| iron | unchecked-python-visitor | build-failed | — | — |
| pgn-reader | lexical | measured | 438.84 | — |
| pgn-reader | full | measured | 438.13 | — |
| pgn-reader | legal | measured | 158.37 | — |
| pgn-reader-dev | lexical | measured | 437.65 | — |
| pgn-reader-dev | full | measured | 437.68 | — |
| pgn-reader-dev | legal | measured | 173.79 | — |

## lab-ubuntu-latest-cbvault-smoke

| Candidate | Mode | Status | Internal MB/s | Wall MB/s |
|---|---|---|---:|---:|
| rustychess | upstream-check-cli | build-failed | — | — |
| chal | upstream-import-cli | cli-observed | — | — |
| binding | pre-split-owning-1-worker | measured | 40.62 | — |
| binding | pre-split-owning-4-workers | measured | 76.51 | — |
| iron | unchecked-python-visitor | build-failed | — | — |
| pgn-reader | lexical | measured | 372.06 | — |
| pgn-reader | full | measured | 368.65 | — |
| pgn-reader | legal | measured | 106.37 | — |
| pgn-reader-dev | lexical | measured | 324.12 | — |
| pgn-reader-dev | full | measured | 317.92 | — |
| pgn-reader-dev | legal | measured | 120.81 | — |

## lab-ubuntu-latest-lichess-25k

| Candidate | Mode | Status | Internal MB/s | Wall MB/s |
|---|---|---|---:|---:|
| rustychess | upstream-check-cli | build-failed | — | — |
| chal | upstream-import-cli | cli-observed | — | — |
| binding | pre-split-owning-1-worker | measured | 65.80 | — |
| binding | pre-split-owning-4-workers | measured | 131.25 | — |
| iron | unchecked-python-visitor | build-failed | — | — |
| pgn-reader | lexical | measured | 716.33 | — |
| pgn-reader | full | measured | 723.43 | — |
| pgn-reader | legal | measured | 191.74 | — |
| pgn-reader-dev | lexical | measured | 710.96 | — |
| pgn-reader-dev | full | measured | 695.31 | — |
| pgn-reader-dev | legal | measured | 226.94 | — |

Chal CLI generates 20,000 synthetic games regardless of provided corpus path; not real-corpus evidence or rankable. Iron failed native wheel compilation. RustyChess upstream Windows target path fails Linux; portable target-dir retry submitted. Python binding pre-split owning output passed count/fingerprint, preparation and enumeration separate; no exact move identity.

No source adoption approval. Exact annotation/event content, edge cases, and full semantic parity remain open.
