# PgnVault for JavaScript / TypeScript

The same MIT-licensed native PGN parsing and writing engine, in a browser- and Node-compatible WebAssembly module. Native moves2 and Board96, complete variation trees, ordered source tags, exact UTF-8 spans, comments and numeric NAGs. No duplicate JavaScript PGN engine.

**The npm package records its pinned native PgnVault release in `nativeVersion`. Binding-only fixes can advance the npm version without changing the Rust crates.**

```ts
import { initialize, parse, serialize, split, headers } from 'pgnvault';
await initialize(); // once per JS realm; browser can pass a bundler WASM URL
const text = '[Event "Study"]\n[Result "*"]\n\n1. e4 {note} e5 (1... c5) *';
const record = parse(text).games[0];
console.log(record.game.line.moves[0].word); // canonical uint16 moves2
const canonical = serialize(record.game);
console.log(split(text).records[0].range, headers(text).tags);
```

`parseMovetext(text, fen, options)` admits bare fragments via the native explicit-start API. Optional publisher annotation rules, tolerant numeric castling and missing result policies are explicit; unsupported/malformed input raises `PgnVaultError` rather than silently dropping a move. `serializeMovetext(game, {includeResult:false})` emits a line/tree without tag section or result. A single-line comment containing `}` is serialized with a semicolon and mandatory line ending to preserve the exact attachment; a final semicolon comment retains that newline even without a result. The typed `Game` is the existing ChessDB logical representation: alternatives on a node replace that node's move; comments are attached before/after and initial on each line. A display adapter can use GigaChess board/move primitives without reparsing PGN.

After initializing, calls are synchronous. Use `Uint8Array` input or a JavaScript string; the latter must be well-formed UTF-16 and is UTF-8 encoded. Returned offsets are **UTF-8 byte offsets**, so slice encoded bytes rather than UTF-16 code units. `split` preserves exact record bytes, preceding/trailing gap ranges, and diagnostics. `headers` inspects one record; original ordered tags are separate from typed metadata, which is normalized. Canonical serialization deliberately changes formatting; it is not a byte-identical source replacement. Keep source spans for lossless edits.

Limits: 8 MiB source bytes, 4,096 records, 65,536 total resolved moves, native per-record budgets and a 24-level RAV bound. Input JavaScript strings/typed arrays and returned JSON also occupy host memory; for large files use the native streaming Rust API. For responsiveness, use a dedicated Worker for larger operations. There is no hidden asynchronous cancellation promise or fallback parser. No database/filesystem APIs are exposed. Node and browser use the same module; browser loading is package-relative unless you explicitly supply a URL/bytes/module.

## Development

From this directory, install Rust's `wasm32-unknown-unknown` target and the locked `wasm-bindgen-cli` (0.2.131), then `npm run build:wasm && npm test`. The generated package is separate from the Rust crates' release workflow. License and provenance notices accompany the package.

With Vite or a similar bundler, use the explicit local asset URL (including packaged desktop webviews):

```ts
import wasmUrl from 'pgnvault/wasm?url';
import { initialize } from 'pgnvault/web';
await initialize(wasmUrl);
```

The module can instead be initialized from a caller-provided `ArrayBuffer` or `WebAssembly.Module`. After this one load, all operations work offline. Writer options include `lineEnding: 'lf' | 'crlf'` and `lineWidth: 0` for unwrapped movetext.

`headerFromTags(tags, mainlinePlies)` normalizes a structured tag edit via the native validated tag encoder and header-only interchange parser. It creates the same typed header used by `parse`, preserves additional tags, checks invalid dates, ratings, results and source start tags, and requires no synthetic tag logic in callers. Result is Missing if omitted; set `Result: '*'` for an unfinished game intended for writing. The caller owns the game start and move tree.
