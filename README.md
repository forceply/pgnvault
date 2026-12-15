# PgnVault

**Exploratory ForcePly project — not a released library or a commitment to ship.**

Research toward the fastest practical permissively licensed PGN reader, writer and native ChessDB driver. PGN remains the authoritative interchange source; PlyByte remains the native binary database. No performance claims until paired qualification.

## Direction

- Reuse qualified GigaChess (Board96, canonical 16-bit moves2, SAN and replay) and ChessDB / ChessDB Exec; no alternate chess engine or query semantics.
- Consolidate existing ecosystem PGN infrastructure only after provenance and measurable improvement.
- Support direct streaming, selective queries, annotations and variations; optional disposable acceleration is a research question.
- Target CBVault, BlindBase and PlyBridge integration without forcing a new storage format.

Start with [roadmap](docs/roadmap.md), [provenance policy](docs/provenance.md), [ADRs](openspec/adr/README.md) and [research closure](docs/research/consolidation/RESEARCH-CLOSURE.md) and [clean-room protocol](docs/cleanroom/PROCEDURE.md). See [contributing](CONTRIBUTING.md).

## Status

Scaffold only. No public API, parser implementation, dependencies selected, or package publication authorized. MIT; third-party notices retained as applicable.
