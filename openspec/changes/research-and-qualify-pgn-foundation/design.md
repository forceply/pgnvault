## Context

Existing ecosystem includes CBVault PGN splitting/writing, GigaChess SAN and moves2, and application-level PGN import, list/index, edit and opening-tree infrastructure. Obtain owner-approved source handoffs for private material; only sanitized findings enter this public repo. Measure the exact baseline revisions, not historical application timings as parser throughput.

## Goals / Non-Goals

Goals: highest practical performance with exact semantics, permissive reuse, bounded resources, shared ecosystem integration, demonstrable improvement over CBVault PGN functionality and value to BlindBase/PlyBridge. Non-goals: new chess model, alternative move encoding, obligatory conversion, premature storage/index freeze, publication or replacing qualified consumer code before acceptance.

## Decisions

### R0: Broad discovery, not a shortlist

Search GitHub repositories AND code (names, topics, extensions, symbols, readme; permissive filters AND unfiltered searches for strongest oracles); GitLab, Codeberg, SourceHut, general web, crates.io/lib.rs, npm, PyPI, Go pkg, Maven, NuGet, C/C++ package sources and relevant ecosystem forums. Explore Rust, C, C++, Zig, Go, Java/Kotlin, C#, Swift, JS/TS, Python, other promising languages, recent independent/vibe-coded projects, old repositories, forks, abandoned implementations, PGN importers in GUI/engine/database projects, SIMD scanners and general parsing primitives. Include multi-game indexing and PGN conversion, not just single-game libraries. Search synonyms (PGN lexer, tokenizer, streaming, SAN parser, game reader, PGN database, position search, parallel, zstd, mmap, visitor, zero-copy). Follow dependencies, dependents, references, forks and benchmark citations. Record date, query, filters, pages, URLs, exact revision, dedup/fork relationship and disposition. Aim for broad saturation: at least two independent discovery methods per major language/ecosystem and repeated expansion until marginal useful candidates decline; report inaccessible indexes and coverage gaps. No arbitrary repo count substitutes for coverage. Seed ledger is only a starting point. Include any superior late discoveries.

### R1: Provenance lanes

Lane A: first-party authorized sources and license-audited permissive code (MIT/BSD/ISC etc.; evaluate Apache-2.0 and other terms). Direct reuse, fork, translation or modification allowed only after exact commit/path, original notices, dependency and ancestry review. Lane B: best-in-class restricted/unclear projects (including current pgn-reader/Shakmaty, pgn-extract) as independently pinned external benchmark executables and behavioral oracles. Implementation role must not access restricted source or tests; separate research role if needed, reviewed standalone behavioral specification and numeric targets only, no distinctive implementation details. Follow docs/provenance.md. No private code or restricted fixtures on public CI.

### R2: Benchmark and prototype architecture

Separate lexical count, exact game boundaries, header extraction, token visitor, mainline SAN validation, moves2 conversion, complete annotation/variation parsing, writing, metadata query, position/material/pawn/temporal query, opening explorer, random access, index build/reopen, and compressed end-to-end workloads. Measure matched outputs, modes and validation policies; no speed claim for omitted work. Test clean and annotated public corpora, messy PGN, CRLF, escaped tags, non-UTF8 policy, braces inside tags, semicolon comments, percent escape lines, NAGs, nested RAV, tagless games, FEN/SetUp, Chess960, null extensions, malformed/truncated input, chunk boundaries and very large games. Independent golden results and differential tests; distinguish unsupported variants. Preserve exact original bytes where promised, deterministic order and error diagnostics.

Baseline CBVault splitter/writer and applicable GigaChess codec; inventory authorized BlindBase list/stream/moves/import and PlyBridge paths. Record cold/warm, wall/CPU, bytes/s, games/s, plies/s, allocation, peak RSS, index bytes, latency distributions and I/O separately. Fixed compiler/options, hardware, corpus hash, repetitions, raw samples and commands; one and four workers plus saturation; paired same-host runs, randomized/interleaved ordering, medians and variability. Use 25k/100k/1M then 10M and 25M+ where justified, public CC0/redistributable or synthetic data, bounded CI storage; Linux x64/ARM, macOS arm64 and Windows x64, expand platform matrix where available. Compare equal workloads with every serious candidate, retain rejected experiments. Keep isolated prototypes and report regressions.

Investigate borrowed slices, fused scan/header/count, memchr/SIMD portable dispatch, safe parallel boundary handling, bounded streaming, selective visitor modes, no-copy metadata, contiguous arenas, chunked decompression, token-local normalization, direct SAN admission and fused replay/facts through qualified GigaChess, standard-start prefix reuse only if measured, selective ChessDB native plans, disposable source-validated caches and seekable compression. These are hypotheses, not mandatory algorithms. Test baseline extraction before any broad rewrite.

### R3: Product/integration boundaries

Propose acyclic dependencies: optional low-level PGN core independent of concrete drivers, GigaChess for chess semantics, ChessDB/Exec for shared game/annotation/search contracts, native PgnVault driver, CBVault/BlindBase/PlyBridge consumers. Preserve original PGN; no mandatory sidecar; distinguish stream/random access capabilities. Do not invent a second PlyByte. Evaluate writer reuse and byte-preserving editing separately. Use approved compatible shared revisions, exact result parity, and typed capability/error/coverage reporting.

## Risks / Trade-offs

Text parsing, I/O and semantic replay are different bottlenecks; caches cost storage and cold latency. Strict versus tolerant handling must be explicit. Permissive badge is not provenance. Cross-language benchmark comparisons need identical outputs. Independent review decides selection. Aim for best-in-class where feasible; minimum adoption gate is a reproducible meaningful improvement on representative existing CBVault PGN workloads without credible correctness or relevant performance regressions, and demonstrated benefit for downstream consumers. If not achieved, recommend iteration, narrower reuse or no-go.

## Migration Plan

No production migration in this change. Deliver research dossier, source ledger, reproducible harness/results, parity evidence, selected prototype or no-go, integration plan with consumer-specific migration and rollback gates, and separate subsequent OpenSpec proposals for implementation/adoption. Owner approves any next stage.
