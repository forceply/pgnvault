# Room 2 Production Provenance Reconciliation & External-Oracle Smoke Receipt (2026-12-21)

- **Repository:** `forceply/pgnvault` (`feat/qualify-pgn-acceleration-and-release`)
- **OpenSpec Change:** `qualify-pgn-acceleration-and-release` (authoritative proposal `0e0c2dbc821cede9f2553bad68641620e5adc494`, Addendum `82ffa23c6980c300b5471806a946c88cc57da60c`)
- **Prior Reviewer Anchor:** `c412fb9b4bf468453df3ab781bb63c129696979a` (`docs/cleanroom/SECOND-REVIEWER-CERTIFICATION-20261217.md` supplementing `docs/cleanroom/FINAL-CLOSURE-AND-ADMISSION-20261215.md`)
- **Neutral Specification Packet:** `PGNVAULT-CLEANROOM-1.0.0` (`MANIFEST.sha256` SHA-256 `378d6702a9977cb906ae9701808edf65512466a30b5545605b548e9d62b1029d`)
- **Status:** **PENDING INDEPENDENT REVIEWER SIGN-OFF & OWNER DISPOSITION (DO NOT TREAT AS RETROACTIVE APPROVAL)**

---

## 1. Re-Verified Staging Integrity (Zero Room 1 Access)

Re-verified on 2026-12-21 without reopening Room 1 research or reading any restricted comparator source or private research dossier:

- **7/7 Neutral Packet Files (`packet/MANIFEST.sha256`):** `ADMISSION.md`, `BEHAVIOR.md`, `CORRECTNESS.md`, `OPPORTUNITIES.md`, `PERFORMANCE.md`, `README.md`, `ROOM2-ASSIGNMENT.md` — **7/7 SHA-256 PASS**.
- **12/12 Clean Starting Files (`CANDIDATE-SHA256SUMS`):** `.gitignore`, `Cargo.lock`, `Cargo.toml`, `LICENSE`, `THIRD_PARTY_NOTICES.md`, `openspec/adr/0004-native-performance-first.md`, `openspec/changes/synthesize-native-pgn-foundation/*`, `src/lib.rs` — **12/12 SHA-256 PASS**.
- **7/7 Synthesis Outputs (`synthesis-out/SYNTHESIS-DOSSIER.sha256`):** `ORACLE-REQUEST-SPEC.json` (`7e39f82505dc69622cf9e3001b64da5cd06d4793f89a9cd97c1af4ed02a47663`), `REVIEWER-PROMPT.md`, `SYNTHESIS-DOSSIER.md`, and the four `openspec/changes/synthesize-native-pgn-foundation/*` files — **7/7 SHA-256 PASS**.

---

## 2. Final Code, Dependency, Fixture & Notice Reconciliation

### 2.1 Crate Graph & First-Party Pin Alignment (`AMEND-DEPS-001`)
- **Publishable Crates (`0.1.0`, MIT, `#![forbid(unsafe_code)]`):**
  - `pgnvault-core`: runtime deps `gigachess =0.6.0` (MIT), `flate2 =1.1.11` (`rust_backend`/`miniz_oxide`, MIT/Apache-2.0), `ruzstd =0.9.1` (`std`, `hash`, MIT). Zero `chessdb` or `cbvault` dependency. Bundled notices: `LICENSE`, core-scoped `THIRD_PARTY_NOTICES.md` (zero `ChessDB-NOTICE.txt` reference), `licenses/UltraChess-MIT.txt`.
  - `pgnvault-driver`: runtime deps `pgnvault-core =0.1.0`, `gigachess =0.6.0`, `chessdb =0.5.0` (MIT), `chessdb-exec =0.5.0` (MIT). Zero `cbvault` dependency. Bundled notices: `LICENSE`, `THIRD_PARTY_NOTICES.md`, `licenses/UltraChess-MIT.txt`, `licenses/ChessDB-NOTICE.txt` (SHA-256 `15d2a5c39c4158c1c602cba67e18f382831ae896473f2364c9054f9f6689fd31`).
  - `pgnvault` (facade): runtime deps `pgnvault-core =0.1.0`, optional `pgnvault-driver =0.1.0` behind `driver` feature. Bundled notices: `LICENSE`, `THIRD_PARTY_NOTICES.md`, `licenses/UltraChess-MIT.txt`, `licenses/ChessDB-NOTICE.txt`.
