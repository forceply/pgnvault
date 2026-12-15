# Competitive lab 49432428929

Revision: 4e35763db13d685e0c99a1c763a8953c82b3205a
Run: https://github.com/forceply/pgnvault/actions/runs/49432428929
6 receipts captured. Initial screening only.

## lab-ubuntu-24.04-arm-lichess-100k

| Candidate | Mode | Status | MB/s (adapter) |
|---|---|---|---:|
| ultrachess | owning-full-tree | build-failed | — |
| ultrachess | owning-tree-plus-mainline-replay | build-failed | — |
| shahmat | owning-legal | measured | 33.53 |
| rookt | metadata-stream-file | parity-failed | — |
| minipgn | full-lexical | measured | 470.42 |
| winapi | upstream-statistics-cli | cli-observed | — |
| pgn-lexer | upstream-count-cli | cli-observed | — |
| pgn-reader | lexical | measured | 436.32 |
| pgn-reader | full | measured | 437.18 |
| pgn-reader | legal | measured | 157.41 |
| pgn-reader-dev | lexical | measured | 436.36 |
| pgn-reader-dev | full | measured | 436.04 |
| pgn-reader-dev | legal | measured | 173.52 |

CLI observations: upstream output recorded, first attempt only; no final ranking. UltraChess workspace build failed; retry submitted. Rookt returns metadata counts, not verified ply counts. SHAHMAT owns resolved move output, different from visitor-only replay. Full lexical checks count plies, not exact parsed events.

## lab-ubuntu-24.04-arm-lichess-25k

| Candidate | Mode | Status | MB/s (adapter) |
|---|---|---|---:|
| ultrachess | owning-full-tree | build-failed | — |
| ultrachess | owning-tree-plus-mainline-replay | build-failed | — |
| shahmat | owning-legal | measured | 33.80 |
| rookt | metadata-stream-file | parity-failed | — |
| minipgn | full-lexical | measured | 470.61 |
| winapi | upstream-statistics-cli | cli-observed | — |
| pgn-lexer | upstream-count-cli | cli-observed | — |
| pgn-reader | lexical | measured | 442.12 |
| pgn-reader | full | measured | 442.33 |
| pgn-reader | legal | measured | 158.41 |
| pgn-reader-dev | lexical | measured | 441.75 |
| pgn-reader-dev | full | measured | 441.17 |
| pgn-reader-dev | legal | measured | 174.71 |

CLI observations: upstream output recorded, first attempt only; no final ranking. UltraChess workspace build failed; retry submitted. Rookt returns metadata counts, not verified ply counts. SHAHMAT owns resolved move output, different from visitor-only replay. Full lexical checks count plies, not exact parsed events.

## lab-ubuntu-latest-lichess-100k

| Candidate | Mode | Status | MB/s (adapter) |
|---|---|---|---:|
| ultrachess | owning-full-tree | build-failed | — |
| ultrachess | owning-tree-plus-mainline-replay | build-failed | — |
| shahmat | owning-legal | measured | 28.55 |
| rookt | metadata-stream-file | parity-failed | — |
| minipgn | full-lexical | measured | 506.48 |
| winapi | upstream-statistics-cli | cli-observed | — |
| pgn-lexer | upstream-count-cli | cli-observed | — |
| pgn-reader | lexical | measured | 581.02 |
| pgn-reader | full | measured | 578.75 |
| pgn-reader | legal | measured | 166.76 |
| pgn-reader-dev | lexical | measured | 572.64 |
| pgn-reader-dev | full | measured | 570.42 |
| pgn-reader-dev | legal | measured | 202.19 |

CLI observations: upstream output recorded, first attempt only; no final ranking. UltraChess workspace build failed; retry submitted. Rookt returns metadata counts, not verified ply counts. SHAHMAT owns resolved move output, different from visitor-only replay. Full lexical checks count plies, not exact parsed events.

## lab-ubuntu-latest-lichess-25k

| Candidate | Mode | Status | MB/s (adapter) |
|---|---|---|---:|
| ultrachess | owning-full-tree | build-failed | — |
| ultrachess | owning-tree-plus-mainline-replay | build-failed | — |
| shahmat | owning-legal | measured | 22.97 |
| rookt | metadata-stream-file | parity-failed | — |
| minipgn | full-lexical | measured | 504.11 |
| winapi | upstream-statistics-cli | cli-observed | — |
| pgn-lexer | upstream-count-cli | cli-observed | — |
| pgn-reader | lexical | measured | 529.58 |
| pgn-reader | full | measured | 530.21 |
| pgn-reader | legal | measured | 157.45 |
| pgn-reader-dev | lexical | measured | 492.30 |
| pgn-reader-dev | full | measured | 495.33 |
| pgn-reader-dev | legal | measured | 177.37 |

CLI observations: upstream output recorded, first attempt only; no final ranking. UltraChess workspace build failed; retry submitted. Rookt returns metadata counts, not verified ply counts. SHAHMAT owns resolved move output, different from visitor-only replay. Full lexical checks count plies, not exact parsed events.

## Completed rich-corpus receipts

### lab-ubuntu-24.04-arm-cbvault-rich

| Candidate | Mode | Status | MB/s |
|---|---|---|---:|
| ultrachess | owning-full-tree | build-failed | — |
| ultrachess | owning-tree-plus-mainline-replay | build-failed | — |
| shahmat | owning-legal | execution-failed | — |
| rookt | metadata-stream-file | parity-failed | — |
| minipgn | full-lexical | measured | 367.25 |
| winapi | upstream-statistics-cli | cli-observed | — |
| pgn-lexer | upstream-count-cli | cli-observed | — |
| pgn-reader | lexical | measured | 424.54 |
| pgn-reader | full | measured | 348.13 |
| pgn-reader | legal | measured | 232.74 |
| pgn-reader-dev | lexical | measured | 403.21 |
| pgn-reader-dev | full | measured | 343.30 |
| pgn-reader-dev | legal | measured | 239.18 |

### lab-ubuntu-latest-cbvault-rich

| Candidate | Mode | Status | MB/s |
|---|---|---|---:|
| ultrachess | owning-full-tree | build-failed | — |
| ultrachess | owning-tree-plus-mainline-replay | build-failed | — |
| shahmat | owning-legal | execution-failed | — |
| rookt | metadata-stream-file | parity-failed | — |
| minipgn | full-lexical | measured | 360.92 |
| winapi | upstream-statistics-cli | cli-observed | — |
| pgn-lexer | upstream-count-cli | cli-observed | — |
| pgn-reader | lexical | measured | 440.12 |
| pgn-reader | full | measured | 375.04 |
| pgn-reader | legal | measured | 224.06 |
| pgn-reader-dev | lexical | measured | 461.71 |
| pgn-reader-dev | full | measured | 350.29 |
| pgn-reader-dev | legal | measured | 258.05 |
