# Targeted low-star performance discovery

Research-only, 2026-12-15. Owner explicitly requested broader discovery of obscure, performance-oriented alternatives, especially permissively licensed Rust. No new parser implementation and no source reuse approval.

21 repository searches with explicit low-star bounds, README performance terms, Rust MIT/Apache filters, forks, and C/C++/Go/Zig comparisons. All succeeded. 567 unique raw repository leads; 473 additional relative to earlier 1,449 raw repository/code-search leads, 1,922 combined. These are not 1,922 confirmed parsers. First pages only; coverage.json identifies truncated queries, still need pagination, registry and non-GitHub expansion, independent candidate triage. Search script reproducible under lab/discovery/search.py. Exact revisions, stars, root license metadata, file-path inventories, manifest signals and fork pins recorded separately. README excerpt hashes are screening receipts, not whole-document hashes. No restricted parser source inspected.

## Prioritized new lab queue
All performance figures below are author-reported, not independently measured. No license clearance based on repository labels.

| Repository | Stars at capture | License screen | Why investigate / next workload |
|---|---:|---|---|
| churchianity/minipgn | 0 | MIT | C11 single-header no heap allocation; tested on multi-GB files, author reports ~0.16 GB/s on Ryzen 3700U. Compare event visitor and multi-game traversal, permissive port candidate if proven. |
| winapiadmin/pgnparser | 0 | AGPL-3.0 | C++ mmap and resident buffer parser; author reports 421 MiB/s on Dec 2015 Lichess with statistics vs 297.4 for pgn-reader stats in their setup, 700 MiB/s on Stockfish tournament PGN. Count-only comparisons differ. Reproduce equivalent stats and exact counts; restricted oracle and independent research only. |
| andrewyernau/Rookt | 0 | MIT | Rust streaming BufRead parser and tag-filtered Lichess extraction; no PGN/GPL chess dependencies detected in screened root manifest. Isolate metadata/range/stream profile, not full SAN. |
| yahorbarkouski/ultrachess | 7 | MIT | Native Rust core with PGN module, no pgn-reader/Shakmaty dependency detected in screened manifests. Full parse/replay/emit claims; published perft performance is not PGN throughput. Benchmark native semantic and annotation profiles; audit ancestry separately. |
| HEKPYTO/SHAHMAT | 0 | Apache-2.0 | Rust PGN loader, fast movegen claims and stack-based hot paths; no GPL parser dependency detected in root manifest. Benchmark actual loader. |
| sergentbne/iron_pgn_parser | 0 | CONFLICT: Cargo MIT vs BSD-style LICENSE; GitHub NOASSERTION | Rust parser claims 2.5x python-chess (~500 games/s implied); unchecked parser. Benchmark only, resolve license conflict and exact dependency closure before reuse. |
| lakinwecker/pgn-lexer | 1 | GPL-3.0 | Original zero-copy no-allocation byte tokenizer, independent token stream benchmark and count profile. Oracle-only. |
| prescient/RustyChess | 0 | GPL-3.0-or-later in workspace | Own PGN module path and parallel import, dedicated PGN checker, annotation benchmark; Shakmaty dependency. Benchmark importer separately; oracle-only. |
| vladkvit/rust_pgn_reader_python_binding | 2 | No root license identified, Shakmaty dependency | Parallel pre-split strings and flat NumPy result; author reports 293459 games/0.41s (PGN strings), 0.14s Parquet. Separate preprocessing and materialization, no copying. |
| jromang/rookstudio | 4 | MIT | C++ PGN reader/builder paths, database-oriented import. Audit dependency tree then benchmark. |
| ririyad/chal | 0 | GPL-3.0 | Dedicated chal-pgn crate and native import bench; external application oracle. |
| hartmajr/pgn-extractor | 0 | GPL-3.0 | Rust compressed tag/position filter, selective replay; compare compressed extraction/filtering. |
| Nerver-zip/chess-database-api | 0 | MIT OR Apache-2.0 root, GPL dependency | pgn-reader and Shakmaty; native ingestion, indexing and benchmarks, not an independent permissive parser. No noncommercial Masters corpus in public CI. |
| samwightt/cbin | 0 | MIT root, GPL dependency | FlatBuffers archive, pgn-reader/Shakmaty; not independent parser, alternative storage outside scope; consider import orchestration only. |
| x429d/chedum | 0 | MIT root, GPL dependency | pgn-reader/Shakmaty backend, not independent permissive parser. |
| Pqyne/Rukh | 1 | MIT root, GPL dependency | Shakmaty 0.27; not independent permissive complete stack. |
| jmviz/pgn2csv | 0 | MIT root, GPL dependency | pgn-reader 0.19 plus rayon; compressed/parallel orchestration lead only. |
| luisfer-cli/pgnix | 0 | no confirmed license | PGN database CLI/queries; external execution pending, no reuse. |
| My-man-Spood/Focalors | 0 | GPL-3.0 | Independent-looking PGN module path; no measured parsing performance claim, lower priority external oracle. |
| goodvibs/chmog | 0 | no confirmed license | Zig project promises PGN support but implementation not verified; hold. |

21 low-star pgn-reader forks were pinned to 19 unique heads, including older 2017–2019 trees and later forks. These are not 19 independent algorithms. Compare ancestry and meaningful changes (metadata or independent restricted research role) before selecting historical oracle variants.

## Decision
The most important new candidates for the next benchmark wave are minipgn, Rookt, UltraChess, Shahmat, winapiadmin/pgnparser, and pgn-lexer. The first four are plausible permissive leads but not cleared and not yet shown to beat pgn-reader. Iron PGN Parser requires license clarification. Existing lab and prior pinned queue remain active. No final selection. No implementation or copying authorized.
