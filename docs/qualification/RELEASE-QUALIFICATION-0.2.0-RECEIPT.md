# PgnVault `0.2.0` Native Emission Qualification Receipt (`accelerate-native-pgn-emission`)

- **Branch:** `feat/accelerate-native-pgn-emission` (from `37bd164ebaa6d7ec3731b83b8ff57776c907772f`)
- **Companion CBVault Branch:** `feat/adopt-pgnvault-native-emission` (from `3ddccbfd5663c921bcdb4b4c3fc8d2e80ff2938a`, baseline `39bddee01a6045bf4784da4d42662327d44fe536`)
- **MSRV:** `pgnvault-core` & `pgnvault` = `1.88`; `pgnvault-driver` = `1.89` (verified locally on `1.88.0`, `1.89.0`, and `1.97.1`).
- **Local Verification (`aiserver` x86-64):**
  - `cargo +1.97.1 test --workspace --all-features`: **93/93 PASS** (including `native_writer_zero_alloc`: 0 heap allocations / 0 bytes across 1,000 warmed plain & annotated games; `dependency_guards`: 6/6 PASS).
  - `cargo +1.97.1 clippy --workspace --all-targets --all-features -- -D warnings`: **PASS**.
  - `RUSTDOCFLAGS='-D warnings' cargo +1.97.1 doc --no-deps --workspace --all-features`: **PASS**.
  - `openspec validate accelerate-native-pgn-emission --strict --no-interactive`: **PASS**.
- **CBVault Byte Parity & 7-Pair `rich-100k` Results:**
  - **21/21** byte-for-byte parity cases matched across `special-120`, `realistic-25000`, and `rich-100000` (CBH & 2CBH, 1/2/4/8 workers, mapped & positioned, default & `--gui-tags`), plus `extreme-10000` (CBH 1.84×, 2CBH 1.95×).
  - `rich-100k` 7-pair interleaved benchmarks: **1.36×–1.69×** speedup (exact SHA-256 `60fb20a5261a...`, RSS ratio `0.97×–1.00×`).
- **10M Resource Qualification (Reported Separately):**
  - Bounded streaming (10M games / 7.64 GB): `scan` 13.752 s (727k/s), `gzip` 60.239 s (166k/s), `zstd` 57.905 s (173k/s), `legal` 52.148 s (192k/s), `native_writer` 15.018 s (666k/s); ~2.5–3.7 MiB overhead.
  - Resident `pgnvault-driver` (`100k` measured): `1,497.1 B` live / `3,130.9 B` peak per game -> projected `13.94 GiB` live / `29.16 GiB` peak at 10M (not qualified at 10M on 16 GiB hosts).
- **Status:** **HOLD (pending completion of remaining 7/8 1M 7-pair cells, hosted ARM64/x86-64/macOS/Windows CI runs, independent review, and explicit owner approval; NO merge, tag, or publish).**
