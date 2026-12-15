# Competitive lab 49431007153

Revision: b4b02bf1cb1e6e6f1f42d6d279b581285a3f7114
Run: https://github.com/forceply/pgnvault/actions/runs/49431007153
4 receipts captured. Partial screening only.

## lab-ubuntu-24.04-arm-cbvault-rich

| Candidate | Mode | Workers | Status | Wall MB/s |
|---|---|---:|---|---:|
| pgn-reader | lexical | 1 | measured | 388.89 |
| pgn-reader | lexical | 4 | measured | 1507.88 |
| pgn-reader-dev | lexical | 1 | measured | 396.31 |
| pgn-reader-dev | lexical | 4 | measured | 1397.24 |
| disservin | lexical | 1 | measured | 158.76 |
| disservin | lexical | 4 | measured | 621.52 |
| pgn-reader | legal | 1 | measured | 247.24 |
| pgn-reader | legal | 4 | measured | 964.23 |
| pgn-reader-dev | legal | 1 | measured | 266.81 |
| pgn-reader-dev | legal | 4 | measured | 1027.02 |
| disservin | legal | 1 | measured | 128.06 |
| disservin | legal | 4 | measured | 498.35 |
| freeeve | legal | 1 | measured | 155.06 |
| freeeve | legal | 4 | measured | 581.23 |
| pgn-reader | full | 1 | measured | 330.81 |
| pgn-reader | full | 4 | measured | 1251.20 |
| pgn-reader-dev | full | 1 | measured | 331.20 |
| pgn-reader-dev | full | 4 | measured | 1256.89 |

| Candidate | Mode | Input | Status | Wall MB/s |
|---|---|---|---|---:|
| pgn-reader | lexical | file | measured | 429.30 |
| pgn-reader | lexical | zstd-pipe | measured | 400.32 |
| pgn-reader | full | file | measured | 349.54 |
| pgn-reader | full | zstd-pipe | measured | 333.85 |
| pgn-reader | legal | file | measured | 266.25 |
| pgn-reader | legal | zstd-pipe | measured | 254.47 |
| pgn-reader-dev | lexical | file | measured | 426.48 |
| pgn-reader-dev | lexical | zstd-pipe | measured | 398.37 |
| pgn-reader-dev | full | file | measured | 348.33 |
| pgn-reader-dev | full | zstd-pipe | measured | 329.76 |
| pgn-reader-dev | legal | file | measured | 257.48 |
| pgn-reader-dev | legal | zstd-pipe | measured | 270.54 |

External process partitioning, not native parallel API; shard preparation excluded.

## lab-ubuntu-24.04-arm-lichess-100k

| Candidate | Mode | Workers | Status | Wall MB/s |
|---|---|---:|---|---:|
| pgn-reader | lexical | 1 | measured | 368.37 |
| pgn-reader | lexical | 4 | measured | 1366.36 |
| pgn-reader-dev | lexical | 1 | measured | 369.71 |
| pgn-reader-dev | lexical | 4 | measured | 1314.75 |
| disservin | lexical | 1 | measured | 151.02 |
| disservin | lexical | 4 | measured | 582.58 |
| pgn-reader | legal | 1 | measured | 144.18 |
| pgn-reader | legal | 4 | measured | 546.54 |
| pgn-reader-dev | legal | 1 | measured | 160.23 |
| pgn-reader-dev | legal | 4 | measured | 607.95 |
| disservin | legal | 1 | measured | 86.46 |
| disservin | legal | 4 | measured | 337.35 |
| freeeve | legal | 1 | measured | 61.05 |
| freeeve | legal | 4 | measured | 228.75 |
| pgn-reader | full | 1 | measured | 368.47 |
| pgn-reader | full | 4 | measured | 1347.35 |
| pgn-reader-dev | full | 1 | measured | 371.04 |
| pgn-reader-dev | full | 4 | measured | 1337.33 |

| Candidate | Mode | Input | Status | Wall MB/s |
|---|---|---|---|---:|
| pgn-reader | lexical | file | measured | 400.18 |
| pgn-reader | lexical | zstd-pipe | measured | 390.55 |
| pgn-reader | full | file | measured | 400.45 |
| pgn-reader | full | zstd-pipe | measured | 391.18 |
| pgn-reader | legal | file | measured | 150.53 |
| pgn-reader | legal | zstd-pipe | measured | 148.42 |
| pgn-reader-dev | lexical | file | measured | 401.91 |
| pgn-reader-dev | lexical | zstd-pipe | measured | 391.44 |
| pgn-reader-dev | full | file | measured | 401.42 |
| pgn-reader-dev | full | zstd-pipe | measured | 390.69 |
| pgn-reader-dev | legal | file | measured | 167.48 |
| pgn-reader-dev | legal | zstd-pipe | measured | 166.15 |

