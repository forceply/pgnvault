# PgnVault `0.3.0` Release Qualification Receipt

- **Branch:** `feat/pgnvault-030-complete-interchange` (from published `0.2.0` baseline `aa580b2ee5815a0398ab88852fe25b8f6eedc182`)
- **Binding Rule:** ForcePly ADR-001 (`001-single-pgn-implementation.md`)
- **Status:** **READY FOR FINAL INDEPENDENT ACCEPTANCE & OWNER APPROVAL — NOT merged, NOT tagged, NOT published.**

## Independent Review Remediation (Post-`af75e67`)

Both critical correctness defects identified during independent review of `af75e67cd7390ea328edc279584fc8bae762879f` were reproduced before the fix and verified closed after remediation:

1. **Defect 1 — End-to-end sidecar integrity, invalidation & immutable pinned snapshots (`PVIDX002`):**
   - *Before (`af75e67`, `PVIDX001`):* Flipping the single ECO byte at `records_offset + 29` (`'A' -> 'B'`) on a 1-record `[ECO "A00"]` PGN produced `clean_count=1, open_corrupt=Ok, corrupt_count=0`.
   - *After (`PVIDX002`):* `clean_count=1, open_corrupt=Some(Corrupt("sidecar payload SHA-256 mismatch")), open_or_build_rebuilt=true, rebuilt_count=1`.
   - *Design:* Upgraded disposable sidecar to `PVIDX002` (256-byte SHA-256-authenticated header, 80-byte record stride with per-record `.pgn` slice seal, 16-byte authenticated posting block headers, full streaming SHA-256 over `[HEADER_LEN..EOF]`, `ReplayConfig` fingerprint binding, full structural/bounds/allocation validation at `open()`, pinned `Arc<File>` handles using lock-free positional I/O (`#![forbid(unsafe_code)]`), and `< 65 KiB` in-memory per-chunk/block tamper seals at 1M games). Legacy `PVIDX001` returns `DiskIndexError::UnsupportedVersion(1)` and atomically rebuilds under `open_or_build`.
   - *Adversarial coverage:* Single-bit mutations across 17 offsets covering every region (header, records, postings, block directory, hot opening tree, footer), truncated/extended files, `ConfigMismatch`, allocation budget bounds, post-open atomic replacement of `.pgn` + `.pvidx` (validated handle stays pinned on immutable original snapshot), post-open in-place `.pvidx`/`.pgn` mutation & truncation, 4-thread concurrent readers, and build cancellation.

2. **Defect 2 — Exact ChessDB three-valued query semantics (`Yes`/`No`/`Unknown`):**
   - *Before (`af75e67`):* On a 1-record PGN missing `[ECO]`, `NOT(ECO="A00")` returned `resident_PgnDatabase=0, disk_index=1`.
   - *After:* `resident_PgnDatabase=0, disk_index=0 (EXACT_MATCH=true)`.
   - *Design:* Replaced `eval_entry_exact -> Option<bool>` with pre-compiled zero-allocation `CompiledEntryExpr::eval -> Option<Truth>` and `CompiledPrefilter`, preserving `Truth::{Yes, No, Unknown}` under `NOT`, `ALL`, `ANY`, `Present`, and `Missing` with left-to-right error-safe short-circuiting. Missing facts evaluate to `Some(Truth::Unknown)` (never `No`), unindexed or non-exact/undecodable records return `None` for authoritative `.pgn` verification, and resident `InMemoryMetadataIndex` also bypasses pruning when `has_undecodable_facts` is true so `QueryError::Undecodable` propagates identically.
   - *Exhaustive coverage:* Zero-sampling matrix across 8 diverse records (present/missing/empty/`"?"`/long ECO, full/partial/invalid/missing dates, present/missing/undecodable ratings, present/missing results, players, analysis records), ~300 nested `NOT`/`ALL`/`ANY`/presence/position expressions across `Eligibility::Games` and `Eligibility::GamesAndAnalysis`, and all 7 `Sort` orders.

## Phase A — Native Tag Fidelity (`harden-native-pgn-tag-fidelity`)
- `CheckedTagPolicy::{StrictCanonical, ChessBaseChecked}`, `NativeEmissionError::InvalidTag`, and `try_push_*` / `try_push_tag_bytes_checked` with atomic rollback and zero ordinary hot-path allocations (`native_writer_zero_alloc` verified).
- Untouched byte-exact `PassthroughWriter` and CBVault compatibility preserved.

