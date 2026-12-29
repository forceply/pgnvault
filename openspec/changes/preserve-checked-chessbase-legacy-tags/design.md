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

## Selected additive API and byte truth table

To preserve source compatibility for external exhaustive matches on `CheckedTagPolicy`, the new policy is exposed through explicitly selected `ChessBaseTagWriter::try_push_legacy_escaped_tag`, `try_push_legacy_player_tag`, `try_push_legacy_tag_checked`, and `try_push_legacy_tag_bytes_checked`. The existing public enum, existing checked methods, and raw/ASCII methods keep their contracts. A private policy selector shares validation and writing machinery. Raw generated fields remain on their existing safe paths.

All counts below describe literal input backslashes immediately before the following character; the surrounding quotes are not counted.

| Input context | Old serialized slash count | New serialized slash count | Decoded intent |
|---|---:|---:|---|
| Single slash before ordinary text, including Unicode | 1 | 1 | Literal one slash |
| Run of n >= 2 before ordinary text | n | 2n | Literal n slashes |
| Run of n >= 1 at end of complete tag | n | 2n | Literal n slashes and valid closing quote |
| Run of n >= 0 before a source quote | n+1 | 2n+1 | Literal n slashes and a quote |
| Run of n >= 0 before a bracket | n+1 | 2n+1 | Literal n slashes plus intentional style slash before bracket |
| Single surname-ending slash before generated comma | 1 | 1 | Literal one slash |
| Multiple surname-ending slashes before generated comma | n | 2n | Literal n slashes |

PUA figurines are first interpreted as their established K/Q/R/B/N/P styling; this is an intentional normalization, not canonical raw-source identity. The escaped value path checks ASCII control bytes using the existing ChessBase rule (tabs allowed), validates the head/name/line ending and UTF-8, and appends only after validation. A producer must propagate errors through its whole-record transaction. The existing `NativePgnWriter::write_atomic_to` helper provides that transaction for sink output; it cannot guarantee atomicity against an external sink I/O failure.

The encoder preserves old bytes only when the shared scanner and unescaper would have returned the intended styled value. No parser is invoked in the writer, no temporary string is allocated; ordinary values use the existing direct-copy fast path. There is no proprietary input logic or dependency in Core.
