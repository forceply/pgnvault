## 1. Implementation and independent review

- [x] Inspect exact pinned existing Board and observer/probe source contracts.
- [x] Verify private projection wrapper, full checked state, special cases and public snapshot preservation.
- [ ] Run full existing driver correctness/MSRV/CI and strict change validation.

## 2. Controlled measurement

- [x] Run exact released 0.4.0 comparison x64/ARM on pinned 100k/1M and audit all outputs, raw timing, CPU/RSS and duplicate controls.
- [ ] Record acceptance or rejection, remaining limits and independent owner decision. No release actions.
