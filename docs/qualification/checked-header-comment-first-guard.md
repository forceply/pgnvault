# Checked header/semicolon initial qualification — correctness ACCEPT, performance HOLD

Exact candidate `0ebab210ab62e22f3fa0f5f1bfc1597ecb122548`, native source baseline published v0.4.0 `9e63e018fe5be55bae7132c815b9a9462a278155`; local main base `edce31c` has identical native crates and Cargo lock to published tag. No dependency or physical format change.

Native [52527717170](https://github.com/forceply/pgnvault/actions/runs/52527717170) 5/5 actual green, Linux162512924934, macOS162512924741, Windows162512924686, MSRV162512924231, release/bench162512924675. Local full all-feature 137 tests (26 suite receipts) green, strict Clippy and format, strict OpenSpec. New regression validates exact Header/Start prefix, independent existing-body append and reparse, invalid names/reserved facts/ID/start/cancellation before output. Direct shared Game/movetext, durable reopen and core source canonical roundtrip exact initial/before/after/nested annotations containing `}` under both LF/CRLF, widths1/20/80/1024 and chunk1–17; impossible multiline/NUL remains rejected. Prior negative tests now use truly impossible multiline content. Public normalized lexical events unchanged.

[Paired writer guard 52527717227](https://github.com/forceply/pgnvault/actions/runs/52527717227) 2/2 jobs succeed, x64 162512925138 and ARM64 162512924592. Independent reconciliation: 256 raw observations, four counterbalanced process blocks, 4 samples per arm per block per lane, all raw arrays/medians/paired ratios/p95 independently recomputed; complete ordinary output digests identical across *all* arms, blocks and architectures. Authored corpus repeated patterns with varied tags, not unique real games. Real10k public 2013 Lichess exact SHA `0613dd7e1c400bf277b9faa59110962acf7e3fb0c6366680741c7536e101a800` from pinned archive and verified 100k prefix.

| Platform / lane | Baseline ms | Candidate ms | Paired ratio | p95 ratio | Four paired ratios |
|---|---:|---:|---:|---:|---|
| x64 real10k source | 339.312 | 337.501 | 0.9941 | 0.9997 | .9875/.9991/.9935/.9963 |
| x64 real10k Game | 89.052 | 89.218 | 1.0033 | .9980 | .9865/1.0116/1.0138/1.0016 |
| x64 authored25k source | 113.111 | 114.440 | 1.0122 | 1.0308 | .9844/1.0162/1.0164/1.0322 |
| x64 authored25k Game | 33.046 | 33.325 | 1.0095 | .9524 | 1.0085/1.0022/1.0149/1.0125 |
| ARM64 real10k source | 256.616 | 257.528 | 1.0037 | 1.0051 | 1.0030/1.0043/1.0050/1.0026 |
| ARM64 real10k Game | 70.544 | 73.031 | 1.0374 | 1.0417 | 1.0366/1.0414/1.0319/1.0398 |
| ARM64 authored25k source | 89.339 | 91.332 | 1.0211 | 1.0184 | 1.0221/1.0230/1.0219/1.0175 |
| ARM64 authored25k Game | 21.998 | 23.735 | **1.0731** | **1.0759** | 1.0577/1.0698/1.0892/1.0758 |

Manifest SHA256 x64 `360b9b60fc5254f8f1443b48c17226b4e9df6328fdde1a8746d6d646669e383c`, ARM `8d7571269027e62108f5088c905677ecfb1cfc9e224cbd717fd95b93b4a49e08`. Max RSS x64 base/candidate140132/140108 KiB, ARM139788/139788 KiB. All output byte SHA256:

- authored25k Game `dcd4592eaaef2cfd48ddf75a2c4f835b57c4bdb88073683c7da1df8f791fee35`
- authored25k source `3d8169bddbec255b9a8e49e1bc302f39a1b5355936a3b1a4117586c6c6d4a741`
- real10k Game `0fbc9e0e3ed53c101663200147da0fccde6bce0c07aadb25c971add310ac57df`
- real10k source `a867437c522629d5a25aa2a01043eb34f2607a8fd4c53a3b49d86b00de6ed4a1`

Stable ARM authored Game regression >5% is real on this harness; not admitted as zero regression. Narrow equivalent validation/assembly optimization and controlled remeasurement required. No waiver, no release.

[Browser nonpublication 52527717005](https://github.com/forceply/pgnvault/actions/runs/52527717005), job162512924296 all13 steps green. Exact candidate-sha file, archive SHA256 `63576c24dd447667e8b292e6db0383f0045b909aaa4433b837876353bbaa25ee` verified from hosted manifest; raw WASM SHA `4ee0904293c72c2133902269bc61910013a2bd52deb5900402381c86f841988f`, 2,049,691 bytes / gzip373,201. Node8/8, independent native two-record typed tree and canonical parity, packed consumer and Chromium136/WebKit18.4 offline after one local WASM request, native/cross-realm parity true. These are existing browser compatibility tests, not a new independent browser semicolon-specific proof. Native header-only API is not exposed by this scope to JavaScript. Package is rehearsal only.
