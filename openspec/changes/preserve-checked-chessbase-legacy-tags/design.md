## Independently reproduced compatibility gap

Exact published `pgnvault-core =0.4.0` archive checksum `6f4ff0814d06919a9f4f06d92788814ced55e373c34490f62b793e91d9bfca81`. Use the public APIs `ChessBaseTagWriter::push_escaped_tag`, `try_push_escaped_tag(..., CheckedTagPolicy::ChessBaseChecked)`, and `extract_record_tags(..., ParseOptions::default())`. Direct external consumer results:

| Source value (Rust syntax) | Existing legacy writer | Existing checked writer |
|---|---|---|
| `r"Staunton\Owen"` | single interior slash; strict parse succeeds, exact source value, zero diagnostics | doubles slash; same decoded value, different valid legacy bytes |
| `r"Terminal\"` | closing quote swallowed; `UnclosedTag` | doubles terminal slash; exact value |
| `"line\n[Result \"0-1\"]"` | invalid multi-line tag (`UnclosedTag`) | `InvalidTag`, no bytes appended |
| `"A\0B"` | `NulByte` | `InvalidTag`, no bytes appended |
| `r"A\\B"` | decoded one slash, loses one literal slash | four emitted slashes decode to original two |
| `r#"A\"B"#` | malformed quote/closing bracket | checked representation round-trips |

The valid interior slash case is a real stated CBVault historic formatting contract (its test comment was explicit; a new actual assigned-entity fixture is being independently qualified). The *old* byte stream must not be called valid simply because a parser structurally accepts it: semantic loss for consecutive slashes is separate. Likewise, arbitrary bracket/figurine mappings are intentional styled behavior; do not silently redefine them as canonical PGN semantics. Existing 0.4 checked policy is not itself defective for its explicitly defined canonicalized behavior; the missing capability is safe legacy-style byte fidelity.

## Design and ownership

1. Define byte-level truth table for whole literal slash runs before ordinary characters, another slash, quote, bracket, closing quote/end; verify both strict structural success and decoded intended meaning under the documented legacy styled translation. Preserve exact legacy serialized bytes whenever they are demonstrably valid for the historical style and their decoded semantics are correct. Where old bytes are malformed or lossy, use reversible encoding under the explicitly selected policy or reject `InvalidTag`; report cases separately, do not silently normalize arbitrary data. Pay special attention to legacy bracket escapes (not ordinary Edwards escapes) and PUA figurines: preserve the historical representation and document normalization; no claim that the canonical raw source string equals legacy decorated bracket/figurine output.
2. Reuse existing checked head/line-ending/UTF-8/control validation. Tab remains allowed only where explicitly supported by the selected ChessBase policy. Reject NUL, CR, LF, DEL and other disallowed controls before successful game emission. Preserve typed errors/resource behavior and rollback to pre-tag/game boundary.
3. Implement in `pgnvault-core` only, ideally one pass on ordinary input, zero per-tag allocations, no parse-roundtrip fallback for every ordinary value. A rare-path validation/encoding step may be accepted only with measured cost. Do not add a second lexer or ad hoc escape rule to CBVault or other consumers. Avoid public breaking changes: existing policies/raw/passthrough/canonical semantics remain distinct.
4. Apply equivalent policy to checked player names (initial dot rules remain), generic escaped tags and relevant byte APIs. Keep trusted generated numeric/date/result fields on appropriate documented paths. Validate entire caller-supplied game emission atomically; an invalid field cannot appear as successful partial PGN. No proprietary format type or source dependency in PgnVault.

## Qualification

- External registry consumer reproducer with exact 0.4.0; admit all listed cases, ordinary Unicode, brackets, quotes, PUA figurines, known player-initial rules, empty values and control variants; exhaustive short ASCII slash/quote/bracket/run combinations plus boundaries. For legacy valid bytes, assert exact golden bytes and strict decoder/replay results; for malformed/lossy cases assert only documented intentional changes or explicit atomic errors.
- Consumer migration (separate CBVault change after new registry release): actual assigned classic and 2CBH player/event/site/annotator/source/team names, zero/one/multi-ply games, direct export and mapped/positioned, 1/2/4-worker ordered exports; verify no partial game/forged second game and truthful failures. Existing author-provided native output gold is read locally only, no private data transfer.
- Benchmark pure CBVault published Core 0.4 convergence vs checked-legacy integration vs CBVault 0.9.1 on pinned public 25k/rich100k/standard1M, compare exact output hashes of legitimately unchanged records, enumerate intentional corrections with expected hashes, and report actual paired CPU/RSS/latency. Do not trade a material native regression for unsupported performance claims.
- Keep existing 0.4.1 release candidate SHA `da53c8c96bc90d39bca754d9810fcb736ae459f7` frozen. Qualify a separately authorized later version with exact archives and owners before any downstream pin.
