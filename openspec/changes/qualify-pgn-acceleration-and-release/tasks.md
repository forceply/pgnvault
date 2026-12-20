## 1. Baseline and freeze the acceptance plan
- [ ] Reproduce replace/export, insert/movetext and reopen durability failures with independently authored tests; include line endings/BOM, accepted local fixes only after review, and relevant current CI.
- [ ] Map N01–N12 and all P0–P8/Q0–Q4 operations to implemented code, requirements, tests and explicit remaining work; inventory runtime traits/feature flags, variants and PGN representability.
- [ ] Review clean-room admission, second-review and external oracle receipts; close or obtain an explicit documented disposition. Freeze dependencies, comparator revisions, corpus checksums/licenses, primary claims, numerical bounds and experimental plan before benchmarking.

## 2. Correctness, import, edit and export
- [ ] Replace header-only exporter with complete shared serialization. Retain untouched bytes as specified, materialize changed records from the snapshot and propagate errors without fallback. Add insert/replace/delete/reinsert and all supported annotations, nested RAV, SetUp/FEN, metadata, whitespace and encoding round-trip tests in both export modes.
- [ ] Deliver file-backed atomic durable commits with recovery and persisted idempotency; cover restart, replay, invalid batch, collision/conflict, disk full, cancellation, concurrent readers/writers and crash faults at every state transition on supported filesystems. Measure write amplification.
- [ ] Deliver bounded reader ingest and writer streaming, production codec integrations, chunk/limit/backpressure tests and explicit partial-output semantics. Exercise gzip dynamic/fixed blocks and zstd compressed frames with independent fixtures.
- [ ] Finish all profile and ChessDB conformance gaps; check metadata bounds, positions, annotations/variations, pagination/witnesses, prepared explorer, cancellation and parity across index/snapshot modes after edits. Add grammar/property, fuzz, malformed-input and differential coverage; fix failures.

## 3. Performance and downstream qualification
- [ ] Establish paired baseline and exact reproducible all-feature candidate; qualify single-thread and parallel throughput, streaming and cold/warm memory, query/opening latency, passthrough/canonical export and durable write/recovery budgets. Report geometric summaries only alongside individual workloads and never average away losses.
- [ ] Optimize measured bottlenecks without broadening source access or reducing correctness. Repeat the frozen matrix on the exact release revision and attach independent review, raw evidence manifests and proposed claim wording.
- [ ] Establish separate receipts for untouched byte-exact passthrough, canonical semantic round-trip and CBVault ChessBase export worker parity. Use an independent comparison model and record the first semantic divergence.
- [ ] Test PgnVault sequential/OneShot/Preindexed parity with actual splits and forced fallback; separate cold index-inclusive results from warm reuse. Gate CBVault current vs PgnVault-backed ingestion on identical input, policy, persisted readback and rejections before comparing end-to-end wall time, CPU and peak RSS.
- [ ] Run CBVault PGN ingestion parity (including annotations and failure handling), BlindBase realistic accessible import/export workflow and PlyBridge interoperability round trip using admitted/synthetic fixtures. Record pinned versions and API gaps; no automatic migration.

## 4. Package and sign off
- [ ] Set owner-approved first-release version, intended publishable crates and internal version requirements; leave testkit private. Verify package contents, published-dependency graph, docs/examples, MSRV/platform/features, notices, registry name availability/ownership and consumer smoke from produced tarballs.
- [ ] Replace stale scaffold README/changelog; document supported input, capabilities/limits, durability and recovery, independent evidence and bounded claim. Prepare release notes, checksums and go/no-go record.
- [ ] Independent reviewer signs correctness, provenance, performance wording and artifact checks for the immutable candidate. Stop on unresolved loss, false durability, failed claim gate or packaging issue. Request explicit owner approval before tagging or publishing.

## 5. Export Profile Qualification
- [ ] Add an explicit canonical option without changing the CBVault default; verify the original-byte passthrough precondition and canonical determinism.
- [ ] Verify bounded ChessBase byte-parity claims using pinned references; compare both generated outputs to independent source evidence and exercise unexplained-symbol and unsupported-content diagnostics.
