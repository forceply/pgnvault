# Eliminate duplicate checked PGN export admission

The shared logical writer checks each move with GigaChess 0.6.0 `Board::is_legal` and then repeats checked admission in `Board::play`. Remove the redundant successful-path check in the owning PgnVault driver, not downstream exporters. Preserve the old diagnostic precedence and the complete post-move state, SAN, variations, cancellation and output atomicity. No dependencies, public APIs, release or engine semantics change.
