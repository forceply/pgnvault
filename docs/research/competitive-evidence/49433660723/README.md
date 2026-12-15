# Matched statistics qualification

Revision: 97ca6a4a29f87ee72f457686d76c5da8a691931c
Run: https://github.com/forceply/pgnvault/actions/runs/49433660723
6/6 jobs; 36/36 profiles; 180 paired-rotation samples. Seven aggregate counters validated independently. No exact payload, general PGN or legal-move equivalence.

| Corpus/platform | Adapter | Wall MB/s | Internal MB/s | Median peak RSS MiB |
|---|---|---:|---:|---:|
| lab-ubuntu-24.04-arm-cbvault-extreme | minipgn | 422.64 | 501.13 | 487.36 |
| lab-ubuntu-24.04-arm-cbvault-extreme | reader-release-resident | 923.91 | 1409.45 | 487.60 |
| lab-ubuntu-24.04-arm-cbvault-extreme | reader-release-file | 1287.54 | 1295.16 | 1.72 |
| lab-ubuntu-24.04-arm-cbvault-extreme | reader-dev-resident | 932.25 | 1416.88 | 487.60 |
| lab-ubuntu-24.04-arm-cbvault-extreme | reader-dev-file | 1290.69 | 1299.01 | 1.60 |
| lab-ubuntu-24.04-arm-cbvault-extreme | winapi-mmap | 1805.33 | 1826.27 | 488.91 |
| lab-ubuntu-24.04-arm-cbvault-rich | minipgn | 321.28 | 367.89 | 160.86 |
| lab-ubuntu-24.04-arm-cbvault-rich | reader-release-resident | 311.07 | 354.23 | 161.21 |
| lab-ubuntu-24.04-arm-cbvault-rich | reader-release-file | 348.54 | 350.17 | 1.71 |
| lab-ubuntu-24.04-arm-cbvault-rich | reader-dev-resident | 313.44 | 356.20 | 161.21 |
| lab-ubuntu-24.04-arm-cbvault-rich | reader-dev-file | 347.11 | 348.78 | 1.79 |
| lab-ubuntu-24.04-arm-cbvault-rich | winapi-mmap | 500.56 | 505.63 | 162.50 |
| lab-ubuntu-24.04-arm-lichess-100k | minipgn | 445.65 | 532.58 | 74.24 |
| lab-ubuntu-24.04-arm-lichess-100k | reader-release-resident | 401.83 | 471.65 | 74.59 |
| lab-ubuntu-24.04-arm-lichess-100k | reader-release-file | 445.08 | 449.55 | 1.72 |
| lab-ubuntu-24.04-arm-lichess-100k | reader-dev-resident | 386.97 | 449.97 | 74.60 |
| lab-ubuntu-24.04-arm-lichess-100k | reader-dev-file | 444.78 | 449.28 | 1.60 |
| lab-ubuntu-24.04-arm-lichess-100k | winapi-mmap | 690.57 | 729.29 | 75.82 |
| lab-ubuntu-latest-cbvault-extreme | minipgn | 639.79 | 928.45 | 487.51 |
| lab-ubuntu-latest-cbvault-extreme | reader-release-resident | 909.07 | 1562.43 | 488.02 |
| lab-ubuntu-latest-cbvault-extreme | reader-release-file | 1478.51 | 1487.85 | 2.15 |
| lab-ubuntu-latest-cbvault-extreme | reader-dev-resident | 893.58 | 1571.69 | 488.00 |
| lab-ubuntu-latest-cbvault-extreme | reader-dev-file | 1505.73 | 1518.58 | 2.15 |
| lab-ubuntu-latest-cbvault-extreme | winapi-mmap | 1806.71 | 1865.25 | 489.32 |
| lab-ubuntu-latest-cbvault-rich | minipgn | 327.84 | 374.23 | 161.01 |
| lab-ubuntu-latest-cbvault-rich | reader-release-resident | 341.20 | 391.79 | 161.65 |
| lab-ubuntu-latest-cbvault-rich | reader-release-file | 426.02 | 428.01 | 2.15 |
| lab-ubuntu-latest-cbvault-rich | reader-dev-resident | 358.84 | 416.42 | 161.65 |
| lab-ubuntu-latest-cbvault-rich | reader-dev-file | 427.81 | 429.80 | 2.15 |
| lab-ubuntu-latest-cbvault-rich | winapi-mmap | 443.92 | 447.03 | 162.94 |
| lab-ubuntu-latest-lichess-100k | minipgn | 372.87 | 473.61 | 74.39 |
| lab-ubuntu-latest-lichess-100k | reader-release-resident | 446.52 | 582.81 | 75.00 |
| lab-ubuntu-latest-lichess-100k | reader-release-file | 556.91 | 565.60 | 2.15 |
| lab-ubuntu-latest-lichess-100k | reader-dev-resident | 440.34 | 576.78 | 75.02 |
| lab-ubuntu-latest-lichess-100k | reader-dev-file | 561.04 | 570.09 | 2.21 |
| lab-ubuntu-latest-lichess-100k | winapi-mmap | 587.79 | 623.49 | 76.25 |

Winapi mmap leads all six whole-process comparisons; pgn-reader file input has bounded memory (~1.6–2.2 MiB RSS), unlike resident or mmap profiles whose RSS reflects input pages. mmap RSS is not private heap allocation. minipgn is competitive in some lexical profiles, but loses aggregate statistics throughput on most corpora, particularly extreme. No decision that minipgn is a sufficient implementation foundation.
