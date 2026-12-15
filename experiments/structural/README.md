# S0 — structural import boundary experiment (not public API)
Original implementation based on public PGN import grammar and independent generated fixtures; no imported external parser or tests. Two modes of one implementation: scalar string/comment seek and portable word-prefilter seek. Explicit byte-offset structural faults. Not a full grammar validator: tag contents, SAN, NAG values, UTF-8, result/tag consistency and legality are deferred. Leading/intergame trivia excluded; ranges plus source preserve gaps. Whole-input slice only; streaming, cancellation, bounded output and arbitrary chunk handling are open.

Compare against exact CBVault 0.6.0 splitter only on common-domain synthetic inputs with identical ordered ranges. New grammar cases are a separate correctness probe and not included in comparative timings. The paired harness rotates order, includes allocation and drop, excludes file read and untimed exact validation. One worker; 25K/100K/1M short plain/annotated plus 25K/100K synthetic 80-ply workloads. No claim of full PGN parser speed or production representativeness. Long inputs are synthetic repetitive legal moves and are not game-termination/draw adjudication evidence.

S0 is an experiment, not selection. No dependencies, production change, package release or code import. All OpenSpec gates remain open. Continue independently qualified provenance/competitive work.

## S1 successor
Adds a bulk ordinary-movetext scan to avoid token-by-token overhead while recognizing result tokens only at exact boundaries and returning to the shared structural state machine at special characters. Differential test against S0 on 20,000 deterministic mixed-token byte sequences plus all prior independent fixtures. The paired harness now rotates four implementations over twelve repetitions. S1 is experimental; no streaming, conformance, or adoption claim.

## S2 successor
Original SIMD byte-class experiment: SSSE3 and AArch64 NEON nibble lookups identify structural punctuation and candidate result punctuation; scalar tail/fallback and exact result-token validation. Runtime feature dispatch and bounded 16-byte unaligned loads; no overreads. Tests exhaust every byte at 64 positions and several start offsets, plus prior differential and independent cases. Benchmark five implementations in 15 rotated rounds. Safety review, cross-platform execution, longer corpus and representative data still required; no adoption.

## Real corpus qualification branch
Official Lichess CC0 exports (2013-01 and 2014-09), publisher counts 121,332 and 1,000,056; downloaded only on CI. Independently verify exact export layout, one Result tag per record, matching final result, and full archive count before generating first 25K/100K/1M range manifests. Record compressed and selected-byte SHA-256 receipts. This oracle is specific to the export layout, not general PGN conformance. No dataset redistribution in Git. No claim until actual receipts.
