# ADR 0002 — Provenance-separated research and measured selection

Status: Adopted as initial guardrail.

Prefer proven internal and permissive external reuse over writing from scratch where measurements justify it. Search broadly; neither a Rust-only search nor a short handpicked list is sufficient. Pin exact source, check license and ancestry, retain copyright and notices. Restricted or uncertain code is not an implementation source; black-box benchmarking is permitted under policy. Independent reviewer screens any clean-room handoff. Select implementation based on equal-work correctness, performance, memory, maintenance and license evidence, not repository popularity. A no-go decision is valid.
