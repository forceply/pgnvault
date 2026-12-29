## Why

GigaChess application profiling attributes about 8.37% ARM / 11.60% x64 samples in PGNVault resident query traversal to the full hash-maintaining transition. Exact published ChessDB-exec 0.5.0 observer semantics do not consume Polyglot hashes. Test whether preserving live checker state without maintaining an unobserved hash improves the real workflow without correctness or resource regression.

## What Changes

- Isolate admitted query-only traversal behind a private Board wrapper that exposes only pinned observer/probe methods, and advances using the existing GigaChess checkered transition.
- Preserve complete Board96, full hashes, public record reads, export, persistence, cancellation and query evidence.
- Independently compare exact published 0.4.0 to this experimental candidate on pinned public 100k/1M corpora and reject on real material regression.

## Impact

- Specs: query-checkered-replay.
- Driver only, no new API, dependency or crate versions, no production migration or release.