External process partitioning, not native parallel API; shard preparation excluded.

## lab-ubuntu-latest-cbvault-rich

| Candidate | Mode | Workers | Status | Wall MB/s |
|---|---|---:|---|---:|
| pgn-reader | lexical | 1 | measured | 429.52 |
| pgn-reader | lexical | 4 | measured | 1216.34 |
| pgn-reader-dev | lexical | 1 | measured | 432.88 |
| pgn-reader-dev | lexical | 4 | measured | 1213.23 |
| disservin | lexical | 1 | measured | 254.03 |
| disservin | lexical | 4 | measured | 636.68 |
| pgn-reader | legal | 1 | measured | 228.98 |
| pgn-reader | legal | 4 | measured | 632.11 |
| pgn-reader-dev | legal | 1 | measured | 254.64 |
| pgn-reader-dev | legal | 4 | measured | 704.87 |
| disservin | legal | 1 | measured | 172.46 |
| disservin | legal | 4 | measured | 433.50 |
| freeeve | legal | 1 | measured | 124.87 |
| freeeve | legal | 4 | measured | 344.95 |
| pgn-reader | full | 1 | measured | 384.47 |
| pgn-reader | full | 4 | measured | 1049.05 |
| pgn-reader-dev | full | 1 | measured | 387.20 |
| pgn-reader-dev | full | 4 | measured | 1061.92 |

| Candidate | Mode | Input | Status | Wall MB/s |
|---|---|---|---|---:|
| pgn-reader | lexical | file | measured | 448.95 |
| pgn-reader | lexical | zstd-pipe | measured | 423.55 |
| pgn-reader | full | file | measured | 396.48 |
| pgn-reader | full | zstd-pipe | measured | 357.03 |
| pgn-reader | legal | file | measured | 234.65 |
| pgn-reader | legal | zstd-pipe | measured | 220.71 |
| pgn-reader-dev | lexical | file | measured | 449.30 |
| pgn-reader-dev | lexical | zstd-pipe | measured | 409.35 |
| pgn-reader-dev | full | file | measured | 400.36 |
| pgn-reader-dev | full | zstd-pipe | measured | 373.75 |
| pgn-reader-dev | legal | file | measured | 261.37 |
| pgn-reader-dev | legal | zstd-pipe | measured | 229.24 |

External process partitioning, not native parallel API; shard preparation excluded.

## lab-ubuntu-latest-lichess-100k

| Candidate | Mode | Workers | Status | Wall MB/s |
|---|---|---:|---|---:|
| pgn-reader | lexical | 1 | measured | 623.13 |
| pgn-reader | lexical | 4 | measured | 1566.85 |
| pgn-reader-dev | lexical | 1 | measured | 609.36 |
| pgn-reader-dev | lexical | 4 | measured | 1534.95 |
| disservin | lexical | 1 | measured | 178.25 |
| disservin | lexical | 4 | measured | 522.44 |
| pgn-reader | legal | 1 | measured | 180.03 |
| pgn-reader | legal | 4 | measured | 504.09 |
| pgn-reader-dev | legal | 1 | measured | 217.38 |
| pgn-reader-dev | legal | 4 | measured | 603.19 |
| disservin | legal | 1 | measured | 110.63 |
| disservin | legal | 4 | measured | 316.54 |
| freeeve | legal | 1 | measured | 80.18 |
| freeeve | legal | 4 | measured | 210.22 |
| pgn-reader | full | 1 | measured | 610.40 |
| pgn-reader | full | 4 | measured | 1566.89 |
| pgn-reader-dev | full | 1 | measured | 606.07 |
| pgn-reader-dev | full | 4 | measured | 1561.63 |

| Candidate | Mode | Input | Status | Wall MB/s |
|---|---|---|---|---:|
| pgn-reader | lexical | file | measured | 689.70 |
| pgn-reader | lexical | zstd-pipe | measured | 552.96 |
| pgn-reader | full | file | measured | 675.67 |
| pgn-reader | full | zstd-pipe | measured | 582.93 |
| pgn-reader | legal | file | measured | 190.03 |
| pgn-reader | legal | zstd-pipe | measured | 176.98 |
| pgn-reader-dev | lexical | file | measured | 684.44 |
| pgn-reader-dev | lexical | zstd-pipe | measured | 528.96 |
| pgn-reader-dev | full | file | measured | 616.38 |
| pgn-reader-dev | full | zstd-pipe | measured | 522.52 |
| pgn-reader-dev | legal | file | measured | 228.96 |
| pgn-reader-dev | legal | zstd-pipe | measured | 215.54 |

External process partitioning, not native parallel API; shard preparation excluded.
