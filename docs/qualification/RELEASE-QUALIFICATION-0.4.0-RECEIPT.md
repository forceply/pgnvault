## PgnVault 0.4.0 — publisher dialect and portable fragments

- Opt-in bounded publisher annotations, preserving exact source spans, numeric NAG meanings and raw annotated marks. Unknown SAN remains an error.
- Shared full-game and bare-movetext reading/writing from a caller-provided position, including nested variations, comments, incomplete games, and optional castling aliases.
- Source tag/body layout and original-byte passthrough for lossless document edits. Read-only resident/disk admission binds the dialect to the index fingerprint.
- Default strict behavior and default sidecar fingerprints unchanged. `CommentStyle::Publisher` is an additive minor-version API change for exhaustive enum consumers.

[Publisher dialect guide](https://github.com/forceply/pgnvault/blob/v0.4.0/docs/PUBLISHER-DIALECT.md) · [API docs](https://docs.rs/pgnvault/0.4.0) · [Full changelog](https://github.com/forceply/pgnvault/blob/v0.4.0/CHANGELOG.md)

### Qualification

- Candidate `9e63e018fe5be55bae7132c815b9a9462a278155`, [three OS + MSRV CI 5/5](https://github.com/forceply/pgnvault/actions/runs/52353995579), 8 focused dialect/fragment regression tests, [package rehearsal](https://github.com/forceply/pgnvault/actions/runs/52354002206).
- [Paired 100K/1M benchmark](https://github.com/forceply/pgnvault/actions/runs/52354006820): 44/48 competitive cells met the ≥5% speedup and confidence gate; both 1M independent canonical/driver oracle reparses passed. Pure skip nonwins disclosed below.
- [Direct published 0.3.2 comparison](https://github.com/forceply/pgnvault/actions/runs/52354011643): 4/4 p95 ≤ +5%, RSS ≤ +10% guards, exact semantic digests. This is functionality-first, not a replay-speedup release.

| Direct 0.3.2 baseline | Median change | p95 change | Peak RSS |
|---|---:|---:|---:|
| GitHub Actions 1000008813 / replay-compact | +3.82% | +3.28% | +0.00% |
| GitHub Actions 1000008813 / replay-compact-par | +2.32% | -3.87% | -0.00% |
| GitHub Actions 1000008817 / replay-compact | +2.20% | +1.96% | -0.04% |
| GitHub Actions 1000008817 / replay-compact-par | +1.34% | -16.08% | -0.02% |

Positive timing changes mean slower. Older 0.2.0 historical guardrail: 20/24 passed; the four compact replay timing misses are disclosed, RSS passed. The current 0.3.2 direct guardrails are authoritative for this release.

### Competitive nonwins

- GitHub Actions 1000008812 1m pgnvault-core (P0 file) vs pgn-reader (file): 0.8245× paired speedup (higher is faster).
- GitHub Actions 1000008812 1m pgnvault-core (P0 resident) vs pgn-reader (resident): 0.9377× paired speedup (higher is faster).
- GitHub Actions 1000008814 1m pgnvault-core (P0 file) vs pgn-reader (file): 0.7484× paired speedup (higher is faster).
- GitHub Actions 1000008814 1m pgnvault-core (P0 resident) vs pgn-reader (resident): 0.8029× paired speedup (higher is faster).

### Older baseline timing misses

- GitHub Actions 1000008811 pgnvault-core (compact B96 1w): p95 +8.17% vs 0.2.0; RSS +0.06%.
- GitHub Actions 1000008811 pgnvault-core (compact B96 par): p95 +9.90% vs 0.2.0; RSS +0.09%.
- GitHub Actions 1000008815 pgnvault-core (compact B96 1w): p95 +5.64% vs 0.2.0; RSS +0.00%.
- GitHub Actions 1000008815 pgnvault-core (compact B96 par): p95 +5.11% vs 0.2.0; RSS +0.04%.

### Registry checksums

All three registry archives were independently downloaded and SHA-256 verified against the rehearsal.

- [pgnvault-core 0.4.0](https://crates.io/crates/pgnvault-core/0.4.0): `6f4ff0814d06919a9f4f06d92788814ced55e373c34490f62b793e91d9bfca81`
- [pgnvault-driver 0.4.0](https://crates.io/crates/pgnvault-driver/0.4.0): `3d102b258a1ec73375f5101e5602279931a7bd1f9c06b607dbf7dffba950490f`
- [pgnvault 0.4.0](https://crates.io/crates/pgnvault/0.4.0): `f00414f73da0eef0f3f64edc70e21b59e46e04268f299a6da9367f9963305abf`

[Tag publish run](https://github.com/forceply/pgnvault/actions/runs/52356621096).

### Raw paired artifact SHA-256

- `100k-arm/results-100k.json`: `a53d0a17ca7ce66169222115b0090d80ca665d2e0fd8397e15e7459267b11076`
- `100k-x64/results-100k.json`: `c65e393b7e661b3111a07167e601560e0df66aba08dacb9bde6a4a93d96e197d`
- `1m-ubuntu-24.04-arm/results-1m.json`: `be3ee1970247702e7b56c67d69d0a8f076cff8381305035ac9a5248d787adc3d`
- `1m-ubuntu-latest/results-1m.json`: `a5b4a01778b0754507ea842aa36088e30b8531d8050d539c9fd3e760211aa62e`

All evidence is from public Lichess benchmark corpora and independent synthetic qualification. Isolated Option<&Board> experiment against the selected candidate was rejected after eight pairs: +2.06% / +2.28% median for single/parallel compact replay, +2.73% / +10.33% p95; identical semantic digest, unchanged RSS. It was not merged. No post-release runtime edits were made.
