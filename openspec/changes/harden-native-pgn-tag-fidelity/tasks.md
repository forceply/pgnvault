## 1. Reproduction and policy
- [x] Commit generated regressions for LF, CR, CRLF, NUL, literal terminal/interior backslash, quotes/brackets, ordinary UTF-8 and apparent result/header tokens inside tag text. Run exact structural and legal replay for valid output; assert per-record atomic errors and no extra games.
- [x] Establish exact ChessBase output compatibility for permitted inputs with owner-authorized synthetic database/exports; decide checked rejection vs reversible encoding, no silent normalization or raw-profile change.
## 2. Implementation and downstream verification
- [x] Implement checked native tag API/policy with zero ordinary hot-path allocations, bounds, explicit errors, and no partial published record. Preserve raw untouched PGN and canonical behavior.
- [x] Qualify CBVault classic/2CBH metadata fixtures, actual export paths and ordered worker parity; valid existing gold byte-identical, report separately changed unsupported/error inputs. No blind repin, no private data in CI.
- [x] Run strict validation, fmt, clippy, locked tests, clean consumer, 100K/1M native writer paired performance and independent review. No publication until owner authorizes.
