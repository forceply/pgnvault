# Roadmap — proposed native PGN driver

Design proposal only, pending owner acceptance. Earlier research change remains open; no implied closure or code authorization.

| Milestone | Deliverable | Exit |
|---|---|---|
| M0 | Consolidated decision and activation | Owner, independent provenance and scoped research gate |
| M1 | Native lexical core and byte sources | Exact event/range parity, limits, streaming, paired performance |
| M2 | GigaChess codec and PGN writer | Exact semantic/annotation/variation parity, raw copy, canonical roundtrip |
| M3 | Direct read-only ChessDB driver | Unindexed list/filter/retrieve/position/opening; internal consumer proof |
| M4 | Advanced native queries and parallel/streaming | Shared semantics and equivalent end-to-end competitor tasks |
| M5 | Optional disposable acceleration and scale | Cold/warm break-even, source validity, resource/OS qualification |
| M6 | Independent acceptance and owner release decision | Differentiated value, honest claim, notices, no premature migration |

Priority: direct native reads/searches, not a new binary database. Optional writer and raw-copy functionality do not imply random mutation; append/rewrite and external bindings later separate decisions. See consolidated decision and proposed OpenSpec implement-native-pgn-driver for detailed requirements. Stop or narrow if no measured consumer value.
