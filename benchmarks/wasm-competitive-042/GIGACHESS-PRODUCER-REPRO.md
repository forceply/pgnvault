# Separate upstream GigaChess 0.10.0 PGN producer observations

Actual installed npm `gigachess@0.10.0`, source commit 36fe8d89393954511236ece432619eadbf7f4e90. Minimal public calls (not a patch):

```js
import {parsePgn, makePgn} from 'gigachess';
for (const text of ['1. e4 e5 (1... c5) *','1. e4 ;literal closing } brace\ne5 *']) {
  const parsed = parsePgn(text);
  if (!parsed.ok) throw Error('parse');
  const emitted = makePgn(parsed.value);
  console.log(emitted, parsePgn(emitted));
}
```

1. Actual output `[Result "*"]\n\n1. e4 e5 (1. c5) *`; expected black-first alternative `(1... c5)`. GigaChess tolerant reparse accepts its own mislabeled move number; PgnVault strict parser rejects incorrect 1. for black. Source at [src/pgn.ts 314–340](https://github.com/forceply/gigachess/blob/36fe8d89393954511236ece432619eadbf7f4e90/src/pgn.ts#L314-L340) computes local zero-based white parity and recursively resets numbering; it also ignores setup/fullmove starting side. The [PGN specification](https://github.com/forceply/gigachess/blob/36fe8d89393954511236ece432619eadbf7f4e90/openspec/specs/purechess-pgn-fen/spec.md) explicitly requires `(1... c5)` for its annotated-game scenario. Existing tolerant parse is not proof of interoperable generated PGN.
2. Actual output `[Result "*"]\n\n1. e4 {literal closing } brace} e5 *`; reparse turns comment into `literal closing ` plus fabricated SAN token `brace`, rather than original 2 moves. Preserve a legal line comment `;literal closing } brace\n` instead, with terminating newline before following movetext. Same source lines 324–336 wrap comments in braces unconditionally. Specification states brace excludes closing delimiter and semicolon comments are legal. ADR-019 requires lead comments placed before move number and preserved; test files `tests/chesstree-glyphs.mjs`, `tests/pgn-incremental.mjs` are relevant but do not establish these exact producer cases.

These are separate existing upstream writer issues, not a PgnVault performance claim. No GigaChess production code modified; potential future change should ensure FEN side/fullmove, nested RAV side/number inheritance, and all legal comment attachment/rendering or explicit unrepresentability errors. Keep PgnVault owning advanced grammar rather than duplicating native implementation. 
