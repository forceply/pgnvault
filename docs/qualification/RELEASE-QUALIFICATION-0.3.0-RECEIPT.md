# PgnVault `0.3.0` Release Qualification Receipt

- **Branch:** `feat/pgnvault-030-complete-interchange` (PR `#5`, from published `0.2.0` baseline `aa580b2ee5815a0398ab88852fe25b8f6eedc182`)
- **Binding Rule:** ForcePly ADR-001 (`001-single-pgn-implementation.md`)
- **Status:** **READY FOR FINAL INDEPENDENT ACCEPTANCE & OWNER APPROVAL — NOT merged, NOT tagged, NOT published.**

## Independent Review Remediation History

### Round 1 Remediation (Post-`af75e67`)
1. **End-to-end sidecar payload integrity (`PVIDX002`):** Single ECO byte flip inside records section changed from silent `open_corrupt=Ok, corrupt_count=0` (`PVIDX001`) to fail-closed `open_corrupt=Some(Corrupt("sidecar payload SHA-256 mismatch"))` + atomic `open_or_build` recovery (`rebuilt_count=1`). Verified across 17 single-bit mutation offsets covering every file region, truncation/extension, `ConfigMismatch`, legacy `PVIDX001` (`UnsupportedVersion(1)`), and concurrent readers.
2. **Exact ChessDB three-valued query semantics:** `NOT(ECO="A00")` on missing `[ECO]` changed from `resident=0, disk_index=1` to exact match `resident=0, disk_index=0`, verified across a zero-sampling ~300-expression nested `NOT`/`ALL`/`ANY`/`Present`/`Missing`/position matrix and all 7 `Sort` orders.

### Round 2 Targeted Remediation (Post-`242b90a`)
1. **Authoritative ordered query error semantics under position pruning (`independent_position_and_undecodable_rating_order`):**
   - *Before (`242b90a`):* On `[WhiteElo "notanumber"]` + `1. d4 *`, `WhiteElo >= 2000 AND Exists(e4)` returned `resident=Err(Corrupt("metadata field"))`, `disk=Ok(0)` under both `max_position_plies=0` and `20`.
   - *After:* Exact match across both `max_position_plies=0` and `20`:
     - `rating AND absent position`: `resident=Err(Corrupt("metadata field"))`, `disk=Err(Corrupt("metadata field"))`
     - `absent position AND rating`: `resident=Ok(0)`, `disk=Ok(0)`
   - *Fix:* Bound `non_exact_count: u64` into the 256-byte checksummed `PVIDX002` header (`bytes 184..192`), flagged undecodable `EcoCode` in `RecordIndexer` and `InMemoryMetadataIndex::has_undecodable_facts`, and unioned `FLAG_HAS_NON_EXACT` records into `exact_position_candidates` and `opening_candidates` whenever `non_exact_count > 0` (zero scan cost when `non_exact_count == 0`). Extended parity tests cover `SearchCount`, `QueryPages`, `QueryWitnesses`, `OpeningStatistics`, `OpeningRows`, `OpeningCount`, and `PreparedOpeningExplorer`.
2. **Consistent stale-source invalidation after in-place mutation (`independent_same_size_source_mutation_metadata_query`):**
   - *Before (`242b90a`):* Changing `[ECO "A00"]` → `[ECO "B00"]` in place on the same inode with identical byte length left metadata-only `query_count` returning stale `Ok(1)` while `read_record` returned `Err`.
   - *After:* `old count=Err(Corrupt("disk sidecar index is stale for source PGN (indexed len=46, actual len=46)"))`, `record-error=true`, `actual count=0`.
   - *Immutable-source contract & fix:* Captured pinned OS `FileStamp` (`len`, `mtime`, and Unix `ctime`/`nlink`/`dev`/`ino` via `fstat`, zero path re-opens) plus bounded `SourceContentSeal` at `open()`, enforced before and after `Database::read`, `lookup_hot_tree`, `browse`, `read_record`, `page`, `record_witnesses`, `query_count`, `opening_statistics`, `opening_rows`, `prepare_opening`, and `prepared_opening_*`:
     - Sources `<= 512 KiB`: full FNV-1a fast hash before/after every operation (deterministically catches same-kernel-timer-tick same-size edits).
     - Sources `> 512 KiB`: pinned `FileStamp` (`nlink`-aware so Unix atomic path replacement stays isolated on the original inode) + 12 KiB head/mid/tail window probe + coarse-clock fallback (`<= 4 MiB` within 50 ms of `mtime`), plus per-record `.pgn` slice hashes on every record read.
     - Explicitly does **not** full-hash multi-hundred-MiB `.pgn` files on ordinary metadata-only queries; a same-inode, same-size interior write that preserves all available OS stamps outside the head/mid/tail windows on a sampled-only file may be detected only on record read or reopen. The immutable-source contract is mandatory.
   - *Coverage:* Extended tests verify same-size edits (small and `> 512 KiB` interior), extension, truncation, mid-session edits inside active `db.read` / `PreparedOpeningExplorer`, atomic path replacement isolation, and 4-thread concurrent readers.

