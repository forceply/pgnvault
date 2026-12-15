# Independent permissive review continuation 5 — 2026-12-15

Reviewer: ChatGPT, independent permissive research role. No implementation or source import authorization. Separate workload profiles; metadata extraction is not a legal or lexical parser benchmark.

## VafraChessDB metadata and raw record extraction

RJurjevic/VafraChessDB bcb0577692a484b5f9d906347f1c1a44b796627e tree c25c07135892fa0965600657561f0833345d6efd. Original benchmark adapter and workflow at 4d09450083c3fd80ed05211c827645935c5c6876. Hosted run https://github.com/forceply/pgnvault/actions/runs/49496801162; both jobs completed successfully. Compile five unchanged upstream C# classes into an isolated .NET 10 console benchmark, exclude SQLite, UI, importer and all other app code. No upstream source committed to PgnVault. For each game consume RawPgn, count tags, re-encode text to UTF-8 and hash concatenated bytes, count fallbacks and ordered per-record length FNV. Independent canonical export oracle uses lab/corpus.py records; tag counts from canonical tag-line layout. Five process repeats per corpus, time includes process start and output hashing; RSS includes .NET runtime. Raw receipts under vafra-receipts.

| Corpus | Games | Tags | Exact output SHA256 | Ordered length fingerprint | MB/s | RSS KiB |
|---|---:|---:|---|---:|---:|---:|
| Lichess 25K | 25000 | 374896 | faedd63d0ab81187c32216e5095e1d9f448fdd4af98931d76db8c7e2b3ad16ea | 10133871626030861170 | 32.5911 | 75820 |
| CBVault rich 100K | 100000 | 999821 | 60fb20a5261abd6f0700f4c575d261ceddcc11db4f3cb4a87405a39b2a884a0c | 16158606024799641766 | 105.6189 | 77372 |

10/10 samples match all six fields (games, tags, UTF8 byte count, concatenated SHA256, ordered length fingerprint, fallbacks). Both corpora zero encoding fallbacks. Hashes equal complete input bytes for these canonical UTF8 inputs. First sample has substantial startup/warmup variance; median of five, no removal of first sample. Not byte-preservation proof for BOM, arbitrary encodings, tagless consecutive games, leading blank lines, arbitrary malformed records, or general grammar. No exact tag payload digest separately validated (raw input text verified), no move or annotation parsing/writer reserialization claim.

Pinned MIT root copyright 2026 Robert Jurjevic. GitHub public path history: PgnParser.cs two commits (fd2c58367b31611655666eb98442d91092e00d49 and fb0bb7c56361b8332eac0d82f0a03bdc25eeb116), both RJurjevic; RawLineReader.cs two, PgnEncoding.cs one, PgnGame.cs two, NameNormalizer.cs one, all RJurjevic. License added later same day 2026-12-11 b8cd84a274b8acce72fc671ec08bebd6d98a748d. This supports common authorship but does not prove independent origin. Exact paths (Git blob / SHA256):
- LICENSE c3f6a29d82db3575d60a2d83db8664bc369c0b09 / e2b590e6c32a7a52c8a43e97d5dcce7c3f027fae84119821d0d1d4aa30fe0af1
- PgnParser.cs ac8406e14b7cc28f370975918f99e54719319809 / 6f0131ff5511ef5f420f908efaed71f7fdecd857c67ab4be85dc3d91a579dff7
- PgnGame.cs 1b9cf3cd36990aaf9d7daa44044ee3dbd7e8b05e / 4f55fec37785a70ab4d2b3993e82d014a753ad35ba8d24e5e89346dd1e3135b7
- PgnEncoding.cs 2dc7f109f02afaf44ef52f42267b9077306a0434 / 2dfe12b55d527327ef6e174fe70ed191b40c4fda763c9ce722cd8c052ddf111c
- RawLineReader.cs d6067fd7b55d7e0047add2e6179f9d9e389aa438 / 33037237a804a129cb3bde879fe26908b62092c4dd1641693bcd7e0041f947ed
- NameNormalizer.cs 0784fcd38729a9ebceca29bbcae683f465367158 / 3cb295c7765d46a1183dbbdf42d79aab8b106074a9b28374378d845de879f16c.

