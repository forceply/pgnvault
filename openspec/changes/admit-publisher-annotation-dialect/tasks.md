## 1. Admission and API design
- [x] Inventory actual owned/borrowed/streaming/driver token paths and standard NAG definitions; record exact approved catalog and non-admitted symbols.
- [x] Design additive policy entry points preserving existing config literals and default semantics; document explicit bounded vocabulary and error semantics.
## 2. Shared implementation
- [x] Implement single policy classifier with exact raw spans and annotation semantics; distinguish malformed moves from caller-admitted exact annotations.
- [x] Wire lexical, replay and streaming paths, including budgets, cancellation, branch attachment and split boundaries.
- [x] Wire shared Game conversion and canonical/passthrough output; preserve meaning and reject unrepresentable cases.
- [x] Wire resident/disk admission and policy fingerprint; preserve default sidecar compatibility or explicitly qualify any required migration.
## 3. Qualification
- [x] Run synthetic regression cases, split matrix, full owned/borrowed/stream/driver parity and roundtrip; preserve baseline default behavior.
- [ ] Run native correctness, benchmark guardrails, all platforms/MSRV and package consumer rehearsal. Record provenance and exact revision.
- [ ] Report owner release readiness; do not publish without authorization.