## Phase A & B — Native Tag Fidelity & Shared PGN Interchange
- **CBVault checked tag smoke:** `SMOKE_CBVAULT_CHECKED_TAGS_OK` (checked escaping, atomic rollback on `\n`, fused movetext, zero ordinary hot-path allocations).
- **BlindBase smoke:** `SMOKE_BLINDBASE_INTERCHANGE_AND_INVALIDATION_OK` (`PgnDatabase::open_path`, passthrough byte equality, `DiskIndexedPgnDatabase::open_or_build`, and same-size source invalidation).
- **PlyByte 25K annotated-game equal-workload parity (`100%` exact `chessdb::record::Game` equality, 7 interleaved pairs, `--release`):**
  - Streaming read (`read_pgn_games`): `201.00 ms` vs `579.57 ms` (**2.88× faster**).
  - Byte-slice read (`read_pgn_games_bytes`): `188.19 ms` vs `579.57 ms` (**3.08× faster**).
  - Canonical write (`write_pgn_game`): `155.99 ms` vs `348.17 ms` (**2.23× faster**).

## Phase C — Final `PVIDX002` Measurements & Remediation Cost vs. `242b90a`
Measured on `aiserver` (x86-64, Rust `1.97.1` `--release`, `max_position_plies = 20`, 5% missing `[ECO]`, `100%` exact 3VL parity with resident `PgnDatabase`):

| Workload | 100K Disk (Warm / Cold) | 100K Mem | 1M Disk (Warm / Cold) | 1M Mem | 1M Delta / Cost vs `242b90a` |
|---|---:|---:|---:|---:|---|
| **Peak RSS (HWM)** | **`39.0 MiB`** | `242.8 MiB` | **`43.3 MiB`** | `2,395.5 MiB` | **55.3× less RAM** (`-1.1 MiB` vs `242b90a`) |
| **Build / Ingest** | `0.87 s` (`14.7 MiB` idx, `13.4 MiB` scratch, `2` runs) | `0.41 s` | `8.89 s` (`147.1 MiB` idx, `145.1 MiB` scratch, `13` runs) | `3.88 s` | `0.59×` PGN on disk (`+0.73 s` build noise) |
| **Verified `open()`** | `267.9 ms` (`+45.6 ms` vs `242b90a`) | — | `2,598.4 ms` (`+113.5 ms` vs `242b90a`) | — | Full payload SHA-256 + structural scan + source SHA-256 + bounded seal |
| **Selective exact position** (ply 16 Marshall, `1,000` hits @ 1M) | `2.38 ms` / `1.40 ms` | `84.45 ms` | **`18.24 ms` / `19.19 ms`** | `993.44 ms` | **54.5× faster** (`+6 ms` vs `242b90a`) |
| **Sorted combined page** (`ECO+Year+Elo`, `WhiteEloDesc`, `48,683` hits @ 1M) | `6.87 ms` / `4.99 ms` | `15.87 ms` | **`50.08 ms` / `42.68 ms`** | `180.60 ms` | **3.61× faster** (`+2 ms` warm / `-2 ms` cold) |
| **3VL `NOT(ECO=C65)` count** (`700,000` hits, `50,000` Unknown @ 1M) | `6.29 ms` / `5.17 ms` | `11.66 ms` | **`49.00 ms` / `39.82 ms`** | `116.14 ms` | **2.37× faster** (`~0 ms` cold delta) |
| **ECO exact count** (`250,000` hits @ 1M) | `3.93 ms` / `3.58 ms` | `6.76 ms` | **`40.83 ms` / `38.44 ms`** | `64.34 ms` | **1.58× faster** (`+2–4 ms` vs `242b90a`) |
| **Browse** (`Eligibility::Games`, page 25 + total) | `4.74 ms` / `4.74 ms` | `7.33 ms` | **`61.06 ms` / `47.43 ms`** | `68.31 ms` | **1.12× faster** (`+1 ms` cold delta) |
| **Combined predicate page** (`48,683` hits @ 1M) | `5.87 ms` / `5.78 ms` | `4.25 ms` | `64.06 ms` / `42.73 ms` | `42.75 ms` | Parity cold; bounded RAM |
| **Folded player exact count** (`White="w_42"`, `1,003` hits @ 1M) | `5.28 ms` / `6.79 ms` | `0.05 ms` | `57.12 ms` / `51.42 ms` | `0.51 ms` | Tradeoff for `43.3 MiB` RSS |
| **Hot opening tree lookup** (`e4`) | `0.01 ms` / `0.01 ms` | — | **`0.02 ms` / `0.02 ms`** | — | `+0.01 ms` for before/after `FileStamp` + 12 KiB window probe |

