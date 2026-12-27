## Design and admission
Pin bragd-gamefiles 0.3.1 archive SHA256 256ea08b7e927c9ae69e92c6e6e0c8d53334ae51406a472345833ee361fba243, public positions.rs and Coxswain merge 5e945abead043b3f4272360058cfef115774f797 as research leads only. Check license and file-level provenance before any reuse. Measure index build, cold/warm reads, memory and scratch/disk budget for sparse/dense postings. Validate content generation/source digest, stale or corrupted index, resource limit, cancellation, concurrent readers and writer-commit invalidation; fail safely or explicitly rebuild. A sidecar must be optional, never a writable alternate game source. Integrate through existing driver API. Compare indexed and no-index scan outcomes exactly, without changing canonical vs passthrough semantics.

## Acceptance
- All rows, ordering, counts, pagination, witnesses, annotations and explorer results match the authoritative scan.
- At 1M and 10M report peak total RSS, scratch, build time, query latency and cold/warm disk I/O; 10M streaming must not be conflated with query readiness.
- Stale, missing or invalid index is detected with no false negatives or silent fallback; preserve source bytes and atomic writes.
