# Independent review continuation 2 — 2026-12-15

Reviewer: independent permissive research role. No production changes or owner authorization. This supplement supersedes earlier engineering dispositions only where explicit.

## Hyvok — resolved benchmark failure

Historical run 49430513025 was built and executed on all six jobs; this is not an unresolved build problem. Its per-game count fingerprint failed in every job. Raw receipts remain in docs/research/competitive-evidence/49430513025.

| Corpus | Expected mainline | Observed moves (both architectures) |
|---|---:|---:|
| Lichess 25K | 1,658,987 | 1,649,726 |
| Lichess 100K | 6,717,385 | 6,691,134 |
| CBVault rich 100K | 6,717,385 | 12,893,226 |

The rich corpus has 17,353,987 full-tree plies; neither count matches. Zero reported errors in all original adapter outputs. No timing ranking.

Independent public-API diagnostic: run https://github.com/forceply/pgnvault/actions/runs/49491962323, review revision 16e4ed8ced001fe97f5ad0cd7d2e85ecf16689b9, upstream Hyvok/chessparser 21ccccb3940eb576af01e715c636c4b0b3545c60. Both hosted jobs succeeded, all eight fixture observations per architecture identical. Original synthetic fixtures and adapter under lab/permissive-review/hyvok; captured stdout/stderr and compiler/dependency versions under hyvok-receipts. Successful workflow means probe execution, not conformance.

| Fixture | Mainline expected | Observed | Diagnosis |
|---|---:|---:|---|
| ordinary | 4 | 4 | exact expected tokens |
| clock-comment | 4 | 4 | first move replaced by closing brace; count alone insufficient |
| variation | 4 | 6 | variation mixed into mainline, trailing parenthesis in token |
| numeric-nag | 4 | 5 | NAG returned as move |
| tab | 4 | 3 | adjacent moves combined |
| result-in-comment | 4 | 1 | premature termination |
| asterisk-in-comment | 4 | 1 | premature termination |
| semicolon | 4 | 6 | comment words returned as moves |

All fixtures completed with parser state COMPLETED, exit 0. Source inspection explains the behaviors: the iterator recognizes result substrings without maintaining comment context, and the move parser does not preserve variation/NAG semantics. No upstream modification performed. **REJECT whole architecture for PgnVault**; individual source paths remain HOLD for provenance, no compelling reuse proposal. Existing distinct board snapshot representation, spdlog/fmt dependencies and unresolved optional Conan dependency closure reinforce the engineering decision. These are specific pinned API observations, not conclusions about all future releases.

## libpgn — refined relicensing evidence

Pinned 502bc02905161d54f2705ac1be05d8f4466004e1. Git metadata across 302 commits: 295 attributed to youkwhd and 7 to fwttnnn. Both author-name groups use the same normalized Git author email (verified locally without retaining or publishing the address). This supports the hypothesis of a renamed author and considerably reduces the earlier uncertainty. It does not independently authenticate the author, establish rights to third-party code or exclude uncredited contributions. GitHub API associates no account with the relicense commit and gives no verified signature or contributor list. Earlier GPLv2 to ISC transition recorded at 99f2eef45f563063497a96e50ac9073b26e6054d. No pre-relicense implementation inspected during this step.

**HOLD provenance; do not adopt**. Seek explicit rights confirmation if any specific component becomes competitive. Existing crashes remain unresolved, no usable throughput evidence. It is not necessary to pursue speculative license clearance for code without an engineering adoption case.

## Iron PGN — separate dependency blocker

