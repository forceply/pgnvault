## Why
Downstream ForcePly consumers (including BlindBase's PGN convergence) require importing real-world PGN files containing numeric-zero or lowercase castling (`0-0`, `0-0-0`, `o-o`, `o-o-o`) and analysis null moves (`--`, `Z0`), while emitting canonical Edwards 1994 castling (`O-O`, `O-O-O`) and canonical `--` null moves. PgnVault 0.2.0 strictly rejects both forms as `SanError::Malformed`, forcing consumers to retain pre-normalization shims or parallel parsers.

## What Changes
- Add explicit, opt-in `CastlingNotation` (`Strict` default, `Tolerant`), `NullMovePolicy` (`Reject` default, `AllowAnalysis`), and `SanPolicy` types to `pgnvault-core::policy` and `ReplayConfig`.
- Add policy-aware SAN resolution functions (`resolve_san_with_policy`, `resolve_san_and_play_bytes`, `resolve_san_and_play_fast_bytes`) in `pgnvault-core::san` over `gigachess =0.6.0` (`Move::NULL`, `Board::play`, `Board::play_fast`, `Board::is_legal`), leaving strict Edwards 1994 defaults unchanged.
- Wire `ReplayConfig::san_policy` through `replay_record`, `CanonicalWriter`, and `pgnvault-driver` (`record_map`, `serializer`) so tolerant castling normalizes to standard `O-O`/`O-O-O` on write and legal analysis null moves round-trip losslessly when enabled while rejecting illegal in-check passes and suffixed null tokens (`--+`, `Z0#`).

## Impact
Additive API extension compatible with existing strict defaults. Enables downstream consumers to retire private castling normalizers and null-move PGN parser forks once published. Coordinates cleanly with `complete-shared-pgn-interchange-contract` without breaking existing `0.2.0` defaults or adding format-specific binary logic.
