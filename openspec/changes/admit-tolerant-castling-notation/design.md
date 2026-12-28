# Design

An allocation-free exact token mapping returns canonical SAN for the six alias/suffix combinations on each spelling family, delegating to the existing SAN and GigaChess resolver. No mixed spellings, case-folding beyond the exact aliases, or ambiguous castling forms. The existing null-move path remains authoritative.

General replay and database configurations derive castling spelling from their existing ParseMode (Strict by default). Dedicated byte and streaming Game reader functions accept CastlingNotation independently, reuse the same visitor, and retain every structural and semantic check. Public structs and existing function signatures remain source-compatible.

The tolerant disk-sidecar fingerprint adds a semantic revision marker to reject previously built tolerant indexes, which could omit castling moves. Strict fingerprints are unchanged. No file format or source data mutation.
