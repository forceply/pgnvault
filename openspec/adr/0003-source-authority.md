# ADR 0003 — PGN source authority and optional acceleration

Status: Adopted as initial guardrail.

Ordinary PGN remains authoritative. Direct access must not require conversion or a persistent cache. Optional index/cache strategies are experiments, disposable and source-revision checked; no new durable binary database duplicating PlyByte. Distinguish streaming from seekable source capabilities. Preserve original bytes where promised, report unsupported or malformed input explicitly, and do not silently drop annotations or variation coverage. Index layout, packaging and mutation support are deferred.
