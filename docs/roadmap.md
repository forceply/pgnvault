# Roadmap — proposed native PGN driver

Design proposal only, pending owner acceptance. Earlier research change remains open; no implied closure or code authorization.

| Milestone | Deliverable | Exit |
|---|---|---|
| M0 | Consolidated decision and activation | Owner, independent provenance and scoped research gate |
| M1 | Native core, byte sources, early fused SAN/moves2/replay | Exact event/range parity, limits, streaming, paired native/staged performance |
| M2 | Native semantic consolidation and PGN writer | Exact semantic/annotation/variation parity, raw copy, canonical roundtrip |
| M3 | Direct read-only ChessDB driver | Unindexed list/filter/retrieve/position/opening; internal consumer proof |
| M4 | Advanced native queries and parallel/streaming | Shared semantics and equivalent end-to-end competitor tasks |
| M5 | Optional disposable acceleration and scale | Cold/warm break-even, source validity, resource/OS qualification |
| M6 | Independent acceptance and owner release decision | Best-class external parity, permissive leadership, differentiated queries, notices, honest scoped claims |

Priority: highest practical performance and permissive licensing, ForcePly-native direct reads/searches, not a generic parser or new binary database. The core is independently consumable but may directly integrate GigaChess; avoid mandatory intermediate representations and materialization. Query value is additive, not a replacement for parser performance gates. Optional writer and raw-copy functionality do not imply random mutation; append/rewrite and external bindings later separate decisions. See consolidated decision and proposed OpenSpec implement-native-pgn-driver for detailed requirements. Stop or narrow if no measured consumer value.
