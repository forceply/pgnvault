# Core implementation checkpoint — not a release authorization

Runtime commit 092d14eed1c4b7fa687a89772e4a4c35589c7d7b, Core source tree 4c861618e65842892a99fae1009fb6db05eec2f1. Based on proposal e0a9e68; independent of the frozen 0.4.1 candidate da53c8c. Only native_writer.rs changes runtime code. No dependency or publication changes, no new physical driver code or provenance source.

Local Rust 1.97.1 locked offline release test evidence:
- native_legacy_tag_fidelity: 4/4, including 37,449 exhaustive short values, 2,056 long slash-run and suffix cases, 4,096 deterministic randomized values; strict structural and decoded style identity. Exact old bytes required whenever old structural and semantic results matched. Canonical writer round-trip and original-byte passthrough remain separate; legal replay and move sequence matched in selected adversarial cases.
- native_tag_fidelity: 5/5, existing checked policies, raw bounds, original-byte passthrough, strict replay and worker tests.
- native_writer_zero_alloc: 1/1; 1,000 fused games for each old checked and new legacy policy plus 1,000 annotated games, zero heap allocations after warmup. Measured existing buffer allocations excluded, as documented.

Strict OpenSpec validation passed. Exact initial implementation native CI run 52484538960 and nonpublishing WASM 52484538921 triggered; final test/doc commit will run the same gates. Actual CBVault assigned fields and end-to-end performance need separate isolated qualification, no production dependency update. The truth table still requires independent reviewer/owner disposition; no unchecked integration or release boxes closed.
