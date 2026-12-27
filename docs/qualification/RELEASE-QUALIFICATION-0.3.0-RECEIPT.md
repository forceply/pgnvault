# PgnVault `0.3.0` Release Qualification Receipt

- **Branch:** `feat/pgnvault-030-complete-interchange` (from `0.2.0` baseline `aa580b2ee5815a0398ab88852fe25b8f6eedc182`)
- **Binding Rule:** ForcePly ADR-001 (`https://github.com/forceply/.github/blob/main/docs/adr/001-single-pgn-implementation.md`)
- **Status:** **READY FOR INDEPENDENT REVIEW & OWNER APPROVAL — NOT merged, NOT tagged, NOT published.**

## Phase A — Native Tag Fidelity (`harden-native-pgn-tag-fidelity`)
- Added `CheckedTagPolicy::{StrictCanonical, ChessBaseChecked}` and `NativeEmissionError::InvalidTag`.
- Added `try_push_raw_tag`, `try_push_ascii_tag`, `try_push_escaped_tag`, `try_push_player_tag`, `try_push_tag_checked`, and `try_push_tag_bytes_checked` with atomic rollback and zero hot-path heap allocations (`native_writer_zero_alloc` verified).
- Preserved untouched byte-exact `PassthroughWriter` and existing CBVault compatibility.

## Phase B — Shared PGN Interchange (`complete-shared-pgn-interchange-contract`)
- `u16` NAGs (`NagPolicy::{StandardU8, ExtendedU16}`), rejecting `$65536+` with `DiagnosticKind::NagOverflow` (no truncation).
- Analysis null moves (`NullMovePolicy::{Reject, AllowAnalysis}`, `--` / `Z0` over `gigachess::Move::NULL`, rejecting null moves in check).
- Branch-local move-indicator validation (`MoveIndicatorPolicy::{Ignore, StrictBranchLocal}`, `DiagnosticKind::InvalidMoveIndicator`).
- `PgnVisitor::{wants_move_numbers, move_number}`, `AttachmentPoint::BeforeMove`, and `pgnvault_driver::interchange` (`read_pgn_games`, `read_pgn_games_bytes`, `write_pgn_game`).
- Equal-workload PlyByte parity (`100%` exact `chessdb::record::Game` equality):
  - **5K annotated games** (`1.83 MiB`, 15 interleaved pairs): streaming read `34.18 ms` vs `95.46 ms` (**2.79×** faster); resident read `30.92 ms` (**3.09×**); write `25.80 ms` vs `59.31 ms` (**2.30×**).
  - **25K annotated games** (`9.19 MiB`, 7 interleaved pairs): streaming read `172.79 ms` vs `490.93 ms` (**2.84×**); resident read `155.97 ms` (**3.15×**); write `121.26 ms` vs `287.55 ms` (**2.37×**).

## Phase C — Disk-Backed Sidecar Index (`qualify-disk-backed-pgn-query-scale`, `PVIDX001`)
- Disposable, rebuildable sidecar over original immutable `.pgn` (MIT-inspired Bragd `0.3.1` 4,096-entry delta-varint posting blocks + 16-byte block directory + 48-byte hot opening tree + Coxswain `5e945ab` external k-way merge), bound via exact length + full streaming SHA-256.
- Zero-`.pgn`-I/O exact entry evaluation (`DiskEntryView`, `eval_entry_exact`, `FLAG_ECO_EXACT`/`FLAG_ELO_EXACT`/`FLAG_RESULT_EXACT`/`FLAG_DATE_EXACT`) for browse, exact metadata counts/pages, and sorted pagination; `custom_start_count` in header enables exact `window_covered` position pruning without scanning standard-start games; `InMemoryMetadataIndex` folded `TextMatch::Exact` keys aligned with `chessdb::text::fold_into`.
- **Measured paired results (`aiserver` x86-64, `--release`, `max_position_plies = 20`, 100% exact parity with `PgnDatabase`):**

| Workload | 100K Disk (Warm) | 100K Mem | 1M Disk (Warm / Cold) | 1M Mem | 1M Delta |
|---|---:|---:|---:|---:|---:|
| **Peak RSS (HWM)** | `39.9 MiB` | `242.7 MiB` | **`42.1 MiB`** | `2,397.8 MiB` | **56.9× less RAM** |
| **Build / Ingest** | `0.67 s` (`13.2 MiB` idx) | `0.38 s` | `6.82 s` (`131.8 MiB` idx, `129.8 MiB` scratch, `13` runs) | `3.63 s` | `0.53×` PGN size |
| **Verified SHA-256 Open** | `152.9 ms` | — | `1,504.7 ms` | — | Streaming SHA-256 |
| **Selective exact position** (ply 16 Marshall, `1,000` hits @ 1M) | `1.11 ms` | `88.17 ms` | **`10.66 ms` / `11.54 ms`** | `878.37 ms` | **82.4× faster** |
| **Sorted combined page** (`ECO+Year+Elo`, `WhiteEloDesc`, `48,683` hits @ 1M) | `4.15 ms` | `15.64 ms` | **`41.01 ms` / `40.96 ms`** | `155.87 ms` | **3.80× faster** |
| **Browse** (`Eligibility::Games`, page 25 + total) | `2.66 ms` | `7.05 ms` | **`26.40 ms` / `26.08 ms`** | `63.60 ms` | **2.41× faster** |
| **ECO exact count** (`250,000` hits @ 1M) | `4.09 ms` | `7.06 ms` | **`40.93 ms` / `40.89 ms`** | `72.91 ms` | **1.78× faster** |
| **Combined predicate page** (`48,683` hits @ 1M) | `4.13 ms` | `4.23 ms` | **`41.31 ms` / `40.95 ms`** | `46.60 ms` | **1.13× faster** |
| **Folded player exact count** (`White="w_42"`, `1,003` hits @ 1M) | `7.57 ms` | `0.06 ms` | `61.93 ms` / `66.25 ms` | `0.50 ms` | Trade-off for `42 MiB` RSS |
| **Hot opening tree lookup** (`e4`) | `0.04 ms` | — | **`0.04 ms` / `0.04 ms`** | — | Direct binary search |

- **Disclosed remaining limitations:**
  1. Unindexed text queries (e.g., folded player exact count at `61.93 ms` vs `0.50 ms` in-memory) and dense `opening_statistics` scans that verify per-candidate `.pgn` slices trade query latency for `42.1 MiB` bounded RSS (`56.9×` RAM savings).
  2. Full 10M sidecar build/query was not executed on `aiserver` due to the `8.7 GiB` root disk headroom limit (10M synthetic PGN + sidecar + merge scratch exceeds available disk); 10M bounded streaming remains independently qualified in `pgnvault-core`.
