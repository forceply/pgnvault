# Independent permissive review continuation 4 — 2026-12-15

Reviewer: ChatGPT, independent permissive research role. All work isolated on review branch. No implementation authorization.

## Native low-star candidates — hosted results

Run https://github.com/forceply/pgnvault/actions/runs/49494445053, revision 540645858db580b25747fe20b267c9ea64b5b18d. Four jobs completed. Original public-API adapters, two upstream pins, actual 25K Lichess and CBVault rich 100K, five repeats each, alternating order. Whole-process wall time, GNU time RSS, independently expected game counts, mainline counts, ordered per-game count fingerprint. These are mainline count screens with different internal work; not equal full lexical or legal replay profiles.

| Platform/corpus | pgn-stats MB/s | RSS KiB | Ailed MB/s | RSS KiB |
|---|---:|---:|---:|---:|
| ARM64 Lichess 25K | 65.63 | 3128 | 141.53 | 1804 |
| x64 Lichess 25K | 53.82 | 3664 | 124.02 | 2176 |
| ARM64 CBVault rich | 48.99 | 3128 | 148.14 (FAIL, raw) | 2172 |
| x64 CBVault rich | 54.87 | 3692 | 163.07 (FAIL, raw) | 2396 |

pgn-stats 20/20 count fingerprints match. Ailed 10/20 match. On rich, all ten Ailed samples yield 14,340,007 move tokens instead of 6,717,385 mainline plies or 17,353,987 full-tree plies. Raw failing throughput excluded from ranking. pgn-stats rich corpus SHA256 60fb20a5261abd6f0700f4c575d261ceddcc11db4f3cb4a87405a39b2a884a0c matches the previously independent seven-counter run 49433660723; its three reported annotation counters match exactly (675476 comments, 1673910 NAGs, 1420293 variations) on both platforms. This is extra aggregate evidence, not raw payload or full-tree move parity. Lichess 25K annotation counters not independently checked in this step.

### pgn-stats
SamruddhBorker/pgn-stats 88066ee2ec0cbbd73a81bce07ecc1341996d0176, tree 8202bc36bd46df05d5f3016c8bebcf43db0a43e7. MIT copyright 2026 naik69119. Exact paths:
- LICENSE blob e27bfa2540c92ce37823597ad2c62712979be860, SHA256 28dba14db2545293a9da4b6b3347ab0bf2e15b71a5788e4156ffbce31b5f2b34.
- src/parser.cpp blob 8cd71cdbd18a06d5638d9bd1a1ca5e3f3fbc92a6, SHA256 ae06ec40698b7db0abb6e38cad63a855c93d3cb6e95dbb30964c1efcfbfacfb2.
- src/tokenizer.cpp blob 1dc5dec2275526b5d712c62eff5af2d000f495dc, SHA256 3ff673b2053331f96585b5679d58ae74457ef1cc0310c7c0043ed8d5a7851d11.

Build links only these two sources and standard C++ dependencies, uses public headers. Upstream shallow checkout limits ancestry; do not infer originality or account identity from license. Exclude all fixtures and vendored doctest. Parser deliberately strips check/mate/glyph detail, owns tags and moves, counts but does not preserve variations. Useful correctness reference but throughput not compelling. REJECT whole foundation, HOLD individual source paths. No source copied.

### Ailed
Ailed-AI/ailed-soulsteal 9f5f1793757872bfe5ca4f740360561155ab4dd1, tree e2ffcef488be47dea899a1bde31550530a59ad01. MIT root. README claims 60K+ games/s for its pipeline; not independently established by this different parser-only profile. PgnParser public API called without legal conversion. Cargo.lock pins Shakmaty 0.27.3, compiled as dependency only, no restricted source inspected. Actual source uses own line-oriented extraction but no variation depth management, can lose a following tag line, and whitespace-based comment skipping can omit/misclassify tokens. Rich results confirm correctness failure, not exact attribution of every mismatch. No whole-crate adoption due to dependency and engineering scope. Individual native parser paths HOLD; REJECT parser architecture.
- LICENSE blob 70aa7ce1d13bb3eaeee668229f8f3aea09478771, SHA256 793092fc96dffe016f4faf69d812a1fa6a8d767c8c8d02597b7a531802220769.
- Cargo.toml blob ff6300fcea221853c7c78a1fc25ae028945ecd56, SHA256 2d777677facadac8912d9c54c531345df95f4b008929db3226f4e78d5fa61b68.
- src/game/chess.rs blob a054536cc460c1cf967428c87123c889fca2a3bb, SHA256 3422a87397ff4733719fc6bcc99cce2af02b35bc55527ebacbc402afe54dfd61.
Shallow history, no path clearance.

## Other native leads inspected at exact ledger pins

