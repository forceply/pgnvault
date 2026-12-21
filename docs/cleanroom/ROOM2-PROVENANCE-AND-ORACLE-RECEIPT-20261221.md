# Room 2 Provenance Reconciliation & External-Oracle Smoke Receipt — 2026-12-21

**Status:** **PENDING INDEPENDENT REVIEWER & OWNER SIGN-OFF (`HOLD`)**
**Anchor Certifications:**
- `docs/cleanroom/FINAL-CLOSURE-AND-ADMISSION-20261215.md` (`19805bcfcc636f4471e3016bc2c54b5e93facaa8`)
- `docs/cleanroom/SECOND-REVIEWER-CERTIFICATION-20261217.md` (`c412fb9b4bf468453df3ab781bb63c129696979a`)
- Staging Receipt: `/home/debian/projects/pgnvault-room2-staging-20261215/ADMISSION-RECEIPT.md` (2026-12-18, synthesis-only)

No Room 1 restricted sources, private dossiers, or competitor source code were reopened, copied, or transferred into Room 2 to produce this receipt.

---

## 1. Re-Verified Staged Input & Synthesis Checksums (2026-12-21)

1. **Frozen 7-Document Neutral Packet (`PGNVAULT-CLEANROOM-1.0.0`, `MANIFEST.sha256` SHA-256 `378d6702a9977cb906ae9701808edf65512466a30b5545605b548e9d62b1029d`):** **7/7 OK** (`ADMISSION.md`, `BEHAVIOR.md`, `CORRECTNESS.md`, `OPPORTUNITIES.md`, `PERFORMANCE.md`, `README.md`, `ROOM2-ASSIGNMENT.md`).
2. **Clean 12-File First-Party Starting Tree (`CANDIDATE-SHA256SUMS`):** **12/12 OK** (`.gitignore`, `Cargo.lock`, `Cargo.toml`, `LICENSE`, `THIRD_PARTY_NOTICES.md`, `openspec/adr/0004-native-performance-first.md`, `openspec/changes/synthesize-native-pgn-foundation/*`, `src/lib.rs`).
3. **Immutable Synthesis Outputs (`SYNTHESIS-DOSSIER.sha256`):** **7/7 OK** (`ORACLE-REQUEST-SPEC.json` `7e39f82505dc69622cf9e3001b64da5cd06d4793f89a9cd97c1af4ed02a47663`, `REVIEWER-PROMPT.md`, `SYNTHESIS-DOSSIER.md`, and `openspec/changes/synthesize-native-pgn-foundation/{design,proposal,spec,tasks}.md`).

---

## 2. Production Code, Dependency, Fixture & Notice Lineage Reconciliation

| Area | Admitted / Neutral Baseline | Release Candidate State | Lineage Reconciliation / Explicit Gap |
|---|---|---|---|
| Workspace crates | 12-file clean base (`src/lib.rs`) + `SYNTHESIS-DOSSIER.md` acyclic graph | `pgnvault-core`, `pgnvault-driver`, `pgnvault`, private `pgnvault-testkit` (`#![forbid(unsafe_code)]`, MIT) | **Lineage Gap #1 (Governance Order):** Production implementation (`implement-native-pgn-core`, merged in PR #3 `30eb4ba`) and release qualification commits proceeded after the 2026-12-18 synthesis-only staging receipt without an intervening signed production-admission receipt or operational oracle smoke acceptance. Recorded explicitly here rather than retroactively waived. |
| Isolation boundary | `ADMISSION-RECEIPT.md` Option A (procedural isolation on `aiserver` for synthesis only) | Implemented on `aiserver` under procedural isolation; hosted CI runs on clean GitHub Actions runners | **Lineage Gap #2 (Technical vs. Procedural Isolation):** Shared host privileges prevent claiming technical isolation on `aiserver` (unchanged from `c412fb9`). Requires explicit owner/reviewer disposition for production provenance. |
| First-party dependencies | `ADMISSION.md` (`gigachess 0.5.1`, `chessdb* 0.4.0`, `cbvault 0.6.0`); amended in `SYNTHESIS-DOSSIER.md` (`AMEND-DEPS-001`) | `gigachess =0.6.0`, `chessdb =0.5.0`, `chessdb-exec =0.5.0`, `chessdb-conformance =0.5.0` (test-only); linked consumer `cbvault 0.7.0` (`39bddee` + feature branch); zero duplicate crate versions (`cargo tree -d` empty) | Matches `AMEND-DEPS-001` published MIT crates.io archives; requires reviewer confirmation of `AMEND-DEPS-001` as part of synthesis acceptance. |
| Third-party runtime dependencies | `ADMISSION.md` (zero restricted dependencies; permissive codec audit required) | `flate2 =1.1.11` (`rust_backend` / `miniz_oxide`, MIT/Apache-2.0) and `ruzstd =0.9.1` (`std`, `hash`, MIT) added in `qualify-pgn-acceleration-and-release` for RFC 1952 gzip and RFC 8878 zstd; zero copyleft runtime dependencies (`guard_zero_copyleft_licenses_across_workspace` PASS) | Audited permissive-only pure-Rust crates; no GPL/AGPL/LGPL code in production or testkit manifests. |
| Fixtures & notices | Reviewer-authored `C01`–`C08` + expanded `G01`–`G12` original fixtures + MIT/ChessDB/UltraChess notices | Original synthetic/CC0 fixtures in `pgnvault-testkit`; core-scoped `crates/pgnvault-core/THIRD_PARTY_NOTICES.md` (`UltraChess-MIT.txt` only); driver/facade bundle `ChessDB-NOTICE.txt` + `UltraChess-MIT.txt` (`guard_publishable_crates_bundle_exact_license_and_notices` PASS) | Zero upstream restricted tests or private/licensed corpora committed. |

