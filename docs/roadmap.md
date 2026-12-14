# Roadmap — exploratory, gated

| Stage | Scope | Exit gate |
|---|---|---|
| R0 | Broad source discovery and internal inventory | Reproducible search ledger, license triage, benchmark plan |
| R1 | Freeze baselines; benchmark candidates | Equal-work correctness and paired throughput/RSS on public fixtures |
| R2 | Isolated structural scanner, semantic codec and streaming experiments | Select best admissible design; demonstrable CBVault baseline improvement |
| R3 | Canonical PGN core, writer and ChessDB driver | Independent conformance, parity, no duplicate chess semantics |
| R4 | Optional indexing, compressed sources, query execution | Measured cold/warm amortization, bounded memory and exactness |
| R5 | CBVault, BlindBase and PlyBridge adapters | Per-consumer parity, performance and migration review |
| R6 | Independent acceptance and owner go/no-go | No publication or consumer migration without explicit approval |

Priority: maximize practical performance on reads and searches; writes and transfer workflows matter but must not compromise dominant read workloads. No release dates or format freeze. Advance only with receipts; stop or narrow scope if value is not demonstrated.
