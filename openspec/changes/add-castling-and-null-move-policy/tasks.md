## Implementation and Verification
- [x] Add `CastlingNotation`, `NullMovePolicy`, and `SanPolicy` to `pgnvault-core::policy` and `ReplayConfig` (strict defaults).
- [x] Implement policy-aware SAN parsing/replay in `pgnvault-core::san` over `gigachess =0.6.0` (`Move::NULL`, castling legality, suffix policy).
- [x] Wire `ReplayConfig::san_policy` into `pgnvault-core::{replay, writer}` and `pgnvault-driver::{record_map, serializer}`.
- [x] Add comprehensive unit and end-to-end regression tests covering strict defaults, tolerant castling (`0-0`/`0-0-0`/`o-o`/`o-o-o`, Chess960, `+`/`#`), null moves (`--`/`Z0`, EP clearance, in-check refusal, suffixed refusal, RAVs), and `PgnDatabase` durable commit/reopen round-trip.
- [x] Run `cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings`, and `cargo test --workspace`.