---

## 3. Bounded Black-Box External-Oracle Smoke Receipt (`pgnvault-oracle-smoke-receipt-v1`)

Executed from neutral request `ORACLE-REQUEST-SPEC.json` (SHA-256 `7e39f82505dc69622cf9e3001b64da5cd06d4793f89a9cd97c1af4ed02a47663`) in an ephemeral `/tmp/pgnvault-oracle-smoke.*` black-box lane (comparator sources cloned/built outside the repository and scrubbed immediately before execution; only sanitized JSON digests retained):

- **Toolchain & Runner:** `rustc 1.97.1` (`--release`), `linux-x86_64` (supplemented by clean GitHub Actions ephemeral runners `ubuntu-latest` + `ubuntu-24.04-arm` in `.github/workflows/qualify-paired-bench.yml`, which rebuild and scrub `pgn-reader =0.29.2 + shakmaty =0.30.3`, `Disservin e6ef6b7`, and `winapiadmin/pgnparser 75edbbe` per job).
- **Pinned Executable SHA-256s (Local Isolated Smoke):**
  - Candidate `pgnvault_bench_cli`: `a7afa9eb0095925cd20716cc279f2ac790201509e995562870a28ec43fd0f76b`
  - Reference `pgn-reader =0.29.2 + shakmaty =0.30.3` (GPL-3.0 black-box CLI): `fe8123b455d73412a9367da038fc025b3f6a94b31a901458f65cc3752ed92244`
  - Reference `Disservin/chess-library` (`e6ef6b7a54a38534864f4cdafe8354162cd3e23e`, MIT C++20 CLI): `1b7df1c4c494781513947b93bd7fa058fcdeb1cee2933f89a69b514413d58c0e`
- **Verified Smoke Fixture Digests & Output Agreement (0 Errors, 0 Divergences):**

| Fixture (CC0 / Synthetic) | Fixture SHA-256 | Bytes | Games | 7-Counter Stats (`tags/san/nags/comments/vars/res`) | Mainline Plies | Ply Fingerprint | 3-Way `moves2` Semantic Digest | Match |
|---|---|---:|---:|---|---:|---:|---:|---|
| `rust-realistic-10000.pgn` | `0ceee6240284bacfcb3698c72dbfa9c121fbc1a822bb66d20e1ecfbb602f854a` | 9,790,656 | 10,000 | `149958 / 676810 / 5144 / 3339 / 3189 / 10000` | 651,314 | `14012946569409307999` | `11095147927199044842` | **EXACT (3/3)** |
| `realistic-25000.pgn` | `2871aedd81be9e797b02b7ce8e259441a91a1957fb7059ba5cdb9f8c79621664` | 24,726,594 | 25,000 | `375518 / 1710550 / 13219 / 6972 / 8264 / 25000` | 1,648,722 | `16064662497887721953` | `15344675357197714042` | **EXACT (3/3)** |

- **Operational Isolation Note:** On `aiserver`, this local smoke shares the host with Room 2 under procedural isolation. Hosted runner isolation (clean ephemeral GitHub Actions VMs with zero shared filesystem and `persist-credentials: false`, running `qualify-paired-bench.yml` on both `lichess-100k` and `lichess-1m` across `ubuntu-latest` and `ubuntu-24.04-arm`) provides the hosted black-box oracle execution with matching 3-way `moves2` semantic digests. Whether that satisfies `ADMISSION.md §4` without a separate role-scoped private lab runner is explicitly reserved for the independent reviewer and owner below.

---

## 4. Attributable Independent Reviewer & Owner Dispositions (Open — Must Be Filled by Reviewer / Owner)

| Gate | Disposition (`ACCEPT` / `HOLD`) | Attributable Signer & Date (UTC) | Notes / Required Owner Decision |
|---|---|---|---|
| Synthesis Acceptance (`synthesize-native-pgn-foundation` + `AMEND-DEPS-001`) | `[ ] ACCEPT  [ ] HOLD` | `________________` | Confirm `SYNTHESIS-DOSSIER.md` (`a95f8b98...`) and first-party `0.6.0`/`0.5.0` pins |
| External Oracle Operational Acceptance | `[ ] ACCEPT  [ ] HOLD` | `________________` | Confirm whether hosted ephemeral `qualify-paired-bench.yml` (`100k` + `1m`) + local smoke receipt satisfy `ADMISSION.md §4` or if a separate role-scoped runner smoke is still required |
| Production Provenance & Lineage Gaps (#1 & #2) | `[ ] ACCEPT  [ ] HOLD` | `________________` | Explicit disposition on procedural isolation and post-synthesis implementation order (never retroactively waived silently) |
