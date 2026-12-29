# Final optimized checked header/comment qualification — technical ACCEPT

Exact candidate `1e3030c943b18ddcc0df1eba1e0cf17be9b705b2`, published baseline native v0.4.0 `9e63e018fe5be55bae7132c815b9a9462a278155`, identical binary A/A control, first frozen candidate `0ebab210ab62e22f3fa0f5f1bfc1597ecb122548`, delimiter-only `d0b579ae691d749f81455294fe30600e707ac353`, full header borrow candidate includes `6a74046`. Full runtime is exactly the first fixes plus two scoped equivalent optimizations; native dependencies/lock unchanged. First exact HOLD documented in `checked-header-comment-first-guard.md`. No waiver.

[Controlled guard 52531511614](https://github.com/forceply/pgnvault/actions/runs/52531511614), x64 job162525891337 and ARM64 job162525891853 both actual success. Independently recomputed 640 raw observations: four counterbalanced process blocks, four samples per arm per cell per block, 2 corpora × 2 lanes × 2 architectures × 5 arms. Baseline/control binary SHA identical. All raw source counts/output bytes/hashes match every arm, process and architecture. All ordinary output byte SHA match previous frozen guard. Wall medians in ms, geometric paired block-median ratio against baseline and pooled nearest-rank p95 ratio. Native serializer only; not browser/app latency.

## ubuntu-24.04

Manifest SHA256 `bdf80c4799e180525a80d79052c0b4b22cc307547a5ba615c2666b3e2ef9d7cc`.

| Corpus / lane | Arm | Median ms | Paired ratio | p95 ratio | Four paired ratios |
|---|---|---:|---:|---:|---|
| real10k/source | baseline | 329.604740 | 1.000000 | 1.000000 | 1.0000, 1.0000, 1.0000, 1.0000 |
| real10k/source | control | 329.879554 | 1.001519 | 0.986368 | 0.9992, 1.0017, 1.0024, 1.0027 |
| real10k/source | frozen | 330.284278 | 1.001932 | 0.978809 | 1.0006, 1.0018, 1.0047, 1.0006 |
| real10k/source | delimiter | 328.412784 | 0.996612 | 0.976699 | 0.9940, 0.9954, 0.9995, 0.9975 |
| real10k/source | candidate | 329.343090 | 0.999264 | 0.977144 | 0.9981, 0.9998, 0.9973, 1.0018 |
| real10k/game | baseline | 82.604602 | 1.000000 | 1.000000 | 1.0000, 1.0000, 1.0000, 1.0000 |
| real10k/game | control | 82.809378 | 1.002402 | 1.000306 | 0.9881, 1.0063, 1.0079, 1.0074 |
| real10k/game | frozen | 84.966835 | 1.029809 | 1.038736 | 1.0233, 1.0334, 1.0351, 1.0274 |
| real10k/game | delimiter | 84.201947 | 1.021193 | 1.014746 | 1.0180, 1.0180, 1.0207, 1.0281 |
| real10k/game | candidate | 76.011589 | 0.922482 | 0.916119 | 0.9196, 0.9202, 0.9202, 0.9300 |
| authored25k/source | baseline | 98.965324 | 1.000000 | 1.000000 | 1.0000, 1.0000, 1.0000, 1.0000 |
| authored25k/source | control | 98.430460 | 0.993520 | 0.984179 | 1.0004, 0.9744, 1.0001, 0.9994 |
| authored25k/source | frozen | 102.066249 | 1.028475 | 1.028364 | 1.0403, 1.0127, 1.0268, 1.0344 |
| authored25k/source | delimiter | 100.483621 | 1.013512 | 1.004207 | 1.0214, 0.9964, 1.0153, 1.0211 |
| authored25k/source | candidate | 100.202148 | 1.010232 | 0.997083 | 1.0153, 0.9938, 1.0128, 1.0192 |
| authored25k/game | baseline | 28.961856 | 1.000000 | 1.000000 | 1.0000, 1.0000, 1.0000, 1.0000 |
| authored25k/game | control | 28.898983 | 0.997828 | 0.984345 | 0.9814, 0.9948, 1.0069, 1.0085 |
| authored25k/game | frozen | 29.717236 | 1.024206 | 1.052465 | 1.0255, 1.0227, 1.0416, 1.0074 |
| authored25k/game | delimiter | 28.794113 | 0.995956 | 0.977386 | 0.9899, 0.9866, 1.0061, 1.0014 |
| authored25k/game | candidate | 25.311516 | 0.874462 | 0.853537 | 0.8699, 0.8690, 0.8799, 0.8791 |

Max RSS KiB: baseline 140,244, control 140,232, frozen 140,252, delimiter 140,268, candidate 140,260.

Exact binary SHA256:

- baseline: `37e42132be8953c02054932a113a1e53e6b1fc37b5a1f9d38ceed74145cd6829`
- candidate: `fd84ffbe984d17b482eabee5dd27b2cee71e8073ce2b3d389c70d09db97bfa5a`
- control: `37e42132be8953c02054932a113a1e53e6b1fc37b5a1f9d38ceed74145cd6829`
- delimiter: `badd0d6672bfa0b7142b81fd260417b00c7466bd41622648d532aa5008c2fb37`
- frozen: `37712c33ccaee3d29eb079faac132138a8478df84c5d65742b9a5b6840a8ba34`

## ubuntu-24.04-arm

Manifest SHA256 `98988afd63988a1250f2f1e021a445782e99ab3337eeb19df6def5b2f11c1bd6`.

| Corpus / lane | Arm | Median ms | Paired ratio | p95 ratio | Four paired ratios |
|---|---|---:|---:|---:|---|
| real10k/source | baseline | 257.356107 | 1.000000 | 1.000000 | 1.0000, 1.0000, 1.0000, 1.0000 |
| real10k/source | control | 257.647364 | 1.001442 | 1.001128 | 1.0017, 0.9994, 1.0005, 1.0041 |
| real10k/source | frozen | 258.248813 | 1.004007 | 1.004627 | 1.0036, 1.0012, 0.9991, 1.0121 |
| real10k/source | delimiter | 256.596627 | 0.998207 | 0.999408 | 0.9956, 0.9957, 1.0003, 1.0012 |
| real10k/source | candidate | 257.422780 | 1.000999 | 1.001582 | 0.9983, 0.9994, 1.0007, 1.0056 |
| real10k/game | baseline | 70.773096 | 1.000000 | 1.000000 | 1.0000, 1.0000, 1.0000, 1.0000 |
| real10k/game | control | 71.295928 | 1.007766 | 1.004870 | 1.0041, 1.0078, 1.0062, 1.0130 |
| real10k/game | frozen | 73.576138 | 1.038443 | 1.034682 | 1.0370, 1.0347, 1.0341, 1.0481 |
| real10k/game | delimiter | 73.435811 | 1.038713 | 1.035558 | 1.0358, 1.0326, 1.0435, 1.0430 |
| real10k/game | candidate | 64.058352 | 0.905962 | 0.902713 | 0.9043, 0.9029, 0.9043, 0.9124 |
| authored25k/source | baseline | 89.179373 | 1.000000 | 1.000000 | 1.0000, 1.0000, 1.0000, 1.0000 |
| authored25k/source | control | 89.319457 | 1.002560 | 1.003012 | 1.0008, 1.0051, 0.9981, 1.0063 |
| authored25k/source | frozen | 91.371126 | 1.024892 | 1.025891 | 1.0250, 1.0253, 1.0209, 1.0284 |
| authored25k/source | delimiter | 90.776230 | 1.018106 | 1.017649 | 1.0191, 1.0182, 1.0169, 1.0183 |
| authored25k/source | candidate | 90.931815 | 1.020711 | 1.021501 | 1.0216, 1.0191, 1.0218, 1.0203 |
| authored25k/game | baseline | 23.310564 | 1.000000 | 1.000000 | 1.0000, 1.0000, 1.0000, 1.0000 |
| authored25k/game | control | 23.644596 | 1.017493 | 1.009327 | 1.0133, 1.0437, 1.0080, 1.0054 |
| authored25k/game | frozen | 25.478730 | 1.091844 | 1.085704 | 1.0954, 1.1063, 1.1010, 1.0652 |
| authored25k/game | delimiter | 24.695030 | 1.064966 | 1.063270 | 1.0736, 1.0782, 1.0549, 1.0534 |
| authored25k/game | candidate | 20.611970 | 0.887048 | 0.886726 | 0.8744, 0.9162, 0.8938, 0.8647 |

Max RSS KiB: baseline 139,724, control 139,788, frozen 139,792, delimiter 139,776, candidate 139,788.

Exact binary SHA256:

- baseline: `7a745024177e7acf84fb07f0b584f885486d8875383a56f7374d87aaad19eaf1`
- candidate: `fce0c9b791d6cffe9c8552385203968e63fe31e846191914e82e2b762e8d78f7`
- control: `7a745024177e7acf84fb07f0b584f885486d8875383a56f7374d87aaad19eaf1`
- delimiter: `3921dcf0e1ceeecc22d16a29f5728b453cf1052be4e832170375e80dd6978dbd`
- frozen: `9aa41144eb8b0ef386f99c33ed833503e5647752a041134faac288098e52549c`

## Result and scope

The prior stable ARM64 authored short-Game regression is reproduced on frozen (+9.18% paired, +8.57% p95). Removing redundant delimiter scanning alone partly recovers it (+6.50% paired, +6.33% p95), but does not pass a 5% threshold. Borrowing immutable Header strings/tags and emitting once into the already local atomic buffer avoids unnecessary string/vector copies and restores performance while retaining preflight ordering, exact output, cancellation, and full validation. Full candidate authored Game vs published baseline improves 12.55% paired x64 / 11.30% ARM64; real10k improves 7.75% / 9.40%. Every paired block supports improvement. A/A variation far smaller (ARM authored Game +1.75% paired). Full source lanes no meaningful regression (maximum +2.07% paired / +2.15% p95). RSS effectively unchanged (largest full candidate increase 64 KiB). Stop exploratory churn; exact candidate technically accepted for later coordinated release qualification. No implication of universal speedup or app performance.

Public real10k source SHA256 `0613dd7e1c400bf277b9faa59110962acf7e3fb0c6366680741c7536e101a800`. Same exact output across both campaigns:

- authored25k-game.pgn: `dcd4592eaaef2cfd48ddf75a2c4f835b57c4bdb88073683c7da1df8f791fee35`
- authored25k-source.pgn: `3d8169bddbec255b9a8e49e1bc302f39a1b5355936a3b1a4117586c6c6d4a741`
- real10k-game.pgn: `0fbc9e0e3ed53c101663200147da0fccde6bce0c07aadb25c971add310ac57df`
- real10k-source.pgn: `a867437c522629d5a25aa2a01043eb34f2607a8fd4c53a3b49d86b00de6ed4a1`

## Correctness and browser compatibility

Local all-features workspace 137/137, strict Clippy/format and strict OpenSpec. Native same-commit [52531511171](https://github.com/forceply/pgnvault/actions/runs/52531511171) 5/5 actual green: Linux162525890988, macOS162525890453, Windows162525890521, MSRV162525890186, release/bench162525889667. Existing header-only API and exact resident/streaming/durable/core source comment regression fixtures unchanged. Source and native output digest equality independently retained; no cancellation, error or semantic relaxation.

WASM nonpublishing [52531511265](https://github.com/forceply/pgnvault/actions/runs/52531511265), job162525890139 all13 steps green. Archive candidate SHA matches exact1e3030c; archive SHA256 `9fe03706bd31d63052e5ba281798bbccf9e4c3d5d9ac7ed97bacd2f8c294ebe7` verified. WASM SHA256 `ee2d237af0942b3f4af65255af177ca3ca26e9a25e9fae6e6bb6a15a3e43fbc3`, 2,045,486 raw / 372,228 gzip bytes. Node8/8; packed offline Chromium136/WebKit18.4, one local WASM request and native/cross-realm parity both true. Existing browser compatibility (not a new browser-specific semicolon fixture); native-only header API. Archive rehearsal, not release.

No merge, tag, publication or downstream pin. Coordinated actual published dependency convergence, native package rehearsal and separate owner approval remain.