Pinned 3d5cb0bf5b5d7674a61b43c4e23098b61aa877be, tree 4e40d3392a9a78a22fa319e1002ddb8e4d061ee8. Three declarations: Cargo.toml MIT; pyproject.toml SPDX BSD-3-Clause-Attribution; LICENSE custom BSD-like attribution text. The SPDX identifier is a recognized license identifier (https://spdx.org/licenses/BSD-3-Clause-Attribution.html), but this does not resolve whether the exact repository text matches or the Rust crate is separately licensed. Exact files:
- LICENSE blob 93b7842b495e281ae098d92738b369c95bef3dc6, SHA256 f8d9623cd1f0249cf6a0e63eef4b79a6a6448349ee0b7aac4dcd3d8bc22b4c70.
- Cargo.toml blob bf5c75bedc70878e4be13d0f680d569cf126c833, SHA256 32be949c8d164c3dfc04c2a30174df642a47919291a79a9b4d354c82865b0639.
- pyproject.toml blob e0c73207aadecf24946aed2e425bca22f7b7298e, SHA256 03ac13f2984ca577c2cd46dae013671e6dbf86b07cffd4a409382b418a8e4fec.
- uv.lock blob cdbd14fb084d1433c914e7cac9996005379935a6, SHA256 f478ce5b7daf2ceadf8ea76602c7696fd472c032a554b51169e340fbdc234c9d.
- src/python/iron_pgn_parser/classes.py blob 2d2cd9d7d6c2f1307f588449878c206832dc5246, SHA256 3cd2827cfd9d4850a527ce1be1465ca7642ac9747600f03cc34a2bbcc0641096.

Python runtime declares chess>=1.11.2; lock pins chess 1.11.2, sdist SHA256 a8b43e5678fdb3000695bdaa573117ad683761e5ca38e591c4826eba6d25bb39. Python class directly imports chess and chess.pgn visitor types. Upstream package explicitly GPLv3-or-later (https://pypi.org/project/chess/). Native Rust parser still requires independent provenance and licensing assessment; do not claim it is GPL merely because a separate Python binding uses GPL. **REJECT complete package for the intended permissive foundation; HOLD native paths**. No contact with upstream was made, no legal clearance, no usable native benchmark.

## Additional discovery triage

Three previously pinned leads were checked out separately at exact revisions; shallow clones limit ancestry review. No copying approved.

### CorentinGS/chess
f99b6df178dcd37b97553cd9f131c3029caac515 tree 228d35488b1adcd16a5e0241834392be5185e0bf. README expressly says this is a fork of notnil/chess even though GitHub fork metadata false. Root MIT Logan Spears 2015. Treat lineage as fork, not independent invention. Native Go scanner, public ScanGame/TokenizeGame/ParseNext, owning Go chess model; go.mod declares svgo dependency (full closure not reviewed). HOLD scanner.go, lexer.go, pgn.go; exclude board, fixtures, image tooling. Relevant hashes:
- scanner.go f914aa49a5b2cee14b54623449149db1a0023a2f / d53a6fe6afe85258d30e4bb2d2154bdd89184727fac828e4b7020751ad9bc5cd
- lexer.go 9eab1a09957e5cf8b69be61413b493d8b4626538 / e2ca25fdff78d674801c07c51a6b21502a3b1ef719322ff84283745f46038f95
- pgn.go c1624ab8d36b1f9f4943e4e5c51c88adeabcd0f7 / 4521ad059ac7a9377b0b7daf1f513953ca9f08acb9480cccf842318d096aacb1
- LICENSE a31aebcf3d2079bbbea9d38ccdb6d88867753b60 / 6ba46a8df9016cf217fe515e997b8646fd469d01091acd0fd72d22d3c8ef56ef
- go.mod 13931e986f3f728b282c4e17fe8872b1419c5022 / 22deffc85706821fefbcec402f6043e5a8a13c3544eaa1be49fdf06af8af8bce

### fianchettochess/ChessCore
694c81d62e9b25a5b0222776199bd6b615e230b5 tree 560890a25c2b52d2896631f194ab7ca928088b3e. MIT Jared Brewer 2026. Public package explicitly carved out of Fianchetto application; earlier source ancestry and rights not established. Swift 6 Foundation-only library, docc plugin is separate build-time dependency. PGNParseResult owns all games, strings and tokens, explicit oversized-record report; 8 MiB movetext limit, alternate game/board model. HOLD lexical paths; no whole-library adoption. Exact paths:
- Sources/ChessCore/PGN.swift bed2058328547ef78ec415d56931f6900589d649 / fb6aa8776870855ab73cea3abbf571670e02127849a12c5471159316daa6fe3d
- Sources/ChessCore/PGNLexical.swift 81f82b61f95672c3388467b12412ae48c3e2dfcc / ed9f0973e181c5f35cd2b4ac55558ba23b1aa30db6db14996fe234f9e02d6957
- Sources/ChessCore/PGNTokenizer.swift b6fab9d52db9a5c0ab8a56602f27a5bef1800755 / ee9ad1048f9de6f90bd1eca1fc322a1eb2c79b575c7efc33cbdfcb75d27b6c68
- LICENSE 6660af01bb3496a21ec7ca5bf991198294c76f8e / 2ca1360e67bc9f23c3a5185788673e408df3406662561569f0393e98de53e928
- Package.swift c83c2edd5c96644a30202c8f3d5ffe0d8480d3cc / 462dde1c87bf43c360a72f0d13278e15e9a4ae3c2b5efa4cd1523bea2d404e70

### JadenStrudwick/cgn
16384bd88f3a630a2b8e9cce82f77f299bc63625 tree 666e06800b1776722813fbc945a122ac8fc36548. Root MIT Jaden Strudwick. Cargo.toml directly declares pgn-reader 0.25 and shakmaty 0.26. It is a compression wrapper using existing parsers, not a separate lexical architecture. No need to qualify as independent permissive PGN foundation; REJECT wholesale adoption, HOLD any standalone compression component pending separate scope and provenance. Compression/storage format outside current parser foundation mission. No dependency source inspected. Cargo.toml blob 301cd56d18d7ddb7849c9eca1957999260f6188e, SHA256 bd33ec6e5580e4141d204f8f303c0fa185b52604abb1fb155ecb860c57a2d67c.

## Late candidate hosted screen
Original Go and Swift public-API adapters and isolated workflow at 0cc2752894fc6a9dcb110e3b4f70eea6e35d2304. Run https://github.com/forceply/pgnvault/actions/runs/49492093584. Real Lichess 25K, count/fingerprint only; Go streaming legal/owning and Swift owning lexical are different internal profiles and cannot be ranked as equal full-work parsers. No port. Results not yet established at dossier drafting.

## Decision

Foundation HOLD, no implementation. Hyvok and Iron whole-stack adoption rejected, libpgn hold with stronger identity evidence, late candidates still require qualification/ancestry. No new source reuse permission. Exact-event and legal/streaming/round-trip gates remain. This is targeted continuation, not complete candidate search or legal opinion.

### Captured late-screen checkpoint

ChessCore Swift hosted x64 Lichess 25K: 5/5 count/fingerprint samples match, median whole-process 2.6273 MB/s, median RSS 192720 KiB (~188.2 MiB). Owning lexical parser, no legal replay claim. This is not competitive for the proposed foundation; retain solely as external correctness/diagnostic reference. Individual Swift paths remain HOLD, no reuse. Go job remains in progress at capture; no throughput or correctness claim. All captured Swift raw evidence is retained in late-receipts.

### Completed late-screen result

Run 49492093584 completed 2/2 jobs, 10/10 count/fingerprint samples matched. Corentin Go x64 Lichess 25K median whole-process 0.8254 MB/s, RSS 9688 KiB (~9.46 MiB), public Scanner.ParseNext owning game path. It is not an equivalent internal-work comparison to lexical-only implementations. No performance claim about its separate ScanGame/TokenizeGame paths. REJECT whole-parser foundation on present evidence, retain separate scanner/lexer paths HOLD absent a compelling independent benchmark. ChessCore results above unchanged. No new permissive reuse proposal. The complete raw receipts are now recorded for both jobs.
