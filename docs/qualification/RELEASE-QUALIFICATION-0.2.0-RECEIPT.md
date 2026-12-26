# PgnVault `0.2.0` Release Qualification Receipt (`accelerate-native-pgn-emission`)

- **Branch:** `feat/accelerate-native-pgn-emission` (from authoritative OpenSpec design revision `37bd164ebaa6d7ec3731b83b8ff57776c907772f`)
- **Published Baselines:** PgnVault `v0.1.0` (`73873c76c467f0bd55fb960e13b6573e1fade577`), CBVault `v0.7.0` (`39bddee01a6045bf4784da4d42662327d44fe536`)
- **Frozen Code Revision:** `5eee4c261c66125314da51fe7563bb8be411f2f0` (runtime code in `pgnvault-core`, `pgnvault-driver`, and `pgnvault` is byte-identical between `5eee4c26` and this final convergence commit)
- **Companion CBVault Prototype:** `itshak/cbvault` `feat/adopt-pgnvault-native-emission` (`d8c98b135035d31bf8bc61a3f0e8b8226729adb7`, pinned to `5eee4c26`; PR #25 remains independent and untouched)
- **MSRV Split:** `pgnvault-core` & default `pgnvault` = **Rust `1.88`**; `pgnvault-driver` & `pgnvault --features driver` = **Rust `1.89`**
- **Note on Immutable Self-Reference:** Exact final commit SHA, regenerated `--locked` `.crate` SHA-256 digests, and same-commit hosted CI / paired / rehearsal run URLs for this convergence commit are reported in the release decision package alongside the commit (never conflated with `5eee4c26`'s earlier archive digests).
- **Publication Status:** **READY FOR INDEPENDENT REVIEW & OWNER APPROVAL — NOT merged, NOT tagged, NOT published.**

---

## 1. Architecture, Reuse & Provenance Audit

- **Strict ownership boundaries:**
  - `pgnvault-core` (`#![forbid(unsafe_code)]`) depends only on `gigachess =0.6.0`, `flate2 =1.1.11` (pure-Rust `rust_backend`), and `ruzstd =0.9.1`. Zero `chessdb*`, `cbvault*`, `shakmaty`, or `pgn-reader` dependencies.
  - Three distinct output contracts: `NativeOutputProfile::OriginalPassthrough`, `NativeOutputProfile::Canonical`, and `NativeOutputProfile::ChessBaseCompatible`.
  - Borrowed native emission (`NativePgnWriter`, `ChessBaseTagWriter`, `FusedChessBaseSink`, `TreeChessBaseSink`, `NativeAnnotationArena`, `CanonicalMovetextEmitter`) accepts logical chess facts from any GigaChess-backed producer without CBH/2CBH binary decoding, mandatory ChessDB `Game` materialization, intermediate PGN reparsing, or duplicate chess replay.
  - Hot-path audit: zero `core::fmt` / `format!` / `write!` in emission hot loops; `native_writer_zero_alloc` proves **0 heap allocations and 0 bytes** across 1,000 warmed plain fused games and 1,000 warmed annotated games (`writer.capacity() < 64 KiB`).
- **MIT Provenance & Notice Isolation:**
  - Selectively adapted formatting helpers from MIT CBVault `0.7.0` (`39bddee0`) and its MIT-era `oschess-cb-bridge` ancestor (`ca9e8f8e`, `bffebfc4`); zero post-MIT/AGPL code, zero Room 1 dossiers, zero private corpora.
  - Verbatim notices (`LICENSE`, `THIRD_PARTY_NOTICES.md`, `licenses/{UltraChess-MIT,CBVault-MIT,oschess-cb-bridge-MIT}.txt`) bundled in all three publishable crates; `ChessDB-NOTICE.txt` isolated to `pgnvault-driver` and `pgnvault` (omitted from `pgnvault-core`).

---

## 2. Hosted Native PGN Emission Qualification (CBVault `0.7.0` vs. `pgnvault-core 0.2.0`)

Measured in hosted GitHub Actions run `51977347213` (`d8c98b1` / `5eee4c26`, independently verified across all 392 raw observations in 28 cells; corroborated by run `51974577350`): identical Rust `1.97.1` `--release` (`lto = "fat"`, `codegen-units = 1`, `panic = "abort"`), actual file output, 1 warmup + **7 alternating interleaved pairs** per cell, **100% byte-identical SHA-256**, `0` failures.

### Primary 1M Gate (`realistic-1000000`, SHA-256 `b0142bc62c541615fbbc4bfca539155d083f73c7cea1966368da7f65eeca947a`)

| Cell | x86-64 (`ubuntu-24.04`) Med (ms) | x86-64 Wall Δ (95% CI) | ARM64 (`ubuntu-24.04-arm`) Med (ms) | ARM64 Wall Δ (95% CI) | Peak RSS Ratio |
|---|---:|---:|---:|---:|---:|
| **`1M cbh  T=1 mmap` [PRIMARY]** | 7,345.6 → 5,633.1 | **−23.3% ([−23.2%, −23.4%])** | 6,088.8 → 4,362.3 | **−28.2% ([−28.1%, −28.3%])** | `1.00×` |
| **`1M cbh  T=4 mmap` [PRIMARY]** | 2,913.8 → 2,293.4 | **−21.3% ([−21.1%, −21.5%])** | 1,693.9 → 1,246.3 | **−26.5% ([−25.8%, −27.4%])** | `1.00×` |
| **`1M 2cbh T=1 mmap` [PRIMARY]** | 6,970.8 → 5,273.7 | **−24.5% ([−24.2%, −24.8%])** | 5,686.3 → 3,759.1 | **−34.1% ([−33.8%, −34.3%])** | `1.00×` |
| **`1M 2cbh T=4 mmap` [PRIMARY]** | 2,697.8 → 2,035.0 | **−24.6% ([−24.5%, −24.7%])** | 1,654.2 → 1,119.9 | **−31.8% ([−30.7%, −33.1%])** | `1.00×` |
| `1M cbh  T=8 mmap` | 2,963.1 → 2,336.8 | **−21.2% ([−20.7%, −21.7%])** | 1,794.1 → 1,336.1 | **−25.5% ([−24.9%, −26.1%])** | `1.00×` |
| `1M 2cbh T=8 mmap` | 2,747.8 → 2,073.7 | **−24.5% ([−24.0%, −25.0%])** | 1,693.1 → 1,187.9 | **−29.4% ([−28.9%, −29.8%])** | `1.00×` |
| `1M cbh  T=4 pos` | 3,549.4 → 2,933.2 | **−17.3% ([−17.1%, −17.5%])** | 2,398.3 → 1,995.7 | **−17.7% ([−16.7%, −18.8%])** | `1.01–1.02×` |
| `1M 2cbh T=4 pos` | 3,218.3 → 2,595.1 | **−19.3% ([−19.0%, −19.5%])** | 2,172.5 → 1,698.1 | **−22.2% ([−21.7%, −22.9%])** | `1.00–1.01×` |
| **4-Cell Primary Geometric Summary** | **ratio `0.7654` (`1.31×`)** | **−23.46% (`4/4` CI95 ≥ 5%)** | **ratio `0.6978` (`1.43×`)** | **−30.22% (`4/4` CI95 ≥ 5%)** | **max +1.58%** |

### Rich Annotated Matrix (`rich-100000`, SHA-256 `60fb20a5261abd6f0700f4c575d261ceddcc11db4f3cb4a87405a39b2a884a0c`)

| Cell | x86-64 Med (ms) | x86-64 Speedup (Wall Δ) | ARM64 Med (ms) | ARM64 Speedup (Wall Δ) | Peak RSS Ratio |
|---|---:|---:|---:|---:|---:|
| `rich cbh  T=1 mmap` | 3,179.6 → 1,945.4 | **1.63× (−38.8%)** | 2,525.3 → 1,396.2 | **1.81× (−44.8%)** | `1.00×` |
| `rich cbh  T=4 mmap` | 1,246.5 → 774.1 | **1.61× (−37.8%)** | 719.4 → 417.2 | **1.71× (−41.6%)** | `1.00×` |
| `rich cbh  T=4 pos` | 1,411.5 → 937.8 | **1.50× (−33.5%)** | 796.3 → 491.9 | **1.62× (−38.1%)** | `1.00×` |
| `rich 2cbh T=1 mmap` | 3,109.6 → 1,780.1 | **1.74× (−42.7%)** | 2,420.6 → 1,175.5 | **2.06× (−51.5%)** | `1.00×` |
| `rich 2cbh T=4 mmap` | 1,176.7 → 707.9 | **1.66× (−39.9%)** | 697.1 → 372.5 | **1.86× (−46.4%)** | `1.00×` |
| `rich 2cbh T=4 pos` | 1,262.8 → 793.8 | **1.59× (−37.1%)** | 748.3 → 425.5 | **1.76× (−43.2%)** | `1.00×` |

Additional local byte-parity checks on `aiserver`: **21/21** exact matches across `special-120`, `realistic-25000`, and `rich-100000` (CBH/2CBH, 1/2/4/8T, mapped/positioned, default & `--gui-tags`), plus `extreme-10000` (CBH `1.84×`, 2CBH `1.95×`, SHA-256 `04c629ddc819...`).

---

## 3. PgnVault 0.1 Operational Requalification & Disclosed Tradeoffs

Hosted run `51974525944` (`5eee4c26`, 4/4 jobs green):
- **Paired matrix:** **44/48** gates pass (`24/24` at `100k` x86-64 & ARM64; `20/24` at `1m`).
- **Four disclosed `P0` pure-skip losses vs. `pgn-reader` at 1M (unchanged from `0.1.0`, NOT new regressions):**
  - x86-64: `P0 file` `0.692×` (`CI [0.689, 0.695]`), `P0 resident` `0.610×` (`CI [0.607, 0.613]`).
  - ARM64: `P0 file` `0.832×` (`CI [0.828, 0.836]`), `P0 resident` `0.934×` (`CI [0.931, 0.937]`).
- **`3fe5b85d` Guardrail (100k):** **21/24** pass (`12/12` x86-64; `9/12` ARM64 with the same two `2.3 → 2.6 MiB` `+256 KiB` page-rounding RSS exceptions as `0.1.0` run `51556770297`, plus one ARM64 `compact B96 par` p95 noise cell `1.0807×` while `compact B96 1w` is `1.0046×` and `P8 stream par` is `1.0264×`).
- **Independent `pgn-reader + shakmaty` oracle reparse:** `0` errors and exact `moves2` semantic digests on `canonical-1m` (`1,000,000` games, `67,507,026` plies, `13812482564126984394`) and `driver-scale-1m` (`1,000,001` games, `67,507,027` plies, `11294193017260606265`) on both x86-64 and ARM64.

---

## 4. Separate 10M Bounded Streaming vs. 1M Resident Driver Qualification

Measured on `aiserver` (`Linux x86-64`, Rust `1.97.1` `--release`, cycling SHA-256-verified `lichess-100k.pgn` `ff6a03c8...` × 100 = `10,000,000` games / `7,642,724,200` bytes):

- **Bounded streaming (`pgnvault-core`, 10M games): QUALIFIED**
  - `stream-scan-10m`: `13.752 s` (`727,179 games/s`), `0` errors, `~2.5 MiB` streaming overhead (`75.4 MiB` process RSS incl. `72.9 MiB` input buffer).
  - `stream-gzip-10m`: `60.239 s` (`166,004 games/s`), `0` errors, `~3.0 MiB` overhead.
  - `stream-zstd-10m`: `57.905 s` (`172,697 games/s`), `0` errors, `~3.0 MiB` overhead.
  - `stream-legal-10m`: `52.148 s` (`191,762 games/s`, `671,738,500` plies), `0` errors, `~3.7 MiB` overhead.
  - `stream-native-writer-10m`: `15.018 s` (`665,848 games/s`, `640,000,000` plies / `5.80 GB`), `writer_capacity = 32 B`.
- **Resident `pgnvault-driver` (`PgnDatabase`): 1M-QUALIFIED ONLY (NOT 10M-QUALIFIED)**
  - `driver-scaling` (100k compact): `1,497.1 B` live / `3,130.9 B` peak per game → projected `13.94 GiB` live / `29.16 GiB` peak at 10M.
  - **Recommended `0.2.0` scope decision:** Accept 10M bounded streaming + 1M resident driver; defer 10M driver to a future disk-backed/memory-efficient indexing design.

---

## 5. Release Preflight & Publication Choreography

- **Registry preflight (read-only verified):**
  - `crates.io`: `pgnvault-core`, `pgnvault-driver`, `pgnvault` all have `0.1.0` = HTTP `200`, `0.2.0` = HTTP `404`.
  - GitHub `crates-io` environment exists on `forceply/pgnvault`; `CARGO_REGISTRY_TOKEN` org secret present in `forceply`.
- **Historical `5eee4c26` rehearsal (`51977199809`, superseded by final doc convergence commit):**
  - `pgnvault-core-0.2.0.crate`: `fcbd85309ab3c56b1706316e604cac0f5da62fa526022a3eae341da31b26846d`
  - `pgnvault-driver-0.2.0.crate`: `420bad9252b9974ae4dc13ab17dbe73d44966b7398cbd34988f9d205f231d5ad`
  - `pgnvault-0.2.0.crate`: `56b83a8003796f795d1c9b24d13a8b500804e38a4a0cb554145eca97846a7b43`
- **Publish order (only after independent review & explicit owner authorization):**
  1. `pgnvault-core =0.2.0` → `pgnvault-driver =0.2.0` → `pgnvault =0.2.0` (verify HTTP `200` + exact download SHA-256 on crates.io).
  2. Switch `itshak/cbvault` from temporary git pin to exact crates.io `pgnvault-core = "=0.2.0"` + lockfile checksums, requalify 6-platform CI + MSRV `1.88` + fuzz + clean archive consumers + 7-pair paired export matrix, then seek separate owner approval for CBVault `0.8.0`.
