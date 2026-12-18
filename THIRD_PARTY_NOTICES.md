# Third-party notices

PgnVault is distributed under the MIT License (see [LICENSE](LICENSE)).

No third-party PGN parser source code is copied or translated into this workspace.

## Direct permissive dependencies

### `gigachess` (`=0.6.0`, MIT)
- Crates.io package: `gigachess =0.6.0`
- Crates.io archive SHA-256: `3b09ff077ebd66cddb3a28e73fc522fce514b41f7322c371d50dd74d60deca77`
- Embedded VCS revision: `a3059a2fa81316e9c7fec5fb15c30c68adf66e0c`
- Notice chain: `gigachess` credits UltraChess move-sink, pin-generation, SAN rendering/disambiguation, and related board/FEN techniques. The upstream MIT license and copyright notice are preserved verbatim at [licenses/UltraChess-MIT.txt](licenses/UltraChess-MIT.txt) (verified license revision `ddc2e95cbf9c401ef9e25534b00481a82fda0448`, SHA-256 `7aedfdade81c50cfbcefc1a08dd3e8c218d791d05871d13fa0c18b3e695f8a8f`).

### `chessdb`, `chessdb-exec`, and `chessdb-conformance` (`=0.5.0`, MIT; driver / test-only)
- Crates.io workspace revision: `2a74b52f05875c183d76fad8fdcc6e0647fd59b0`
- Crates.io archive SHA-256s:
  - `chessdb =0.5.0`: `24e2f57de6b29ffaa7cb43b5bca9afb8718a28c8cc5dbad07f354d1e3bb84682`
  - `chessdb-exec =0.5.0`: `7fd47a9470be60814ac747e17b1b5e9159c1db768ea7efa244cede871b01855a`
  - `chessdb-conformance =0.5.0` (dev/test-only): `1ef69a871808918c4cbe0e649ad4010666a0bbf509579be7f9f5565f4b48362c`
- Notice chain: The upstream `chessdb` `NOTICE` attribution chain is preserved verbatim at [licenses/ChessDB-NOTICE.txt](licenses/ChessDB-NOTICE.txt) (SHA-256 `15d2a5c39c4158c1c602cba67e18f382831ae896473f2364c9054f9f6689fd31`).
- Isolation: `pgnvault-core` has zero dependency on `chessdb*` or `cbvault*`; `pgnvault-driver` has zero dependency on `cbvault*`.
