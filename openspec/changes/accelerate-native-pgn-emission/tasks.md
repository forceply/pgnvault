## 1. Freeze architecture and evidence
- [x] Read ADRs, 0.1 release receipt, CBVault ADR-001/004 and companion proposal; preserve published artifacts and prior candidate.
- [x] Pin exact comparison SHAs, public corpora, independent semantic/byte oracles, profile requirements, numerical gate and benchmark methodology; record historical run results separately.
- [x] Audit CBVault MIT source admission, original notices, and dependency graph; freeze provenance ledger before porting.

## 2. Prototype and measure native writer
- [x] Profile old CBVault exact export by stage for classic and modern format and qualified primary workloads.
- [x] Build reusable borrowed emission/profile prototype with static dispatch and direct GigaChess facts; compare extracted implementation with old writer at identical bytes.
- [x] Evaluate fused plain mainline emission and safe deferred tag handling; keep generalized tree fallback for complex records.
- [x] Measure annotation/variation, metadata, buffering and scheduler options; retain only demonstrated improvements with exact behavior.
- [x] Verify no duplicate chess replay, mandatory ChessDB in core, pre-rendered PGN adapter or unbounded scratch.
- [x] Maintain canonical and passthrough contracts; use shared emitter where qualified; test special/invalid input and identical failure behavior.

## 3. Qualification and release preparation
- [x] Run exact 25k/100k/1M native comparison, worker/read-mode parity, independent deep annotation/variant checks, local authorized gold when available.
- [x] Meet primary numerical speed and no-regression gate; record raw samples, ratios, confidence intervals, CPU/RSS/allocation and all losses. If failed, enter HOLD. (Hosted 7-pair run `51977347213` / `51974577350`, 392 raw observations across 28 cells: x86-64 1M 4-cell geo −23.46% / 1.31×, 4/4 CI95 ≥ 5%; ARM64 1M 4-cell geo −30.22% / 1.43×, 4/4 CI95 ≥ 5%; rich-100k −33.48% to −51.47% up to 2.06×; max RSS +1.58%; 100% byte-identical SHA-256; 0 hot-path allocations verified by `native_writer_zero_alloc`.)
- [x] Requalify PgnVault 0.1 operational workloads and deferred 10M streaming/driver resource tier; document any unqualified feature/scale separately. (Run `51974525944`: 44/48 paired gates, 4 disclosed pure-skip `P0` losses unchanged from `0.1.0`; 10M bounded streaming qualified ~2.5–3.7 MiB overhead; resident `pgnvault-driver` remains 1M-qualified.)
- [x] Verify core MSRV 1.88, driver MSRV 1.89 where applicable, dependency identity, platform tests, docs and clean archive consumers; explicitly escalate unavailable MSRV.
- [ ] Independent reviewer audits exact candidate; update changelog and bounded marketing claims from raw evidence only. (Final docs/CHANGELOG/README reconciled; awaiting independent reviewer sign-off on exact final commit.)
- [ ] Prepare version 0.2.0 packages and CI; seek explicit owner approval before tagging/publishing. Repin and independently qualify the downstream CBVault against published checksums before its later release.