## Phase B — Shared PGN Interchange (`complete-shared-pgn-interchange-contract`)
- `u16` NAGs (`NagPolicy`), analysis null moves (`NullMovePolicy`), branch-local move indicators (`MoveIndicatorPolicy`), `PgnVisitor::move_number`, `AttachmentPoint::BeforeMove`, and `pgnvault_driver::interchange` (`read_pgn_games`, `read_pgn_games_bytes`, `write_pgn_game`).
- **Re-verified equal-workload PlyByte 25K parity (`100%` exact `chessdb::record::Game` equality, 7 interleaved pairs, `--release`):**
  - Streaming read (`read_pgn_games`): `170.65 ms` vs `490.71 ms` (**2.88× faster**).
  - Byte-slice read (`read_pgn_games_bytes`): `156.82 ms` vs `490.71 ms` (**3.13× faster**).
  - Canonical write (`write_pgn_game`): `124.05 ms` vs `287.30 ms` (**2.32× faster**).

## Phase C — Disk-Backed Sidecar Index (`qualify-disk-backed-pgn-query-scale`, `PVIDX002`)
- **Measured paired results (`aiserver` x86-64, `--release`, `max_position_plies = 20`, 5% missing ECO, 100% exact 3VL parity with resident `PgnDatabase`):**

| Workload | 100K Disk (Warm / Cold) | 100K Mem | 1M Disk (Warm / Cold) | 1M Mem | 1M Delta / Tradeoff |
|---|---:|---:|---:|---:|---|
| **Peak RSS (HWM)** | **`39.6 MiB`** | `242.8 MiB` | **`44.4 MiB`** | `2,395.9 MiB` | **54.0× less RAM** |
| **Build / Ingest** | `0.76 s` (`14.7 MiB` idx, `13.4 MiB` scratch, `2` runs) | `0.39 s` | `8.16 s` (`147.1 MiB` idx, `145.1 MiB` scratch, `13` runs) | `3.58 s` | `0.59×` PGN size on disk |
| **Verified `open()`** | `222.3 ms` (`+69.4 ms` vs `PVIDX001`) | — | `2,484.9 ms` (`+980.2 ms` vs `PVIDX001`) | — | Full payload SHA-256 + structural scan + source SHA-256 |
| **Selective exact position** (ply 16 Marshall, `1,000` hits @ 1M) | `1.23 ms` / `1.21 ms` | `83.15 ms` | **`12.26 ms` / `12.18 ms`** | `864.43 ms` | **70.5× faster** |
| **Sorted combined page** (`ECO+Year+Elo`, `WhiteEloDesc`, `48,683` hits @ 1M) | `4.32 ms` / `4.32 ms` | `16.10 ms` | **`48.08 ms` / `44.59 ms`** | `160.52 ms` | **3.34× faster** |
| **3VL `NOT(ECO=C65)` count** (`700,000` hits, `50,000` Unknown @ 1M) | `4.19 ms` / `3.92 ms` | `11.77 ms` | **`38.95 ms` / `39.99 ms`** | `121.10 ms` | **3.11× faster** |
| **ECO exact count** (`250,000` hits @ 1M) | `3.64 ms` / `3.62 ms` | `7.18 ms` | **`36.88 ms` / `36.01 ms`** | `64.21 ms` | **1.74× faster** |
| **Browse** (`Eligibility::Games`, page 25 + total) | `4.61 ms` / `4.61 ms` | `6.93 ms` | **`47.40 ms` / `46.35 ms`** | `66.82 ms` | **1.41× faster** |
| **Combined predicate page** (`48,683` hits @ 1M) | `4.31 ms` / `4.30 ms` | `4.45 ms` | **`45.22 ms` / `42.97 ms`** | `47.07 ms` | **1.04× faster** |
| **Folded player exact count** (`White="w_42"`, `1,003` hits @ 1M) | `4.39 ms` / `4.39 ms` | `0.06 ms` | `58.83 ms` / `44.44 ms` | `0.52 ms` | Tradeoff for `44.4 MiB` RSS |
| **Hot opening tree lookup** (`e4`) | `0.01 ms` / `0.01 ms` | — | **`0.01 ms` / `0.01 ms`** | — | Verified binary search over pinned handle |

- **Disclosed remaining scope & tradeoffs:**
  1. **End-to-end integrity open cost:** Full payload SHA-256 + structural validation + source SHA-256 adds `+69.4 ms` at 100K (`222.3 ms` total) and `+980.2 ms` at 1M (`2,484.9 ms` total) compared to unverified payload opens (`PVIDX001`), paid once per `open()` with O(1) pinned reads thereafter.
  2. **Unindexed text & dense explorer queries:** Folded player exact count (`58.83 ms` vs `0.52 ms` resident at 1M) and dense `opening_statistics` scans that verify per-candidate `.pgn` slices trade latency for `54.0×` RAM savings.
  3. **10M scale separation:** 10M bounded `pgnvault-core` streaming (`7.64 GB`, `2.5–3.7 MiB` overhead) is qualified independently from disk indexing. **10M `PVIDX002` disk-index qualification is deferred** to a subsequent milestone on a host with `>= 10 GiB` free disk headroom (not tested on `aiserver` due to `~8.7 GiB` root disk headroom).