Selected build only uses .NET standard libraries, including code-page provider. No SQLite package needed for the adapter. Original application declares Microsoft.Data.Sqlite 10.0.16; exclude it and database code. Runtime licenses and ancestry not fully reviewed for any proposed reuse. Source observes line-based tag boundaries and preserves raw text after decoding; leading blank lines/BOM removed, tagless consecutive result-terminated games not split by this API, as inferred from pinned source and not separately executed. No claim of source-preserving writer for all input. HOLD all source paths; useful external metadata reference. No reason to adopt full architecture. Need same-output internal range/preservation benchmark before quantitative adoption decision.

## Sopel97 — native Windows qualification

Sopel97/chess_pos_db ceaa001725c6206830bbe116c5d1bbb13743736d tree f2dee77dda197809347c6b94f0dae294f258e1c9. Exact supported Windows-family MSVC adapter at ae73f64e62fe02ed1c93519e13454983be0845af. Unmodified upstream chess source subset, no database or BCGN build. Lichess 100K public CC0 corpus prepared by Linux job with independent frozen input SHA256; one-day CI artifact for cross-platform transfer. Windows runner verifies hash and measures public LazyPgnFileReader with 16 MiB buffer and mainline moves iterator, per-game count fingerprint, whole-process timing and self-reported peak working set. No result claim until samples exist.

Initial run https://github.com/forceply/pgnvault/actions/runs/49496731392: corpus job success, Windows compile failed with missing std::string declaration in Chess.h (modern MSVC 14.52.37025), subsequent constexpr diagnostics. Raw logs retained under sopel-first. Not a parser correctness or performance failure. Compiler-only forced standard header /FIstring in retry revision 19f6149c72f762238068496481ca502514470dfb, no upstream code change. Retry https://github.com/forceply/pgnvault/actions/runs/49497066653, not complete at dossier drafting.

Root MIT copyright 2019 Tomasz Sobczyk. GitHub path history: src/chess/Pgn.cpp 14 commits 2019-10-18 through 2020-08-28; src/chess/Pgn.h 12 commits, all associated Sopel97. Root license history one commit a82ab4013700a876010ec56d490193b97b229ddf (2019-10-17, same account), predates Pgn.cpp initial recorded path. Exact hashes:
- LICENSE 9d7e95a68bcadd34b18b389470358fd0db411e52 / 9010e5869b29b8814ebe85f99743fba4035d9074b8c40f2450a04bcc9f58fd20
- src/chess/Pgn.cpp bd0c55afa89ccfd7085ccddfb3561afb80fa2d7d / 05d2450615a83784709696617bbba7eeb99788eb984dd2a5c08a92f1d6b66083
- src/chess/Pgn.h adb2dbe517c9a642062e03b2537df0d87d9a4f0c / 8550f218de06cc2f57b259ed4c7aae6d3a5dcbb13cc09a9dddd227eebb7ab68c
- src/intrin/Intrinsics.h 40963d6dc110d8d3af3edcf8471147cd0810e605 / 74abd913c1e84b61d84dbcd6474ce0007eb485437a7785207a892ac81f6b94ef
- lib/xxhash/LICENSE 7de801ed1bc78d479419e6e4fdaf7f665e4086c1 / 86ec6953794503942b70fcd4f35b565d44f63f703b7037ce44dad965c4aaae91.

Position.cpp includes vendored xxHash (separate BSD license Yann Collet), relevant to benchmark subset build but not a required dependency of an independently selected lexical component. Do not transfer alternate board, SAN engine, BCGN, tests or vendor. Ancestry of helpers and dependency closure not yet cleared; no proof of originality. HOLD Pgn.cpp/Pgn.h; exact source reuse not proposed until qualifying evidence and independent review of any selected ranges.

## Status

Independent native Rust recommendation unchanged. No new source clearance. Windows retry pending at capture, Vafra reference qualified only for two canonical corpora. Zbase range/writer and specialized comparisons remain open. G.1–G.3 and owner approval remain HOLD.

### Sopel retry checkpoint

Run 49497066653 completed: all upstream C++ translation units compiled after the forced string header. Link failed due to duplicate Windows SDK thunk definitions and unresolved SDK functions from the adapter's working-set instrumentation (build log in sopel-retry). This is not a measured parser failure. Third revision b7b55abab4d617522c86e26b5174002a032852a7 removes Windows SDK headers and working-set measurement from the original adapter, retaining upstream source, forced standard header, count validation and timing. This retry is submitted; RSS will be unavailable. No throughput claim until a successful measurement. Earlier statement of pending second retry superseded.

Windows log text has CRLF normalized to LF for Git review. Original downloaded artifact hashes are retained in windows-original-log-sha256.json.
