# Independent review continuation — 2026-12-15

Reviewer: same independent permissive research role. No production implementation, publication or owner approval. This supplement updates the earlier path dispositions only where explicitly stated.

## Hosted Bragd and Disservin streaming screen

Run: https://github.com/forceply/pgnvault/actions/runs/49490367550
Source revision: 53497bf94b6de31fbfc5ead8ccb082f6f4a422d5.
Six jobs completed successfully; 60/60 observations matched the canonical independent game count, mainline-ply count and ordered per-game ply-count fingerprint. Exact existing pinned corpus hashes, source pins, raw samples, workspace lock/metadata, compiler and hardware receipts are retained under streaming-receipts/. Five repeats/candidate/job; alternating process order; common whole-process wall clock including file input and peak RSS from GNU time. No raw upstream source imported; original benchmark adapters call public APIs.

| Platform / corpus | Bragd MB/s | Disservin MB/s | Bragd RSS KiB | Disservin RSS KiB |
|---|---:|---:|---:|---:|
| ARM64 Lichess 25K | 166.62 | 303.80 | 1764 | 5064 |
| ARM64 Lichess 100K | 168.74 | 318.14 | 1828 | 5064 |
| ARM64 CBVault rich | 231.08 | 317.82 | 1828 | 5064 |
| x64 Lichess 25K | 153.47 | 223.51 | 2384 | 5492 |
| x64 Lichess 100K | 153.82 | 223.51 | 2284 | 5504 |
| x64 CBVault rich | 169.83 | 193.64 | 2340 | 5492 |

Disservin 1.14–1.89x faster; Bragd lower RSS. Outputs are matched counters, but Bragd also computes selected metadata, offsets, and initial SAN strings internally; Disservin invokes tag/move callbacks and omits raw NAG/result payloads. Both exclude legal replay and full ordered annotation equivalence. These are screening comparisons, not exact equivalent-work full lexical performance rankings. No direct comparison to seven-statistic or exact-event lanes inferred.

## Disservin focused ancestry and component disposition

Exact previously pinned file src/pgn.hpp (blob 60c7f66dff5ffbb37042e5220f41b0426c84f6fa, SHA256 737d08943dd59942954a9f0cdb83f84ba53de8492de3c11ab308f7459e26855e), revision e6ef6b7a54a38534864f4cdafe8354162cd3e23e, tree f374aa654f7abc2ff8c98f75a3a24c6ff8f989d6. Root LICENSE blob e8a87e02a48df6824f57a15d7cb68ab58f078729, SHA256 5860e7607afbf4c7e91bad5549b71d16fc4eceb90f0c671cd77a343ae7461a2a.

Important license history: earliest root license commit 6dab502 (2022-04-18) is GPLv3; root license removed and replaced with current MIT on 2023-02-18 (0440fa2dcb6dd66424d66d5ed01d5ef8245cf721). At that MIT commit, no PGN-named files are present. Do not infer blanket relicensing rights for the older library. No GPL-era implementation source was inspected. The streaming PGN history located by pathname begins later in 2023. No entire library reuse clearance.

Narrow scope: StreamBuffer::delimiterIndex template, src/pgn.hpp lines 264–341 at exact pin, only. Git blame for all 78 lines assigns to five 2026 October commits: 01111e371c78b542d005331c689ee70134caf02b, 9336314e670cf4219a818a210793147477e45559, 354a2a60ae30e4975844af13f46843762d2c646a, 2a608d58f44776909bb6e2c09505e97ba1451319, 3af102c53752472c208d48921ece705b1f0d1626. GitHub commit author account Disservin for all; 2a608d5 verified signature, others unverified. Local Git author spelling varies. No external source attribution or dependency in this narrow block detected; standard C++ types and compiler SSE2/NEON intrinsics. No assertion of absolute originality; maintain evidence and suspend eligibility upon contrary findings.

**ACCEPT for narrowly scoped permissive reuse proposal only**, limited to this later-authored delimiter-search function. Retain complete MIT license and copyright (2023 disservin), attribution, exact source/hash and port modifications. No generated include/chess.hpp, upstream tests/fixtures, StreamBuffer as a whole, board code, or other functions included. Any additional copied types/helpers must be independently reviewed; native Rust implementation should use its own types and bounds contracts. No C++ runtime or dependencies approved for production. Whole-parser architecture REJECT for PgnVault's lossless contract; other paths HOLD.

### Independent SIMD attribution

Run https://github.com/forceply/pgnvault/actions/runs/49490904176; revision 413113367b42955dbf776f17861df7c1fa0a9821.
2/2 hosted jobs successful; 20/20 count/fingerprint observations matched. Same source, adapter, compiler flags and corpus (Lichess 100K), except compiler preprocessor macros removed in scalar variant to disable the explicit parser SSE2/NEON branches. Four macro sites in the generated header recorded. This does not disable general compiler auto-vectorization; comparison isolates explicit branches approximately, not all SIMD. No source changes or port.

