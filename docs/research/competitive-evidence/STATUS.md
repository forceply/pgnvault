# Competitive lab status — research only

Owner direction remains: no implementation or source copying before full competitive lab, independent provenance review and owner foundation approval.

| Lane | Immutable candidate | Hosted run | Status at capture |
|---|---|---|---|
| Wave 1 | a4c05337db6b4ce7f7ec291aa2ddec08aae451a0 | 49427481764 | 10/10 jobs, all receipts; pgn-extract unresolved |
| Wave 2 | 153ae24a10bb1c42b6d63b04309e820e4e7d98b1 | 49427856924 | Four receipts captured; extreme pending |
| Wave 3 | 6a02f4dcb683e0dd1a1d840b4c6047c80a26a9e3 | 49428701236 | Full variations, esca, CBVault standard, pgn-extract repair, running |
| Native candidates | bfd0fb83bb3353114cd42ea512698f24d54c5829 | 49428933405 | Hyvok and libpgn, alongside esca and pgn-reader reference, submitted |

First wave confirmed pgn-reader as measured leader on skip, parsed SAN and legal visitor profiles. On 1M real Lichess games (67,507,026 plies), x64 2,645.85 MB/s skip, 627.51 lexical, 182.92 legal. ARM64 2,150.31, 547.24, 191.16 respectively. CBVault range output and freeeve owned move output cost more work. No winner across every profile yet.

Mandatory remaining work: exact move identity and final positions, annotation/variation event parity, same-output skip/range, owning output and streaming comparators, GigaChess SAN/moves2 baseline, historical mmap pgn-reader releases, parallel and compressed workload, full native/query/writer benchmarks, complete candidate adapter/exclusion ledger and qualified permissive path audit. No inference of source eligibility from measured speed or repository-level license. Restricted source remains inaccessible to implementation roles; only public interface oracle execution in the lab.
