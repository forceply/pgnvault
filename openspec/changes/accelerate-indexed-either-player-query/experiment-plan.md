# Separate opt-in correctness-first native experiment

Status: proposal only; no runtime implementation, benchmark or release. Preserve the docs-only primary proposal unchanged at a6714f9e1536a9c33ecbbc508a62d9a1f36ea500.

## Critical integrity constraint

In the pinned 0.4.1 driver, `load_indexed_record_from_entry` validates the record byte span and compares its freshly read PGN slice against the index-authenticated `pgn_slice_hash` before constructing a playable record. `verify_pinned_integrity` verifies stamps and content seals per session/query; source SHA-256 is verified at open. The full per-query content seal applies only up to 512 KiB; larger sources use sampled window seals and stamp/coarse-clock conditional checks. Thus a new early rejection must not silently remove detection of a corrupt rejected record which the baseline would otherwise load. Existing direct exact-atom prefilters do not grant blanket permission to change error observability on a previously unoptimized OR workflow.

## Sequential experiment lanes

- **A — exact baseline:** immutable published driver source, existing index, normal full load/parse path. Record raw bytes/slice checks, replay/materialization calls, timing and ordered membership/error receipts.
- **B — first experimental admission:** positive exact White/Black folded same-needle OR only, compiled once per query; proof of impossible membership for exact, authoritative record entries only. To preserve source bounds/hash checks, rejected entries still undergo the equivalent exact raw byte slice verification with a bounded reusable scratch buffer sized no higher than existing max-record budget, identical error class and diagnostic. Skip construction/replay only after proof; if record indexing cannot prove construction succeeds under identical configured dialect/duplicate/error policies, use unmodified load path. Read/verify counters must remain equal for entries otherwise loaded; construction/replay counters should decrease if the hypothesis is correct. Preserve baseline original control flow for sorted/position candidate/fallback and early page termination.
- **C — deferred, not enabled:** drop rejected-record raw I/O only if separate review proves existing immutable source contract and actual malformed/corrupt/mid-query mutation error behavior remain sufficiently equivalent without relaxing policy. No automatic admission or production use.

Use an internal **test-only opt-in** seam to choose A or B in the same source and graph, not a public query option, undocumented environment variable, permanent feature or default change. Keep baseline current release independent for downstream qualification. Do not expose opt-in to users or merge/publish from experiment-only results.

## Adversarial required controls

1. Exact source unchanged: rare/mid/common/absent players, both branches swapped, positive nested All; distinct needles or differing TextMatch modes, negative/ambiguous/nested unrelated composites stay on baseline. FNV collision seam must prove hash equality never becomes match truth; full folded text compare for needle equivalence.
2. Query carries position/material or other atom with independently observed errors; preserve prior error and cancellation behavior. Existing index and readback checks, invalid SAN, UTF-8 errors, duplicate tag policies, missing/unknown player, dialect, source spans and source ordering must agree, not merely hash or count.
3. Within a single read session with controlled temporary files: mutate a would-be rejected record outside a sampled source window, same-size and valid/invalid content; also mutate sidecar bytes, source stamp and candidate move span. Compare exact observed errors to baseline on small-full, sampled/coarse and larger sampled seals. Use existing allowed file-mutation test seams; never weaken guards, simulate production attacks, or alter real corpora.
4. Run matched A/B and A/A predeclared trials after correctness evidence, keep all raw timings and separate bytes touched, integrity checks, record construction/replay counters, memory and index preparation. Test authored100k plus real50k exact corpus receipts. B may improve parser cost but remain IO-bound; disclose null or modest result. No extrapolation to large databases and no stronger speed claim without independently qualified equal work.

Prototype implementation can proceed only on separate isolated worktree after owner approval and CPU allocation. Existing stable reader/writer packages and PlyBridge production candidate remain unchanged until separate qualification and decision.
