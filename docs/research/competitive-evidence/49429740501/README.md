# Exact SAN-to-moves2 comparison

Run: https://github.com/forceply/pgnvault/actions/runs/49429740501
Revision: e95744cf0b3b75a1034fa90d59a22273c66b361a
6/6 hosted jobs passed; 72 raw timings.

| Platform/corpus | Games | Plies | GigaChess ms | Shakmaty ms | GigaChess time reduction |
|---|---:|---:|---:|---:|---:|
| semantic-ubuntu-24.04-arm-cbvault-rich | 100000 | 6717385 | 240.415 | 293.078 | 17.97% |
| semantic-ubuntu-24.04-arm-lichess-100k | 100000 | 6717385 | 343.720 | 376.082 | 8.61% |
| semantic-ubuntu-24.04-arm-lichess-25k | 25000 | 1658987 | 85.136 | 92.914 | 8.37% |
| semantic-ubuntu-latest-cbvault-rich | 100000 | 6717385 | 407.234 | 460.195 | 11.51% |
| semantic-ubuntu-latest-lichess-100k | 100000 | 6717385 | 322.690 | 379.651 | 15.00% |
| semantic-ubuntu-latest-lichess-25k | 25000 | 1658987 | 81.135 | 95.298 | 14.86% |

Same pretokenized mainline SAN and canonical moves2 output with game separators; exact output SHA-256 matches across rounds, engines and architectures for each corpus. Includes legal SAN resolution and forward transition, move encoding, buffer fill. Excludes PGN traversal, extraction, output I/O. Different engine internal state is not assumed identical; no final position or variant parity. Comparison is released Shakmaty, not development revision. GigaChess retained as baseline; no foundation approval.
