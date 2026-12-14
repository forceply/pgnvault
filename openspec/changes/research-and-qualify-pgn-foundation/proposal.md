## Why

PGN is the universal chess interchange format. ForcePly already has PGN infrastructure scattered across products, but no canonical high-performance PGN database driver. Investigate whether PgnVault can deliver substantial reusable improvements without committing to a new product or storage format.

## What Changes

- Exhaustively broaden practical discovery across languages, repositories, forks, package registries and applications; classify permissible source reuse and black-box-only references.
- Inventory existing PGN scanner, writer, import, indexing, SAN and query code across ForcePly; establish reproducible baselines.
- Prototype and compare independent or provenance-admissible implementations for structural parsing, semantic replay, full annotations, streaming, compression and query execution.
- Produce a measured foundation selection and integration design, including an explicit go/no-go decision. No shipping commitment.

## Capabilities

### New Capabilities
- `pgn-foundation-research`: reproducible candidate discovery, provenance, parity, performance and integration gates.

### Modified Capabilities
- None; no existing released PgnVault API.

## Impact

Future consumers: CBVault, BlindBase, PlyBridge, ChessDB and optionally PlyByte. GigaChess remains sole board/rules/SAN/moves2 dependency. ChessDB remains sole shared logical query and annotation contract. Initial proposal authorizes research and isolated prototypes only; no publication, consumer migration, private-source disclosure or production API freeze.