- **10M Scale Boundary:** 10M bounded `pgnvault-core` streaming (`7.64 GB`, `2.5–3.7 MiB` overhead) is explicitly separate from **10M `PVIDX002` disk-index qualification**, which remains deferred to a subsequent milestone on a host with `>= 10 GiB` free disk headroom.

## Independent Review Remediation (Post-`242b90a` — `lex.rs` Progress & Delimiters)
- **Defect 3 — Zero-advance loops, RAV termination tokens, stray delimiters & cancellation (`pgnvault-core`):**
  - *Before (`242b90a`):* `malformed_delimiter_never_emits_empty_san_or_burns_move_budget` hit zero-advance / empty-SAN / budget-burn behavior on `*` inside RAVs and stray `]`, `}`, `"`.
  - *After:* Added `DiagnosticKind::UnexpectedDelimiter`, explicitly handled termination markers inside RAVs (advancing without emitting `Result`/`San` or consuming move budget), rejected or recorded stray `]`, `}`, `"` with strict/tolerant parity across `lex_record`, `visit_record_normalized`, and `stream_visit.rs`, added `CancelToken` checks and `UnclosedVariation` at end-of-record, and integrated `independent_lex_progress.rs` (4/4 passing; 119/119 workspace tests passing).


### Final independent stamp-transitions remediation (after 2b1b1470)

A 658,000-byte generated PGN with one A00 interior record (offset 164518),
followed by hard-link creation, same-length write through that link and restored
mtime, previously returned stale count 1; direct-record integrity failed and
fresh count was 0. The initial fix treated every Unix link-count difference
as permission to ignore change time. Final implementation requires exact
stamps for ordinary queries; only a decrease in links is eligible for one-time
complete original-descriptor SHA-256 revalidation and shared stamp rebasing
under a lock. Increased links or other unexplained transitions fail closed.
Both source and sidecar transitions are verified; no path reopen. On
non-Unix platforms without an exposed change-time witness, sources <=4 MiB
always compare the full fast content seal. Unix retains the existing bounded
coarse-clock fallback. Existing 1M workloads do not perform added full
hashes on unchanged large files. Added regressions cover the original
658 KB case, atomic replacement with write before and after rebaseline
(including cloned handles), and timestamp-preserving writes without link
changes. The sampled-only limitation and immutable source contract still
apply; no arbitrary concurrent writer or adversarial timestamp guarantee is
claimed.

The earlier 2b1b1470 hosted results below remain historical evidence. The final
release must use fresh same-commit CI, paired benchmarks and non-publishing
package rehearsal for the remediated revision; no comparison result is
silently transferred.


## Final release candidate and owner timing disposition — 2026-12-28

The released source is `a786749627c198a305ad579e314a74118ea02e58`.
All three previous archive digests were superseded by the same-commit release rehearsal
52246002161; exact final archive SHA-256 values:

- pgnvault-core: `8323022809ff23384a57f4171269a7ac4822d3fbbfa35068e4151606610dd03f`
- pgnvault-driver: `aaba9bdff1f6bb959e8bb8908a179b907623c9ded87270ba96e6538fe7006be4`
- pgnvault: `9a0190daba66a127653ad71803a4bdebf6ffec7bc552729b8d3f24d0fb22713a`

Exact source: 122 local workspace tests, strict Clippy/OpenSpec, PR CI 52246007569,
rehearsal 52246002161 and paired benchmark 52245998707 all successful. Initial paired
matrix 45/48; both 1M oracle reparses have zero errors and matching semantic digests.
Targeted 100K reruns: x86-64 artifact 18030187660 (10/12), ARM64 artifact 18030792562 (12/12).
Two x86-64 compact Board96 timing guardrails exceed 5%: single-thread p95 +10.54%,
median +6.29%; parallel p95 +7.41%, median +3.31%. The owner explicitly accepted these
disclosed timing exceptions on 2026-12-28. The previous and final core parser trees are
identical; the final change corrected pinned-file invalidation. No correctness, memory,
or unsupported-scale waiver is implied. Raw initial and retry artifacts remain attached to run 52245998707.

Publication: tag-triggered run 52250725683 stopped before publishing because the selected PR rehearsal packaged the synthetic merge commit (its API head SHA matched the candidate, but its artifact revision did not). The explicit direct-ref rehearsal dispatch 52250939887 completed successfully on the unchanged release tag. Independent registry index and archive download confirmed the three exact digests above and each archive's .cargo_vcs_info.json revision. GitHub Release SHA256SUMS matches all three.
