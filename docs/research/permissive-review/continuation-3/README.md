# Independent permissive review continuation 3 — 2026-12-15

Reviewer: ChatGPT, independent permissive research role. Source-of-record supplements the initial review, continuation and continuation-2. No owner authorization, port, or production change.

## Corentin Go lexical-only screen

Exact f99b6df178dcd37b97553cd9f131c3029caac515, same upstream as continuation-2. New original public-API adapter, revision 21785990e07c27c478fad8d5ea57a7c6cdea7859. Hosted run https://github.com/forceply/pgnvault/actions/runs/49493058893 completed 4/4. ScanGame + TokenizeGame, explicitly 16 MiB maximum scanner buffer; no legal replay or owning chess positions. Destination square and castling tokens counted with variation depth, independent canonical game/mainline/full-tree counts and per-game mainline fingerprint. Undefined, token Error and unbalanced counts separately inspected. Five repeats each. Raw receipts retained.

| Corpus/platform | Game and both ply counts/fingerprint matches | Undefined tokens per sample | Raw observed MB/s (unqualified) | RSS KiB |
|---|---:|---:|---:|---:|
| Lichess 25K ARM64 | 5/5 | 816 | 38.54 | 8960 |
| Lichess 25K x64 | 5/5 | 816 | 30.51 | 8988 |
| CBVault rich ARM64 | 5/5 | 3301 | 35.63 | 9580 |
| CBVault rich x64 | 5/5 | 3301 | 34.68 | 15952 |

All 20 samples match counts; 0/20 pass the stricter lexical criterion due to undefined tokens. No qualified throughput, no exact lexical payload or result parity, no assertion these are identical internal-work comparisons. Separate diagnostic run https://github.com/forceply/pgnvault/actions/runs/49493327779, revision 594c5bd3ac6f40b5c442a3ef3e792f3b59f7dac7, reproduced 816 undefined tokens on x64 25K. Every undefined token's value was hex 2f (slash). Inspection of pinned permissive lexer confirms the leading digit path does not classify slash-containing draw notation as a result when slash follows the digit. This explains why count/fingerprint parity does not establish lexical correctness. Rich undefined-token composition was not diagnosed. No upstream changes or repair port.

**REJECT current Go scanner/lexer reuse proposal on engineering grounds**. Prior whole-game parser rejected. Provenance HOLD for scanner.go, lexer.go and pgn.go remains, with no reason to pursue clearance now. Do not rank the raw timings as conformant results.

## Final explicit scope boundary for previously eligible paths

The earlier ACCEPT decisions were eligibility for a future *proposal*, never authorization to copy. Refine scope to exact line ranges and exclude all else.

### minipgn — narrowed eligibility

Exact churchianity/minipgn aee93c2a915abb5446178aba3a3ee338b5196336, mpgn.h blob 68dba0fd71d693f6591165dc4c8e057946b481c8, SHA256 95e96a05463c30d7326d6594ce730a6c6942a9d9c576645cc1d2aece14908982. Retain Nick Hayashi 2026 MIT notices as already documented. If owner later approves a specific comparative experiment:
- Lines 643–693: tag name/value lexical bounds and quote/escape handling, independently adapted to explicit-length input; validate strict and tolerant grammar, escaped backslashes, malformed final quote and split boundaries.
- Lines 599–641: comment and percent escape payload boundary handling only. EOF semantics must be specified independently; do not inherit NUL termination, missing-newline errors or line-counter cost.
- Lines 560–597: NAG and RAV lexical boundary handling only; must independently implement range, depth and recovery requirements.
- Lines 427–446: trivial ASCII lexical classification, if needed; native Rust equivalents preferable.

All other lines excluded from current eligibility, including SAN decoding and move flags, C structs/ABI, pointer arithmetic and global error mechanisms, game result handling, line tracking, tests and fixtures. The listed blocks are proposals only and refer to exact line intervals at the pinned revision, not self-contained approved C functions. Any additional source-derived helper requires review. Independent implementation of ordinary standard-defined classification or token boundaries may not need source reuse; log actual provenance honestly. Use exact tested candidate revisions only. No comparative evidence that a port beats idiomatic Rust.

### Disservin — unchanged narrow eligibility

Exact e6ef6b7a54a38534864f4cdafe8354162cd3e23e, src/pgn.hpp lines 264–341 only (delimiterIndex), blob 60c7f66dff5ffbb37042e5220f41b0426c84f6fa, SHA256 737d08943dd59942954a9f0cdb83f84ba53de8492de3c11ab308f7459e26855e. Retain complete MIT notice. Prior GPLv3-era root license and other source excluded. Port only if a matched, exact-output experiment demonstrates a useful gain over independent Rust. Existing explicit SIMD attribution: +0.58% ARM64, +7.43% x64 on one Lichess count workload; no automatic adoption. No third-party runtime dependency needed for a separately reviewed native implementation; dependency closure of any future implementation must be audited after actual dependency selection.

## Final discovery cross-check (public metadata only until license confirmed)

