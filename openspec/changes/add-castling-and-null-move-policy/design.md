## Design
1. **Strict-by-default opt-in policy (`pgnvault-core::policy`):**
   - `CastlingNotation::Strict` (default): accepts only Edwards 1994 `O-O` and `O-O-O`.
   - `CastlingNotation::Tolerant`: also accepts `0-0`, `0-0-0`, `o-o`, `o-o-o` (with optional `+`/`#` check/mate suffixes), resolving through the exact same standard and Chess960 castling legality and suffix checks.
   - `NullMovePolicy::Reject` (default): rejects `--` and `Z0` as `SanError::Malformed`.
   - `NullMovePolicy::AllowAnalysis`: accepts `--` and `Z0` (strictly without `+`/`#` suffixes), resolves to `gigachess::Move::NULL` (`0xffff`), validates legality via `Board::is_legal(Move::NULL)` / `Board::play(Move::NULL)` (rejecting passes while in check as `SanError::Illegal`), and updates turn, en-passant clearance, and halfmove/fullmove clocks identically to `gigachess =0.6.0`.
2. **Zero regression on strict fast paths:**
   - Existing `resolve_san_strict*` functions delegate with `SanPolicy::strict()`.
   - `ReplayConfig::default()` sets `san_policy: SanPolicy::strict()`, preserving 100% existing `0.2.0` behavior for callers that do not opt in.
3. **Canonical emission & driver durability (`pgnvault-core::writer`, `pgnvault-driver`):**
   - `CanonicalWriter` resolves moves using `replay_config.san_policy` and emits canonical `O-O`/`O-O-O` and `--` via `gigachess::san::move_to_san`.
   - `pgnvault-driver`'s `serializer::validate_line_recursive` rejects `Move::NULL` with `Error::Unsupported` when `san_policy.null_moves == NullMovePolicy::Reject`, and validates/emits/reopens `Move::NULL` identically when `AllowAnalysis` is selected.
