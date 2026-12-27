# PgnVault `0.3.0` Release Qualification Receipt

- **Branch:** `feat/pgnvault-030-complete-interchange` (from `0.2.0` baseline `aa580b2ee5815a0398ab88852fe25b8f6eedc182`)
- **Binding Rule:** ForcePly ADR-001 (`https://github.com/forceply/.github/blob/main/docs/adr/001-single-pgn-implementation.md`)
- **Status:** **READY FOR INDEPENDENT REVIEW & OWNER APPROVAL — NOT merged, NOT tagged, NOT published.**

## Phase A — Native Tag Fidelity (`harden-native-pgn-tag-fidelity`)
- Added `CheckedTagPolicy::{StrictCanonical, ChessBaseChecked}` and `NativeEmissionError::InvalidTag`.
- Added `try_push_raw_tag`, `try_push_ascii_tag`, `try_push_escaped_tag`, `try_push_player_tag`, `try_push_tag_checked`, and `try_push_tag_bytes_checked` with atomic rollback and zero hot-path heap allocations.
- Preserved untouched byte-exact `PassthroughWriter` and existing CBVault compatibility.

## Phase B — Shared PGN Interchange (`complete-shared-pgn-interchange-contract`)
- `u16` NAGs (`NagPolicy::{StandardU8, ExtendedU16}`), rejecting `$65536+` with `DiagnosticKind::NagOverflow` (no truncation).
- Analysis null moves (`NullMovePolicy::{Reject, AllowAnalysis}`, `--` / `Z0` over `gigachess::Move::NULL`, rejecting null moves in check).
- Branch-local move-indicator validation (`MoveIndicatorPolicy::{Ignore, StrictBranchLocal}`, `DiagnosticKind::InvalidMoveIndicator`).
- `PgnVisitor::{wants_move_numbers, move_number}`, `AttachmentPoint::BeforeMove`, and `pgnvault_driver::interchange` (`read_pgn_games`, `read_pgn_games_bytes`, `write_pgn_game`).
- Equal-workload PlyByte parity (`100%` exact `Game` equality): **2.79×** faster streaming read (`34.18 ms` vs `95.46 ms`) and **2.30×** faster write (`25.80 ms` vs `59.31 ms`) on 5K annotated games; **2.84×** read / **2.37×** write on 25K annotated games.

## Phase C — Disk-Backed Sidecar Index (`qualify-disk-backed-pgn-query-scale`, `PVIDX001`)
- Disposable, rebuildable sidecar over original immutable `.pgn` (MIT-inspired Bragd `0.3.1` 4,096-entry delta-varint blocks + Coxswain `5e945ab` external k-way merge), bound via exact length + full streaming SHA-256.
- Exact parity with `PgnDatabase` across metadata, exact/deep positions, custom FEN, combined predicates, annotations/`$300` NAGs, witnesses, opening explorer, and fail-closed invalidation.
- **Measured 100K & 1M scale results (`aiserver` x86-64, `max_position_plies = 12`):**
  - 100K (`24.7 MiB` PGN): sidecar `10.7 MiB`, build `0.52 s` (`scratch 6.1 MiB`), open `145.3 ms`, peak RSS `242.4 MiB`.
  - 1M (`247.3 MiB` PGN): sidecar `106.9 MiB`, build `5.70 s` (`8` runs, `scratch 106.9 MiB`), open `1,464.3 ms`, peak RSS `2,395.7 MiB`.
  - **Honest limitation:** Full `query_count` + `page` + `opening_statistics` over `DiskIndexedPgnDatabase` (`3,063 ms` at 100K, `30,888 ms` at 1M) is currently **slower** than in-memory `PgnDatabase` (`110 ms` at 100K, `1,113 ms` at 1M) because `DiskIndexedPgnSession` currently re-reads and re-parses individual `.pgn` slices per candidate via `load_indexed_record_from_entry` on every query. A future 0.4.0 optimization should batch/cache hot metadata/move-word slices or use precomputed hot-tree fast paths for `opening_statistics`/`opening_count`.
  - **10M scale note:** Full 10M sidecar build/query was not executed on `aiserver` due to the 9.6 GiB root disk headroom limit (10M synthetic PGN + sidecar + merge scratch exceeds available disk); 10M bounded streaming remains qualified in `pgnvault-core`.