- PogSmok/pgn-reader a14683c6c9af057adb5b5d026f0abb0e1bf6aee8 tree 2a7ea934ebbd1a1f4ffb021b803b4c5804143235, Apache-2.0. Interactive viewer; fixed total input 262144 bytes, max 2048 content items, depth 10 (src/consts.h). Not a large-corpus reader; exclude full parser foundation profile without altering upstream behavior. HOLD individual paths. src/extract.c blob f1cd48fb4275c160628a670349af25c95a6a308a / a3f9e648cf960df438e2341b5a13e1926f7abfde43c05f61fedfc43e28c5b2d1.
- LucCPP/PhiltGeN f08a3d338b45ba0a3de64dfc57a6357c7f802ee9 tree 003c470a2633d0522b1eba6d96b6d0e33e5106fb MIT. src/philtgen.hpp blob 3ad358ff9b8883cc971c68ff72ec71c75ac9ffdb / a0fb6ff80301e72d179a4f58b8c900bf60760274705bd93e6d84a30f67522db0. Line-oriented tag filtering and copying, not move parser; exclude from full lexical rank, retain separate metadata/range benchmark lead. HOLD.
- snowdrop4/spooky-chess 7eba6c1dd744c222325d25defc6b83990a9e6a40 tree 6919b4318aa10fad2687ecd864a25a8f9ddd344f MIT. Cargo.toml directly uses tree-sitter and tree-sitter-pgn 1.4.3, src/pgn/mod.rs consumes grammar. Not independent lexical architecture; qualify tree-sitter grammar separately if useful. Upstream fixtures numerous, excluded. HOLD. Cargo.toml fd2fb482e57fa9059f219bb6e55eceb45f6cc407 / 8f304925ac38dca592311089110378be885af48f24a14424a15d9a9e0d87d12a.
- dotneB/duckdb-chess 0aadec5bf1c4cd747965f18555396940506ba4d2 tree b0c60a8eeff819a8ac763ba40f0d5af48906e52b MIT. Cargo.toml directly depends on pgn-reader 0.29 and shakmaty 0.30, DuckDB application wrapper. Not independent PGN parser, no whole-package reuse. HOLD selected non-parser paths. Cargo.toml afacdc1c628f4926ea5d3d7c29de1811d397588b / 471a5248949a5a03952c55c27d4a33c0113148166c0c64c6c157195564c0e2ca.
- MortenLohne/pgn-traits 54708cc028552ef80678623beb81226c48b17ae4 tree ec35831b312785ec21d6ed355f504feffbc1d1b0 MIT. Trait declarations for generic game positions, FEN and SAN; not an executable parser. Exclude from throughput comparison. HOLD any API reuse. Cargo.toml 50d00f42d60064387c39e310823030d0d2298ea7 / 17405df592f6a0594945dc8a5360ee434a563161bb2450b234b9232db062b7eb.
- OhMyDitzzy/LazyChess b74f359b100125aed82fc0788312bbc60e0a1c2c tree 255afadfec71847c29c148730736764fd0971fa5 MIT. src/pgn.rs parses one string into tags and move strings, line-local stripping and no multi-game streaming/variation contract. Own separate board. Exclude as general database parser foundation, HOLD exact source.
- Sopel97/chess_pos_db ceaa001725c6206830bbe116c5d1bbb13743736d tree f2dee77dda197809347c6b94f0dae294f258e1c9 MIT. HIGH PRIORITY unresolved. Public benchmark claims 7.54M positions/s, 86.62 MB/s on 1.457M stripped Lichess games, own old i7-920, not matched to our corpora. src/chess/Pgn.h exposes LazyPgnFileReader with borrowed moves/tags/positions, buffer must exceed largest game. Docs explicitly say not strictly conforming and Windows/MSVC only supported. Need isolated native Windows build and/or unmodified portable subset screen. No claim of result. Do not modify source or import alternate chess engine/BCGN. HOLD exact source and complete dependency/ancestry.
- Anant-Siwach/zbase 439586d42be33b7fbe24bc43c5d5812207457901 tree 56bc34d435c6a44bbf5ddb7b00c3f72c8cd07526 MIT. Swift macOS app, source PGN.swift provides gameRanges, parseGame and write. Existing CBVault/Morphy lineage documented for non-PGN paths. HOLD PGN paths, candidate for range/writer reference, not evidence of native speed. Avoid unrelated format code.
- RJurjevic/VafraChessDB bcb0577692a484b5f9d906347f1c1a44b796627e tree c25c07135892fa0965600657561f0833345d6efd MIT. C# .NET10 SQLite application claims multi-million-game import, stream ReadGames API in PgnParser.cs. No independent parse-only timings yet. Priority metadata/range/writer screen, not alternate database adoption. HOLD.

All inspected checkouts were shallow and exact pin/tree matched existing ledger; no production source import. Root license not sufficient clearance. No upstream fixture data used.

## Coverage and exit

See coverage.json for all 56 original ledger entries, exact original metadata plus current research triage. It is an index to evidence, not proof that all credible leads are qualified or excluded. Entries marked pending/limited must be resolved in relevant lane before G.1. In particular Sopel97 is not dismissed on star count or age, Vafra/Zbase writer/range profiles not conflated with lexical throughput, Java and remaining language leads still unresolved. Additional obscure-discovery entries and independent restricted research remain separate. No restricted source inspected. Existing minipgn and Disservin narrowly eligible proposals unchanged. No new ACCEPT. Foundation recommendation remains native Rust; no G.1-G.3 closure or owner authorization.
