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
- [ ] Meet primary numerical speed and no-regression gate; record raw samples, ratios, confidence intervals, CPU/RSS/allocation and all losses. If failed, enter HOLD. (7-pair `rich-100k` 6/6 PASS 1.36–1.69×; `1M cbh T=1 mmap` +21.1% [20.3%, 21.9%]; remaining 7/8 1M cells in progress.)
- [x] Requalify PgnVault 0.1 operational workloads and deferred 10M streaming/driver resource tier; document any unqualified feature/scale separately.
- [x] Verify core MSRV 1.88, driver MSRV 1.89 where applicable, dependency identity, platform tests, docs and clean archive consumers; explicitly escalate unavailable MSRV.
- [ ] Independent reviewer audits exact candidate; update changelog and bounded marketing claims from raw evidence only.
- [ ] Prepare version 0.2.0 packages and CI; seek explicit owner approval before tagging/publishing. Repin and independently qualify the downstream CBVault against published checksums before its later release.
