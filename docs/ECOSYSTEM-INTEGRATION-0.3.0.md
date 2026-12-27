# ForcePly Ecosystem Integration Guide — PgnVault `0.3.0` (ADR-001)

Bound by **ForcePly ADR-001** (`https://github.com/forceply/.github/blob/main/docs/adr/001-single-pgn-implementation.md`):
- **PgnVault** is the sole shared document-level PGN parser, streamer, validator, serializer, and PGN-backed `ChessDB` driver in native Rust ForcePly consumers.
- **GigaChess** owns chess rules, SAN/FEN/`moves2` primitives (no reverse dependency on PgnVault).
- **Physical format drivers** (CBVault, ScidVault, PlyByte) exclusively own their binary formats, storage engines, and native queries.
- **PgnVault** remains standalone and MIT-licensed (`#![forbid(unsafe_code)]`) with zero dependency on physical format drivers.

## Consumer Audit & Replacement Matrix

| Consumer | Audit Status | Duplicate PGN Paths to Retire (Post-`0.3.0` Publish) | Authoritative PgnVault `0.3.0` Replacement API |
|---|---|---|---|
| **PlyByte** (`0.3.0`) | Audited (`36bd4641`) | `crates/plybyte-core/src/pgn.rs` (`read_pgn`, `write_pgn`) | `pgnvault_driver::{PgnInterchangeConfig, StarResultMapping, read_pgn_games, read_pgn_games_bytes, write_pgn_game}` + `ReplayConfig::interchange()` |
| **CBVault** (`0.8.0` / `0.9.1`) | Audited (`d8c98b13`) | Keep CBH/2CBH binary decode & native storage; use checked native tag writer | `pgnvault_core::{CheckedTagPolicy, ChessBaseTagWriter, NativePgnWriter, CanonicalMovetextEmitter}` (`try_push_*` with atomic rollback) |
| **ScidVault** (`0.3.0`) | Audited (zero PGN code) | None (already delegates SI4/SI5 binary codec to ScidVault) | `pgnvault_core` interchange helpers for external PGN import/export tooling |
| **BlindBase** | Audited (`src-tauri/src/`, `crates/blindbase-mcp/src/`) | `pgn.rs`, `pgn_split.rs`, `pgn_edit.rs`, `pgn_tree_core.rs`, `pgn_splice_core.rs`, `repertoire_pgn_{import,export}_core.rs` | `pgnvault::{split_game_ranges, ReplayConfig::interchange(), driver::{PgnDatabase, read_pgn_games, write_pgn_game, DiskIndexedPgnDatabase}}` |

## Downstream Integration Example (PlyByte / BlindBase)

```rust
use chessdb::record::Cancel;
use pgnvault_core::{CanonicalWriterConfig, NullMovePolicy};
use pgnvault_driver::{PgnInterchangeConfig, read_pgn_games, write_pgn_game};

let cfg = PgnInterchangeConfig::strict_canonical_interchange();
let cancel = Cancel::default();
let mut games = Vec::new();
read_pgn_games(reader, &cfg, &cancel, |g| {
    games.push(g);
    Ok(())
})?;

let mut out = Vec::new();
for g in &games {
    write_pgn_game(g, &mut out, &CanonicalWriterConfig::default(), NullMovePolicy::AllowAnalysis, &cancel)?;
}
```
