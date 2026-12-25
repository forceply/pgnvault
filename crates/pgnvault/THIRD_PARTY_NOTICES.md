# Third-party notices

PgnVault is distributed under the MIT License (see [LICENSE](LICENSE)).

No third-party PGN parser source code is copied or translated into this workspace.
The ChessBase-compatible native PGN formatting modules (`crates/pgnvault-core/src/native_writer.rs`
and `crates/pgnvault-core/src/chessbase_comments.rs`) selectively adapt MIT-licensed
PGN formatting rules and helpers from CBVault `0.7.0` and its MIT-era `oschess-cb-bridge`
ancestor, with complete attribution preserved below.

## Selectively adapted MIT source (native ChessBase-compatible PGN formatter)

### `cbvault` (`0.7.0`, MIT)
- Repository: `https://github.com/itshak/cbvault`
- Immutable commit: `39bddee01a6045bf4784da4d42662327d44fe536` (tag `v0.7.0`)
- Adapted paths: `crates/cbvault/src/pgn/mod.rs` (tag escaping, player initials, round/move numbering, move-tree emission structure), `crates/cbvault/src/pgn/comments.rs` (comment part spacing, language ordering, CP1252-to-PUA export mapping, `[%csl]`/`[%cal]`/`[%mdl]`/`[%eval]`/`[%emt]`/`[%evp]`/`[%tqu]` formatting)
- Modifications: decoupled completely from CBH/2CBH binary decoding, `cbvault-format`, `cbvault-chess`, and `chessdb`; redesigned around a standalone reusable `NativePgnWriter`, single-pass O(1) `NativeAnnotationArena`, fused direct mainline emission with zero-replay branch pivot, and explicit resource budgets.
- License notice preserved at [licenses/CBVault-MIT.txt](licenses/CBVault-MIT.txt).

### `oschess-cb-bridge` (`v1.0.0` / `v1.0.3`, MIT-era ancestor of CBVault)
- Repository: `https://github.com/asavis/oschess-cb-bridge`
- Immutable MIT-era commits:
  - `ca9e8f8e4389edd6430f02a14b33ff53552bcadc` (tag `v1.0.0`, 2026-09-27)
  - `bffebfc498d52b4e4631aed32b2f8e8194d125ff` (tag `v1.0.3`, 2026-09-28)
- License boundary: only MIT-licensed upstream commits prior to its later AGPL-3.0 relicensing are in the attribution lineage. No post-MIT/AGPL source is copied, read, linked, or redistributed.
- License notice preserved at [licenses/oschess-cb-bridge-MIT.txt](licenses/oschess-cb-bridge-MIT.txt).

## Direct permissive dependencies

### `gigachess` (`=0.6.0`, MIT)
- Crates.io package: `gigachess =0.6.0`
- Crates.io archive SHA-256: `3b09ff077ebd66cddb3a28e73fc522fce514b41f7322c371d50dd74d60deca77`
- Embedded VCS revision: `a3059a2fa81316e9c7fec5fb15c30c68adf66e0c`
- Notice chain: `gigachess` credits UltraChess move-sink, pin-generation, SAN rendering/disambiguation, and related board/FEN techniques. The upstream MIT license and copyright notice are preserved verbatim at [licenses/UltraChess-MIT.txt](licenses/UltraChess-MIT.txt) (verified license revision `ddc2e95cbf9c401ef9e25534b00481a82fda0448`, SHA-256 `7aedfdade81c50cfbcefc1a08dd3e8c218d791d05871d13fa0c18b3e695f8a8f`).

### `flate2` (`1.1.11`, MIT OR Apache-2.0; pure-Rust `rust_backend`)
- Crates.io package: `flate2 = "1.1.11"` (`default-features = false, features = ["rust_backend"]`)
- Crates.io archive SHA-256: `626d4928326b646e70f65ed36fc7cf9f206bdb68a0019ee7c6b4709da4e084c4`
- Transitive pure-Rust crates:
  - `miniz_oxide 0.9.1` (`MIT OR Zlib OR Apache-2.0`, archive SHA-256 `b63fbc4a50860e98e7b2aa7804ded1db5cbc3aff9193adaff57a6931bf7c4b4c`)
  - `crc32fast 1.5.6` (`MIT OR Apache-2.0`, archive SHA-256 `fd9ae8fcb3ea71b0b26338b4ffb13006bb175de8fd07921089a906ce7e5e6945`)
  - `adler2 2.0.1` (`0BSD OR MIT OR Apache-2.0`), `simd-adler32 0.3.10` (`MIT`), `cfg-if 1.0.5` (`MIT OR Apache-2.0`)
- Usage: RFC 1952 gzip / DEFLATE streaming decompression (stored, fixed, dynamic blocks, multi-member streams, CRC32 + ISIZE verification) in `pgnvault-core`.

### `ruzstd` (`0.9.1`, MIT; pure-Rust `std` + `hash`)
- Crates.io package: `ruzstd = "0.9.1"` (`default-features = false, features = ["std", "hash"]`)
- Crates.io archive SHA-256: `69e4ce4a039f42bf25920b95667e4d789e98749ab11bbb8d2c2936f788421bb5`
- Transitive pure-Rust crate:
  - `twox-hash 2.1.5` (`MIT`, archive SHA-256 `86a801b3cea342a06d468c8710662aa29e5e05e4f5c0d62f00bbb7f2ad7941c2`)
- Usage: RFC 8878 Zstandard streaming decompression (raw, RLE, compressed blocks, multi-frame & skippable frames, window size caps, xxHash64 checksum verification) in `pgnvault-core`.

### `chessdb`, `chessdb-exec`, and `chessdb-conformance` (`=0.5.0`, MIT; driver / test-only)
- Crates.io workspace revision: `2a74b52f05875c183d76fad8fdcc6e0647fd59b0`
- Crates.io archive SHA-256s:
  - `chessdb =0.5.0`: `24e2f57de6b29ffaa7cb43b5bca9afb8718a28c8cc5dbad07f354d1e3bb84682`
  - `chessdb-exec =0.5.0`: `7fd47a9470be60814ac747e17b1b5e9159c1db768ea7efa244cede871b01855a`
  - `chessdb-conformance =0.5.0` (dev/test-only): `1ef69a871808918c4cbe0e649ad4010666a0bbf509579be7f9f5565f4b48362c`
- Notice chain: The upstream `chessdb` `NOTICE` attribution chain is preserved verbatim at [licenses/ChessDB-NOTICE.txt](licenses/ChessDB-NOTICE.txt) (SHA-256 `15d2a5c39c4158c1c602cba67e18f382831ae896473f2364c9054f9f6689fd31`).
- Isolation: `pgnvault-core` has zero dependency on `chessdb*` or `cbvault*`; `pgnvault-driver` has zero dependency on `cbvault*`.
