# Browser WASM candidate qualification (non-publishing)

Candidate `704792e44184b266bd146ee78ff1821a202440ed` contains native 0.4.0 runtime `9e63e018fe5be55bae7132c815b9a9462a278155`. No native driver, workspace release pipeline or package graph change beyond that native candidate. The browser wrapper uses the same native parser, ChessDB record interchange and checked writer. This receipt documents testing, not publication.

## Local results

- Linux x64, Node 24.13.0 (7/7) and Node 20.20.2 (7/7), Rust 1.97.1, wasm-bindgen CLI 0.2.131.
- `npm run build:wasm`, independent `cargo run --locked --release --example native_parity`, `PGNVAULT_NATIVE_PARITY=... npm test`: **7/7**. Explicit negative cases include invalid UTF-8/UTF-16, malformed SAN, bad move words, missing termination, extra records in fragments, strict publisher admission, bad header values and tag injection.
- `npm pack --json`: development package remains `private:true`, 400,803 bytes packed, 2,368,061 unpacked, 80 entries; no repository source or consumer application data. npm archive SHA-256 `d0735e4ed2cfad211e423553ce9429034d5b3e4c6ff2b512d7cc5ddae194b44f`.
- WASM 2,047,227 raw /372,441 gzip; SHA-256 `ae4d39968c3211365cd289d5c26d06eec1899598de5cd99adf40f1fe600942aa`. Single host import is wasm-bindgen externref initializer. No Node filesystem or network entry point in WASM itself. Node loader reads package asset; Vite emits one local `.wasm`.
- External packed Node and Vite Chromium 136 consumer passed: one local WASM request, no remote requests, operations continue entirely offline after initialization, native tree and canonical byte parity on synthetic fixture.
- `node scripts/measure.mjs`: cold init 30.73ms; warm 200-record split 1.67ms and parse 11.14ms, single headers 0.060ms and checked serialize 0.085ms. Raw timings and stable output digests in `local-measurements.json`.
- Packed consumer comparison against published `gigachess@0.8.0` via `pgnImport` / `pgnExport.renderFullTxt`: `local-packed-comparison.json`. Shared annotated fixture includes nested RAV, comments and NAGs; each generated PGN re-parsed by native to verify identical complete move/annotation lines. The public representations are distinct: GigaChess returns per-node SAN/FEN/UI tree and exports preformatted SAN, whereas PgnVault returns checked moves2 + native metadata and reconstructs SAN for writing. Thus these are end-to-end public consumer timings on a narrow synthetic common subset, not intrinsic parser or writer superiority claims. Chromium browser timer granularity makes sub-ms measurements only indicative.

Local Chromium warm medians (ms):

| Case | PgnVault | GigaChess |
|---|---:|---:|
| Tiny parse | 0.10 | 0.25 |
| Annotated single parse | 0.20 | 0.70 |
| Annotated 100 independently | 22.4 | 18.1 |
| Annotated 1000 independently | 124.3 | 181.75 |
| Annotated 1000 write | 53.0 | 6.4 |

PgnVault collection parse median 6.65ms/100, 49.65ms/1000; JSON-only decode/encode of 1000 typed games 8.6/7.2ms. Cold browser init was 50.2ms including local asset load. Absolute memory reported by Node is process peak RSS, not WASM-only memory. For large documents, use the native streaming Rust API; browser operations are bounded and can run in a Worker.

## Hosted qualification: PASS