Public web search queries: Rust PGN parser chess crates.io MIT streaming, Rust zero-copy PGN parser alternatives, multi-language streaming PGN parser benchmark, public repository search for Rematch, hyperchessbot/pgnparse and echecsjs/pgn. Exact GitHub metadata from API:
- Terkea/rematch 7adb3a80936b6e46d8ec87c27c30193a5bc9c500 tree 5b235ce3b87ae2ec0701fdbb3e9ea435b8191ead AGPL-3.0. Public ADR describes own PGN implementation; do not inspect or import source in permissive lane. Refer as potential external oracle to restricted role, not an accepted competitor without measured evidence.
- hyperchessbot/pgnparse 474af79df53dbed11a02e7e77bdba504a64692c0 tree d457ec58de4f92fd4fba0a282a95cc1663dd79a7 MIT already in lab ledger. Cargo.toml blob 28d52c9bd1fc1972a5d213caa7626f4fefd888a5 / SHA256 ee994474db3c5e4b1cf8bb6fb2cdf51ed4c0fcb5bed8c93c29af5a85fc9f0600 directly depends on shakmaty 0.17.1 and pgn-reader 0.16.0. Public API is a visitor wrapper and owns SAN/UCI/FEN/EPD output, not independent parser. Source path src/parser.rs blob 2b3540efda335640dfd5865f20e5ea3c20ad464b / SHA256 717376d3ec8ac3b9d4c9331e8f1cf10191dd531f0f2da7ce950805425befaf11. REJECT complete architecture as independent foundation; HOLD individual wrapper paths, no dependency source inspected.
- polpena/chess_parser d7c667708c40582c3c875bb12b7225e01455c57b tree daa00c7da6913e55cfcc7f61af70335fb033089d no reported license, already in ledger; public description custom pest grammar. HOLD, external-only, no source inspection.
- Ckaf/pgn_parser 0f80229c410f31723bb633c2de2bce351cda3c7e tree 78f00b752bb209d85b91722e45e0a3f6bb3d23ac MIT OCaml; HOLD metadata-only, no credible matched performance claim verified.
- TheRealAlexxx/pgnforge 6f6e25fe63787b229441f5c699802c842f6d6b7c tree cb43026f155ed929ae7b8f2bdcc8a6f084832d32 MIT Python; HOLD metadata-only, distinct full legal engine and no demonstrated native lexical performance.
- TheThirdOne/pgn4 515531aaa732fa8158bd5e5f14b3228e0339eed1 tree f6b1dc5f00c2c5b1bd785b4a1f85b4e2f266e8d3 MIT Rust. Four-player PGN4 dialect; exclude from standard two-player competitive foundation selection, no source copied.
- echecsjs/pgn a7ce1adde4cfd9764512e0d1106347dbdccfea03 tree 0badf44f07d7a0699d7180c793997acdb82f267f MIT, already in lab ledger. Public package declares @echecs/san peer dependency and Peggy grammar generation; not simply zero-dependency at package boundary. Previous six executions failed, prior adapter default export assumption inconsistent with current named export source. Repaired original API adapter checks named/default export against npm version 5.0.0, captures exact npm lock and errors. This is version-pinned npm screening, not proof artifact corresponds byte-for-byte to Git commit. Run https://github.com/forceply/pgnvault/actions/runs/49493616966. Pending when drafting; no throughput claim. No copying eligibility.

## Consolidated independent recommendation

Foundation: native independent Rust. No complete competitor qualifies for immediate adoption. Narrow eligibility for minipgn lexical ranges and Disservin delimiter search only. Other reviewed sources either hold or reject reuse, and no other code approved. Retain exact immutable pins, actual licenses/notices, reviewer identity, copied spans and modification log for any later experimental proposal. No whole parser, upstream fixture or alternative chess board may be imported.

Maintain workload-specific evidence rather than composite rankings. The seven-counter lab 49433660723 establishes prior measured statistics winner winapi and streaming memory envelope of pgn-reader, not exact payload or legal replay. Exact event lane 49434415947 verifies minipgn adapter's raw token stream on two corpora but excludes whitespace and move numbers. GigaChess 0.5.1 semantic lane 49429740501 matches pretokenized mainline moves2 and is faster than released Shakmaty on those specific cases, not end-to-end PGN or Chess960 final-position parity. Do not blend these profiles. New restricted runs observed as completed via run metadata only; no restricted source, source-derived details or unscreened handoff inspected. Numerical envelopes and independent restricted handoff remain for the separate review role.

Engineering exit criteria for owner decision: G.1 candidate/justified exclusion ledger including credible late leads; G.2 equivalent full annotations, legal/Chess960 and writer/round-trip, size/stream chunk/parallel/OS coverage, current internal baselines and exact output hashes; G.3 approved restricted handoff and exact permitted path/dependency review. Current task advances independent permissive review only, not closure of those gates. Final decision authority belongs to owner; implementation freeze remains. No open-ended speculative relicensing or slow whole-parser ports. Additional candidate discovery may be stopped by owner only after credible coverage and exclusions are documented. This review is not exhaustive or a legal opinion.

### Echecs completed result

Run 49493616966 completed 1/1, 5/5 count/fingerprint samples matched Lichess 25K. npm artifact exports named parse, stream, stringify (no default); original adapter's default-only import explains its failed execution for this version. Actual @echecs/pgn 5.0.0 public named API, exact package lock retained. x64 median whole-process throughput 3.2912 MB/s, RSS 758744 KiB (~741.0 MiB). Each sample reports zero hard parser errors and 50,000 warnings; warning categories not captured. Correct game and mainline counts only, no complete annotation or writer parity claim. Full owning tree does different work from native lexical APIs. REJECT whole-architecture adoption on present evidence, HOLD individual paths. No compelling performance reason to port. Future exact writer comparison may be useful as a separate profile. No adoption permission.