- **Private Workspace Crate (`publish = false`):**
  - `pgnvault-testkit`: test/benchmark harness only (`chessdb-conformance =0.5.0` test-only, `flate2` / `ruzstd` for fixture generation). Never published.
- **Automated Guards (`crates/pgnvault-testkit/tests/dependency_guards.rs`, 6/6 PASS):**
  - Zero duplicate nominal crate identities (`cargo tree -d --workspace --all-features` empty).
  - Zero copyleft (GPL/AGPL/LGPL) crates anywhere in `Cargo.lock` or workspace graph.
  - `#![forbid(unsafe_code)]` verified across all workspace crates.
  - Fixtures in `crates/pgnvault-testkit/src/fixtures.rs` and `tests/*` are original reviewer/author-created synthetic PGN vectors (`C01`–`C06`, `G01`–`G12`) derived from public Edwards 1994 PGN specification and standard/Chess960 rules; zero restricted upstream tests or licensed commercial PGNs are committed.

### 2.2 Explicit Lineage Gaps Recorded (Not Retroactively Approved)
In compliance with clean-room governance, the following lineage and process gaps are explicitly disclosed for independent reviewer and owner disposition rather than silently waived:

1. **Sequence / Timing Gap (Production Implementation Before Formal Admission Closure):**
   - `ADMISSION-RECEIPT.md` (2026-12-18) admitted `pgnvault-room2-staging-20261215` for **synthesis only** (`synthesize-native-pgn-foundation`), holding `implement-native-pgn-core` pending synthesis acceptance, operational oracle smoke `ACCEPT`, dependency/notice closure, and separate owner authorization.
   - `implement-native-pgn-core` (PR #3) was subsequently implemented and merged to `main` prior to recording those formal sign-offs. This receipt does **not** retroactively certify that transition; the independent reviewer and owner must explicitly evaluate the merged production code against the neutral specification and decide whether to grant production provenance acceptance or require additional remediation.
2. **Host Isolation Boundary (Option A Procedural Isolation Only):**
   - As recorded in `SECOND-REVIEWER-CERTIFICATION-20261217.md` (`c412fb9`) and `ADMISSION-RECEIPT.md`, development occurred on shared host `aiserver` under **Option A (procedural isolation)** — not technical isolation.
3. **Post-Synthesis Permissive Codec Additions (`AMEND-DEPS-002`, Now Exact-Pinned):**
   - `AMEND-DEPS-001` in `SYNTHESIS-DOSSIER.md` pinned the five first-party MIT crates (`gigachess =0.6.0`, `chessdb =0.5.0`, `chessdb-exec =0.5.0`, `chessdb-conformance =0.5.0`, `cbvault`).
   - During `qualify-pgn-acceleration-and-release`, pure-Rust permissive codecs `flate2 = "=1.1.11"` (`rust_backend` / `miniz_oxide`, MIT/Apache-2.0) and `ruzstd = "=0.9.1"` (`std`, `hash`, MIT) were added to replace stored/raw-only decompression stubs per `design.md §3`. Following independent review (which flagged caret ranges as `CONDITIONAL`), workspace `Cargo.toml` now uses exact `=1.1.11` and `=0.9.1` pins matching the 15 independently verified `Cargo.lock` archive checksums (`crc32fast`, `adler2`, `simd-adler32`, `miniz_oxide`, `arrayvec`, `cfg-if`, `twox-hash` — all MIT/Apache-2.0/Zlib) and bundled `THIRD_PARTY_NOTICES.md`.
4. **Bounded Local Smoke Corpus Amendment (`AMEND-SMOKE-001` — Complete Source & Derivation Provenance):**
   - `ORACLE-REQUEST-SPEC.json` (`7e39f82505dc69622cf9e3001b64da5cd06d4793f89a9cd97c1af4ed02a47663`) enumerates public `lichess-25k`/`100k`/`1m` and CC0 `cbvault-*` tiers. Both local CC0-derived extracts in the smoke table below have verified, non-proprietary CC0-1.0 lineage recorded in `cbvault/fixtures-local/benchmark-work/corpus-manifest.json` (`2026-11-25-v1`):
     - **`realistic-25000.pgn`** (`24,726,594 B`, SHA-256 `2871aedd81be9e797b02b7ce8e259441a91a1957fb7059ba5cdb9f8c79621664`, `25,000` games, `1,648,722` mainline plies, `61,828` variation plies, `mainline_and_headers_sha256` `3e8db7c14d259db9a2b9726a23944b555e33b4b7d32f62cbc91bde2a4a62c5a5`): derived from CC0-1.0 Lichess Open Database `2015-11` (`https://database.lichess.org/standard/lichess_db_standard_rated_2015-11.pgn.zst`, SHA-256 `ae64086175cb8b041743572c3694fd9fdd7410a54251b3b112f865ca53279141`), first `25,000` complete source records in dump order with source comments replaced by deterministic CC0 synthetic annotations (`gigachess 0.1.10`, `scripts/bench-corpus/generator`, `seed = 20261125`, `realistic` profile `d4ec324a30bd378ab80c1a68a00a1e5ab05262d6d9d37a63cfb179d5a2f4efab`).
     - **`rust-realistic-10000.pgn`** (`9,790,656 B`, SHA-256 `0ceee6240284bacfcb3698c72dbfa9c121fbc1a822bb66d20e1ecfbb602f854a`, `10,000` games, `651,314` mainline plies, `25,496` variation plies, `mainline_and_headers_sha256` `c3fe20999533a8fa523fdd7bfa29a55e08e7fecedd74d949ce4ebf054af1aaac`): **not** a 10k prefix of `realistic-25000.pgn` (`2015-11`); derived from CC0-1.0 Lichess Open Database `2013-01` (`https://database.lichess.org/standard/lichess_db_standard_rated_2013-01.pgn.zst`, SHA-256 `aa40b3671fa3cf1072eb182892cd90b0e1e003a4a5943492f64b77e7f3fd1635`), first `10,000` complete records in dump order, enriched with deterministic CC0 synthetic annotations by the Rust corpus generator (`gigachess 0.1.10`, `scripts/bench-corpus/generator`, `seed = 20261125`, `realistic` profile `d4ec324a...`, validated in `rust-realistic-10000.validation.json`).
   - Hosted GitHub Actions runs (`qualify-paired-bench.yml`) additionally execute directly on the exact immutable `lichess-100k` (`ff6a03c8...`) and `lichess-1m` (`b863999f...`) corpora from `ORACLE-REQUEST-SPEC.json`.

---

## 3. Operational External-Oracle Bounded Smoke Receipt (`pgnvault-oracle-smoke-receipt-v1`)

Executed from the approved neutral specification (`ORACLE-REQUEST-SPEC.json`, SHA-256 `7e39f82505dc69622cf9e3001b64da5cd06d4793f89a9cd97c1af4ed02a47663`) in an ephemeral `/tmp/pgnvault-oracle-smoke.*` black-box lane (comparator sources scrubbed immediately after compilation; zero comparator source code or adapters retained in workspace; only sanitized neutral digests retained):

- **Toolchain:** `rustc 1.97.1` (`--release`), `g++ -std=c++20 -O3 -DNDEBUG`
- **Pinned Reference Executables & Build Digests:**
  - Candidate (`pgnvault_bench_cli`): SHA-256 `a7afa9eb0095925cd20716cc279f2ac790201509e995562870a28ec43fd0f76b`
  - External Oracle 1 (`pgn-reader =0.29.2` + `shakmaty =0.30.3`, GPL-3.0 black-box CLI, ephemeral): SHA-256 `fe8123b455d73412a9367da038fc025b3f6a94b31a901458f65cc3752ed92244`
  - External Oracle 2 (`Disservin/chess-library` `e6ef6b7a54a38534864f4cdafe8354162cd3e23e`, MIT black-box CLI, ephemeral): SHA-256 `1b7df1c4c494781513947b93bd7fa058fcdeb1cee2933f89a69b514413d58c0e`
- **Sanitized Fixture & Output Digest Verification:**

| Fixture | Fixture SHA-256 | Bytes | Games | Mainline Plies | 7-Counter Stats Match (`pgn-reader`) | 3-Way `moves2` Semantic Digest (`pgnvault` == `shakmaty` == `disservin`) | Errors |
|---|---|---:|---:|---:|---|---|---:|
| `rust-realistic-10000.pgn` | `0ceee6240284bacfcb3698c72dbfa9c121fbc1a822bb66d20e1ecfbb602f854a` | `9,790,656` | `10,000` | `651,314` | **EXACT** (`tags=149958`, `san=676810`, `nags=5144`, `comments=3339`, `variations=3189`, `results=10000`) | **EXACT** (`11095147927199044842`, ply fp `14012946569409307999`) | `0` |
| `realistic-25000.pgn` | `2871aedd81be9e797b02b7ce8e259441a91a1957fb7059ba5cdb9f8c79621664` | `24,726,594` | `25,000` | `1,648,722` | **EXACT** (`tags=375518`, `san=1710550`, `nags=13219`, `comments=6972`, `variations=8264`, `results=25000`) | **EXACT** (`15344675357197714042`, ply fp `16064662497887721953`) | `0` |

- **Hosted Ephemeral Runner-Isolated Lane:** `.github/workflows/qualify-paired-bench.yml` additionally executes ephemeral black-box builds of `pgn-reader =0.29.2 + shakmaty =0.30.3`, `Disservin/chess-library` (`e6ef6b7`), and `winapiadmin/pgnparser` (`75edbbe`) inside GitHub-hosted clean runners (`ubuntu-latest` x86-64 and `ubuntu-24.04-arm` ARM64) on immutable public `lichess-100k` and `lichess-1m` corpora, asserting identical 7-counter stats and 3-way `moves2` semantic digests before publishing sanitized `results-*.json` artifacts. Note that this public workflow does not use separate private role-scoped credentials (`ADMISSION.md §4` access-denial attestation remains a reviewer/owner governance evaluation item).

---

## 4. Independent Reviewer & Owner Attributable Sign-Off Block

*(To be completed by the independent reviewer and owner — NOT pre-filled by the implementation agent.)*

| Gate | Current Independent Reviewer Disposition | Attributable Reviewer / Owner & Date (UTC) | Notes / Remaining Required Action |
|---|---|---|---|
| **1a. Neutral Synthesis + `AMEND-DEPS-001`** | **ACCEPT** (verified 7/7 packet, 12/12 candidate, 7/7 synthesis, 15/15 locked archives) | Independent Reviewer (2026-12-21) | Closed |
| **1b. `AMEND-DEPS-002` (`flate2 =1.1.11`, `ruzstd =0.9.1`)** | **ACCEPT** (exact `=` pins, licenses, 15/15 locked archives, and unpacked consumers verified) | Independent Reviewer (2026-12-23) | Closed |
| **1c. `AMEND-SMOKE-001` (`realistic-25000.pgn` + `rust-realistic-10000.pgn` derivation)** | **ACCEPT** (both CC0 corpora verified; historical validation and source manifest corroborate `2013-01` derivation) | Independent Reviewer (2026-12-24) | Closed |
| **2a. Hosted External-Oracle Functional Smoke (`100k`/`1m` + `pgnvault-oracle-smoke-receipt-v1`)** | **ACCEPT** *(for demonstrated scope)* | Independent Reviewer (2026-12-21) | Closed for demonstrated scope |
| **2b. Formal Operational Oracle Isolation (`ADMISSION.md §4` role-scoped access & denial proof)** | **ACCEPTED (Owner Procedural Disposition)** | Owner (2026-12-24) | Disclosed procedural departure accepted for `0.1.0`; zero contamination found; not retroactive technical isolation |
| **3. Production Provenance Admission (pre-closure PR #3 merge & Option A procedural isolation)** | **ACCEPTED (Owner Procedural Disposition)** | Owner (2026-12-24) | Disclosed sequencing departure accepted for `0.1.0`; provenance history preserved |
| **4. Owner Release Authorization (incl. `>=10M` scale gate disposition)** | **APPROVED (Scope & Deferral; Publish Pending Credentials/Tag)** | Owner (2026-12-24) | `>=10M` deferred to `0.2.0`; `1M` gate retained; release via `v0.1.0` tag after credential setup |
