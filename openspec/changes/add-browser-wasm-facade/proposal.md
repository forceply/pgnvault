# Add bounded browser and Node.js PGN facade

## Why
Consumers of the shared ForcePly Rust PGN library also run interactive JavaScript/TypeScript workflows. Reimplementing document-level PGN syntax in every frontend defeats the shared parser and produces inconsistent attachment, error, and writer semantics. A small WASM facade should expose the existing Rust core and in-memory ChessDB interchange via a synchronous API after one asynchronous module initialization.

## What changes
- Add an independently built and packaged WASM/TypeScript facade for lossless structural ranges, ordered and duplicate-preserving tags, typed document/fragment replay, and checked native PGN serialization.
- Reuse the existing PgnVault core and in-memory interchange reader/writer, with the publisher-dialect capability when available; no alternative chess engine, tokenizer, query evaluator or filesystem/browser persistence API.
- Bound input and output sizes, record counts, native budgets and typed errors; byte offsets are UTF-8 offsets, never JavaScript UTF-16 offsets.
- Validate native/WASM semantic parity, Node and real browser initialization, package contents/size and measured cold/warm costs. Keep native Rust publication graph independent and npm publication disabled until separately approved.
