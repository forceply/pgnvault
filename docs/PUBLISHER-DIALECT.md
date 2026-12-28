# Publisher annotations and portable PGN fragments

PgnVault's default PGN grammar is unchanged. Choose the explicit `PublisherDialect` policy only for documents using a known publisher vocabulary. It is not error suppression or a heuristic for skipping malformed SAN.

## Exact admission

The standard catalog recognizes standalone `=` ($10), `∞` ($13), `+=`/`+/=`/`⩲` ($14), `=+`/`=/+`/`⩱` ($15), `+/-`/`±` ($16), `-/+`/`∓` ($17), `+-` ($18), and `-+` ($19). These correspond to numeric evaluation glyph meanings specified by the [PGN standard, section 10](https://www.saremba.de/chessgml/standards/pgn/pgn-complete.htm); see the original standard for the full NAG catalog.

The raw catalog consists of `-`, `-/`, `~`, `N`, `D`, `Z`, `,`, `:`, `⌓`, and `□`. Raw marks have no guessed numeric meaning: they are exact typed publisher comments, preserving text. A single trailing comma or colon on a recognized mark is admitted; raw source bytes and spans remain exact. Canonical output uses numeric NAGs or brace comments. An unattached NAG is rejected where the shared semantic representation requires a move. Existing PGN comments and numeric NAGs remain governed by the existing policies.

`PublisherDialect::with_words(&["quiet"])` enables a finite caller-selected vocabulary (at most 32 input words, each 3–32 lowercase ASCII letters excluding x). The vocabulary is sorted and deduplicated and cannot shadow SAN. Unknown tokens, including invalid moves such as `Qz9`, are never classified as annotations. There is no wildcard or arbitrary-prose switch. Recognized marks count toward per-comment and cumulative memory budgets (raw byte length plus conservative 64-byte event overhead), not move counts. Cancellation and branch attachment rules still apply.

## Shared APIs

`pgnvault-core` has `lex_record_with_dialect`, `visit_record_normalized_with_dialect`, `visit_pgn_bytes_with_dialect`, `visit_pgn_reader_with_dialect`, `replay_record_with_dialect`, and `replay_pgn_with_dialect`. Visitor implementations may override `publisher_annotation` for exact classification, raw text, and byte span; its default uses existing NAG/comment callbacks. `CanonicalWriter::format_record_bytes_with_dialect` uses the same policy and rejects unknown SAN rather than silently dropping damaged moves. Passthrough retains the original bytes. Tolerant replay can provide recovery diagnostics; inspect them before using results for authoritative queries.

For bare movetext, use `replay_movetext` or `replay_movetext_with_dialect`, passing the checked starting GigaChess `Board` and a `ReplayConfig`. They retain input-relative byte spans and do not splice synthetic headers into the input. The result marker can be omitted. Moves, NAGs, comments and nested RAVs use the same semantic replay.

With the driver feature, use `read_pgn_games_bytes_with_dialect` or `read_pgn_games_with_dialect` for full shared `chessdb::record::Game` trees. For a bare fragment use `read_movetext_game` or `read_movetext_game_with_dialect`. Castling alias admission can be selected independently using the `*_with_dialect_and_castling_notation` entry points. Set `PgnInterchangeConfig::require_termination` to false for incomplete documents; a valid header Result is then retained, not inferred from a missing token. A truly terminated `*` retains the configured star mapping. Strict result conflicts remain errors.

`write_pgn_movetext` emits a checked fragment using the same recursive writer as `write_pgn_game`, with explicit optional result emission, caller-selected writer options and null-move policy. It avoids a second writer or extraction from a synthetic PGN. Use full Game interchange for nested variations and comments before/after a move. Use `scan_partition` and the resulting record byte spans to locate source games. `record_layout` returns ordered original tag spans and the body start; source byte editing can splice unchanged ranges without canonicalizing the document. Byte spans are not character indices. Check diagnostics and use verified source snapshots for editing.

## Query admission and dependencies

`PgnDatabase::from_bytes_with_dialect` gives immutable resident admission; `DiskIndexedPgnDatabase::open_with_dialect`, `build_disk_index_with_dialect`, and `open_or_build_with_dialect` use an explicit policy fingerprint that binds the sorted vocabulary and the existing ReplayConfig. A mismatch rejects the disposable index rather than reinterpreting previous postings. Default fingerprints and source invariants are unchanged. Mutable durable workspaces remain default-policy-only. No unsupported automatic normalization is performed when ingesting an invalid move.

PgnVault remains independent of physical binary drivers. CBVault 0.9.1 and PlyByte 0.3.0 have exact older PgnVault core pins (0.2.0 and 0.3.2 respectively); each needs its own qualified upstream dependency update. Do not overwrite them with an application-local Cargo patch. Browser bindings have a separate build and qualification boundary.

This catalog and code are independently authored against the documented PGN grammar; synthetic regression fixtures exercise exact admission, legal replay, budgets, source preservation and interchange. No proprietary corpus or restricted implementation sources are included.