[Run 52355377189](https://github.com/forceply/pgnvault/actions/runs/52355377189), job `161933347786`, on exact candidate: all steps green, including locked toolchain, native/WASM Clippy, independent Rust oracle, Node 7/7, archive/notice checks, packed Vite Node/Chromium/WebKit offline smoke and performance comparisons. Hosted receipts are included in this directory. Qualified hosted npm artifact SHA-256 `60731a4237c218022bb352edb3f0731b23b2a5269eb26c04d835548f2b2815bb`; WASM SHA-256 `6631f211b6d07992d1523a2306d09b5eef801815a94b38419dc26589f2019f8d` (2,047,151 raw, 372,409 gzip). Local build bytes differ slightly by build environment; do not claim reproducible byte-for-byte builds or publish an unqualified rebuild.

Hosted Chromium 136 init 20.4ms; WebKit 18.4 init 36ms. Both fetched the local WASM asset once, then remained fully operational offline with native parity. Annotated 1000 per-record parse medians: Chromium 38.1 vs61.45ms (WASM vs GigaChess), WebKit 50 vs88ms. Batched WASM 33.35/39ms respectively. Writer 1000 was 26.05 vs3.65ms and 24 vs11ms, reflecting the different native checked writer and preformatted SAN surfaces. WebKit 100 independent parse calls 17 vs13ms, a real tradeoff. Browser timing resolution limits single-call measurements.

## Remaining release gates

 Real-device desktop WKWebView qualification and application integration remain separate. npm publication requires owner authorization, name ownership and publisher credentials; npm `pgnvault` currently returns 404, which is not proof of registration rights. No npm publication, release tag or OpenSpec archival has occurred.

## Final npm 0.4.0 publication — PASS, December 28, 2026

Native release `v0.4.0` resolves to `9e63e018fe5be55bae7132c815b9a9462a278155`; all three native registry archives were independently matched to the release tag and SHA-256. Browser publication candidate `337a556104eb5f4eea1b0471f20ef8e7556ce122` contains the approved npm manifest and frozen native source.

- [Same-main browser qualification 52357359212](https://github.com/forceply/pgnvault/actions/runs/52357359212): all checks green, including native oracle, Node, Chromium, WebKit and archive checks.
- [Non-publishing rehearsal 52358135000](https://github.com/forceply/pgnvault/actions/runs/52358135000): all checks green.
- [npm publication 52358821541](https://github.com/forceply/pgnvault/actions/runs/52358821541): published, then registry verification initially encountered a transient 404 propagation delay. Independent registry bytes matched exactly and a clean npm consumer passed. The idempotent rerun (job `161946394515`) verified the already-published package, actual registry download and fresh external consumer; all checks green. No republish or tag change.
- [Published package](https://www.npmjs.com/package/pgnvault/v/0.4.0), 400,818 B, tarball SHA-256 `86e497b4d6a85df2a4e3494c1de696b8e48c231256dcbdbb4a6d929b272156c1`, SRI `sha512-9+5f9JZCvYLSU8gK36+HdjzdVk8lFNYlr0pcX6PvmlHEqblAGMzVH6uRf9qa4cQLMy6b1KNdaSRJxOS13i3Ciw==`. The qualified branch and same-main archives were identical byte for byte.
- Independent clean-cache registry consumer verified full tree parse/serialization parity, record splitting, typed header edits, bare fragments and movetext-only emission.

The publication workflow is intentionally separated from native tags and uses an explicitly authorized npm publisher; no publication credential is retained in source or artifacts. Following first registration, configure a narrowly scoped package publisher or trusted publishing for future releases.

## npm 0.4.1 binding-only patch publication — PASS, December 28, 2026

The native runtime remains **0.4.0**, with the original native tag `9e63e018fe5be55bae7132c815b9a9462a278155` and unchanged native registry archives. npm patch `0.4.1` fixes cross-realm byte-view admission: valid unsigned byte arrays from another JavaScript realm can be accepted, while spoofed views, signed/other typed arrays and DataView remain rejected. No duplicate PGN parser or native runtime change.

- Exact binding candidate `0d8cc1beca3cf45ceaec6b7200d33603b7a4232c`; [branch qualification 52361940096](https://github.com/forceply/pgnvault/actions/runs/52361940096) and [same-main qualification 52391048715](https://github.com/forceply/pgnvault/actions/runs/52391048715) both green. Node 8/8, native oracle, packed Chromium 136 and WebKit 18.4 report `cross_realm_parity:true`, exact native parity and offline operation after one local WASM asset request. Qualified branch and main package archives byte-for-byte identical.
- [Non-publishing rehearsal 52391742964](https://github.com/forceply/pgnvault/actions/runs/52391742964): green. Actual authorized [npm release run 52391860970](https://github.com/forceply/pgnvault/actions/runs/52391860970) published successfully; verification initially encountered transient HTTP 404 CDN propagation (cached negative response, 300s TTL). The idempotent rerun job `162062268286` verified existing exact registry bytes and fresh package consumer, all green; no duplicate publication or native tag change.
- [Published npm 0.4.1](https://www.npmjs.com/package/pgnvault/v/0.4.1), tarball 401,043 bytes, SHA-256 `aec788267b39414a10e6d9485ad3920287eb2e9cfc9032cd497d9a1ae568c0e3`, SRI `sha512-ZMzBjIIsqpQFMOEyHDE2a3qwukC5+raPX6X0sM4hGMlXZxQ7eguQwjIla3/oSLV2I8ZjHUY6/vi9oKKnQIdspA==`; WASM SHA-256 `61ae7c61df9d547e68f6be2e002d59b4945e7c666410016024c310c20ed887fb`.
- Independent clean-cache canonical registry install and external Node consumer passed after propagation, including foreign-realm Uint8Array parsing, rejection of unsupported views, serialization and typed header edits. Registry metadata records `nativeVersion: "0.4.0"`.
