# Independent permissive review continuation 6 — 2026-12-15

Reviewer: independent permissive research role. All work research-only on isolated review branch. No production implementation or external code import authorized.

## Sopel97 — completed Windows measurement and exact SAN test

Upstream ceaa001725c6206830bbe116c5d1bbb13743736d, tree f2dee77dda197809347c6b94f0dae294f258e1c9. Third Windows attempt at b7b55abab4d617522c86e26b5174002a032852a7, https://github.com/forceply/pgnvault/actions/runs/49497382734, both jobs successful. Lichess 100K frozen SHA256 ff6a03c8e83a3727babc5064979edbee395502b14347f37922e97dbf62f42e3a, 76,427,242 bytes. Unchanged upstream chess source subset, forced standard header /FIstring, MSVC /O2, 16 MiB reader buffer. 5/5 mainline count fingerprints, median whole-process 487.9112 MB/s. RSS unavailable after removal of adapter SDK instrumentation. No comparison against Linux numbers as if matched runner.

Exact mainline SAN payload qualification at ec3b5d5c9f1cb96144826bc4e988fbca4eb2c525, https://github.com/forceply/pgnvault/actions/runs/49497963433. All four jobs completed, two corpus preparations and two Windows benchmarks. Independent canonical-export oracle from lab/corpus.py TOK/SAN, includes original mainline SAN bytes (including suffixes), FNV-1a 64-bit, NUL token delimiter and 0xff game delimiter. Same adapter workload on both corpora; no full annotation payloads, legal replay, or cryptographic per-token digest.

| Corpus | Count parity | SAN payload parity | Qualified whole-process MB/s |
|---|---:|---:|---:|
| Lichess 100K | 5/5 | 5/5 | 514.8772 |
| CBVault rich 100K | 0/5 | 0/5 | not qualified |

All rich runs returned 100000 games, but 1334122 tokens versus expected 6717385 mainline plies (17353987 full-tree plies); deficit 5383263 or approximately 80.14%. Silent failure, exit 0, empty stderr in all samples. Independent expected plain SAN fingerprint 12543948549248360140. Rich returned fingerprint 13841142549774045528; expected value retained in receipt. No ranking of failing speeds. Different runners and added hashing mean the plain count-only and payload timings are not a paired optimization comparison.

Source inspection: reader assumes two blank-line-delimited sections, fixed buffer must fit one record; tag extraction explicitly does not support escaped quotes. Move seeking assumes canonical separators and ignores annotations, uses NUL-terminated search within borrowed spans. These explain scope limitations but do not prove exact attribution of each rich-corpus mismatch. **REJECT whole parser as PgnVault foundation**; retain as promising external specialized mainline scanning reference. Individual source paths remain HOLD pending dedicated ancestry/dependency and safety review; no new source reuse clearance. Earlier narrow minipgn/Disservin decisions unchanged. A dedicated synthetic defect attribution would be useful only if proposing specific Sopel code for a bounded experimental port.

## Zbase — macOS range and writer observation

Anant-Siwach/zbase 439586d42be33b7fbe24bc43c5d5812207457901 tree 56bc34d435c6a44bbf5ddb7b00c3f72c8cd07526. MIT Anant Siwach 2026. API history visible through GitHub: one commit for PGN.swift, same account as single root license commit (2026-11-06). No earlier application lineage established. Exact files (blob / SHA256):
- LICENSE 6996e0e0e26153ee195368fd2efb0cf4204c1ece / fbae55e91dd8490f43d7feb57b895645eea859e51245ceea08b525841458d4de
- Sources/Zbase/Formats/PGN.swift 035c3db0150118ef163bb7c080192747871d0b2f / f26232475aa0d160ec3bdbcf5dc1092321adb66d4eb665fb6ee5eb5296752f90
- Sources/Zbase/Chess/Game.swift 0f4e2717c9dc2b685c45035e42ac05cc972b44e8 / 191420b1e37d4a57267211692bd5135608736e2c72a74d559e14e03d04b0b79e
- Sources/Zbase/Chess/Position.swift 230eaa649cf10deda21cf7d438a5f6c2371eca52 / cad0b83f4206d112f3a460d057a809393507dc7e78577cf20bd982497839a58a

Original adapters at a78bd51c6fedee86af4586a101c6b6eacaac3de0, https://github.com/forceply/pgnvault/actions/runs/49498061507, 2/2 successful jobs. Unmodified three upstream files compiled directly on macOS 15 ARM64 Swift 6.1.2, Foundation and platform runtime only, no GUI, ChessBase formats or app dependencies. Lichess 25K canonical bytes mapped if safe; PGN.gameRanges returns game ranges. Independent expected number, total range bytes and ordered record-length fingerprint: 5/5 matches, 366.1786 MB/s whole-process. Range lengths include inter-record whitespace; not the trimmed CBVault range semantics. No claim about arbitrary PGN or OS parity. Original macOS time output retained per sample.

Writer observations on seven original synthetic fixtures: ordinary, nested RAV, annotations, duplicate branches, semicolon, tagless, graphical annotations. All seven parse-write-reparse succeed; all seven preserve the recorded move tree, SAN, FEN, comments before/after, NAG sequence, arrow/square fields and tag multiset. Six differ in exact snapshot only because standard tags reorder; one exact snapshot (tagless). The probe compares parser output with its own reparse, not with an independently expected original full tree; cannot detect common-mode parse/write loss or validate chess legality independently. No byte-identical writer claim, no full corpus writer timing. Keep as external writer/range reference, HOLD paths; no reuse eligibility or alternate board adoption.

## Existing internal CBVault range baseline

Original adapter at dd83cb99d63881fd2f84adf75b2e6f7f28fff676, https://github.com/forceply/pgnvault/actions/runs/49498235254. Builds unchanged CBVault split.rs from pinned 1833ee88e2c6ceab53e8ad470e2fe2abadc0e4a9, not current main, with Rust 1.97.1. Reads complete input and consumes ranges; independent oracle strips trailing ASCII whitespace for each canonical game, unlike Zbase and Vafra text preservation. Whole-process time and GNU time RSS, five repeats. At initial capture Lichess 25K two jobs completed 10/10 exact range-length fingerprints, counts and total trimmed bytes; ARM64 712.9878 MB/s RSS 20836 KiB; x64 515.9179 MB/s RSS 21312 KiB. Rich jobs pending at capture. No same-host head-to-head or full text/tag workload comparison. Existing internal source available under own project governance; no new code port.

## Decision

Native independent Rust recommendation unchanged. Sopel97 qualifies only for plain canonical mainline scan and fails rich, Zbase qualified limited range and self-roundtrip, CBVault existing range path establishes internal baseline. No new permissive scope clearance. G.1, G.2, G.3 and owner approval remain open; other credible pending candidates, independent restricted handoff and full writer/legal/streaming parity not resolved. Windows log text normalized CRLF to LF for Git; original downloaded file SHA256 receipts retained.

### Completed internal range qualification

Run 49498235254 completed 4/4 jobs and 20/20 matching trimmed-record length fingerprints, game counts and total bytes. Final whole-process medians:

| Corpus | ARM64 MB/s | x64 MB/s | ARM64 RSS KiB | x64 RSS KiB |
|---|---:|---:|---:|---:|
| Lichess 25K | 712.9878 | 515.9179 | 20836 | 21312 |
| CBVault rich 100K | 926.2356 | 722.1521 | 166756 | 167244 |

The internal splitter is a substantial existing baseline; resident input accounts for most rich RSS. No claim of same-output or matched-platform advantage over Zbase/Vafra. Full exact record payload and arbitrary grammar still require qualification.