| Architecture | Explicit SIMD MB/s | Without explicit SIMD MB/s | Throughput gain |
|---|---:|---:|---:|
| ARM64 | 303.69 | 301.95 | 0.58% |
| x64 | 293.03 | 272.77 | 7.43% |

No material ARM64 improvement established on this workload. x64 improvement modest and should be checked on annotation-heavy exact-event workloads; not proof of advantage over idiomatic Rust memchr or a qualified independent scanner. Engineering disposition: retain as optional component candidate, **do not port at this stage**. The scoped provenance eligibility does not require adoption. The historical 2023 root-license change reinforces exclusion of whole-library reuse.

## Bragd focused ancestry and component disposition

Pinned e0f56acaa355b75800ac497a74830402ab5c955a, tree 761a61af273663bc819986be63606d7958e322e6. crates/bragd-gamefiles/src/chess/lex.rs blob 1701e379cc2f6fd470847d1398fdbbd61dd9cda1, SHA256 f459ebf02917b0ae84da6302078cfba71ba2fd562d9aa35ce0d4fd6af41e0f06; scan.rs blob 4f5c439db21e62c9fe3dfdff8581fff3e317467e, SHA256 36b7e81dce847190fcce81b03848b4a9ee850ba54cd222f549a6b8af29209a1f. Crate LICENSE blob 30cff7403da04711c46979a06f6bf8eb10ee088a, SHA256 4776aa4377c404954d1cc823cfc95d46c8e21f9f8c1779624462ea56f31fcdfa.

Traced lex.rs through move from crates/bragd-library/src/chess/lex.rs at 64fc601dad5b6bc0616c5a659339a0e76143413d (old blob 1f6c683fb1ce244c8c0b5f5e096bd05d1cf844ab, SHA256 b0598a7c45129b2a1076f4799e54d2b3d808f641fbf8129613d1f6a718a51a6b) to 9879feb90c6ef25e023f844283e7b6117ebe1d78. Only module-reference documentation changes in the moved file. Both signed verified GitHub commits mapped to mwo-dk; initial repository and initial implementation root licenses MIT Michael W. Olesen 2026. No explicit external source notices located in lex.rs. Direct code dependencies std::io and memchr only. Independently inspected cached exact memchr 2.8.4 package: archive SHA256 4566d79b1fa17cb1520b5ec00f8d8865b2121b8e2e27a6ebbac504f45d86eb36 matches upstream lock; license Unlicense OR MIT. Choose MIT, preserve Andrew Gallant 2015 license; LICENSE-MIT SHA256 0f96a83840e146e43c0ec96a22ec1f392e0680e6c1226e6f3ba87e0740af850f. Default std/alloc features no additional normal dependencies; optional logging and rustc-internal features excluded. crates.io API failed 403, package itself inspected rather than relying on registry label. Entire Bragd workspace dependency closure not cleared.

**REJECT for reuse in the current foundation on engineering grounds**: line reader and movetext lexer already use ordinary BufRead and memchr; line cap discards remainder, tokens normalize/drop annotations and escapes, UTF-8 text input and per-game limits conflict with PgnVault raw-byte contracts. No measured selected-component advantage established. Narrow lexer ancestry and dependency screen does not reveal a licensing blocker, but there is no compelling reason to create a reuse proposal. scan.rs and pgn.rs remain HOLD for any future path-specific proposal; whole crate and all rules/legacy file/asset/fixture paths excluded. External behavioral reference for metadata/offset and cancellation only. No claim that its lower RSS alone establishes a better architecture or superior equivalent-work parser.

## OpenPGN failure diagnosis

Local tiny independent public-API fixture probe at pinned c732eec3a16dfedc45b8982e1a6d3e2f8b6acad5. Source/build inputs in original lab/permissive-review/openpgn/probe.c, actual raw observations openpgn-probe.txt. No upstream fixtures imported. Decisive result game with two SANs returns 3 items (includes result representation); brace comment and NAG also return 3, status success. Unfinished result '*' returns code 10, as does RAV. README explicitly excludes RAV and has no plan for rich features. Previous lab adapter also counted all returned items as plies, which is wrong for successful decisive games; thus prior failures not solely adapter, but any successful counter requires excluding result sentinel. Original adapter's output cannot be ranked. **REJECT complete architecture for PgnVault**; individual paths still HOLD, no sufficient evidence of advantageous component. No repair can make the existing API fully annotation-preserving without altering upstream behavior; further narrow microbenchmark only if compelling.

## Revised decision

Independent native Rust core remains recommended. Minipgn scoped lexical eligibility retained; Disservin narrow delimiter helper now eligible for a proposal, not port authorization. Bragd and OpenPGN whole-architecture reuse rejected on engineering grounds; previous unresolved provenance and dependency decisions unchanged unless superseded above. Additional mandatory work: exact annotation payload and round-trip, legal Chess960/moves2 identity, cross-platform production-quality streaming, remaining credible-candidate/Hyvok adapter resolution and remaining dependency closure, reviewed restricted-lane handoff, owner decision. No implementation gate closed. Scope intentionally prioritized three high-relevance candidates; not a claim of exhaustive review.
