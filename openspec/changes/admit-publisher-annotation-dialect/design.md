## Decision
Use one implementation-neutral token classification policy scoped to
standalone movetext tokens after normal tag/comment/RAV/result handling.
Two independent existing lexer engines (owned/borrowed) and incremental
bounded visitor must call the same classifier; avoid three independently
maintained code paths. Additive public entry points/config wrappers carry a
dialect object or enum through private implementation without adding required
fields to existing ParseOptions/ReplayConfig literals or changing existing
parse-mode enum semantics. Keep the default path specialized/no extra hot-loop
allocation. Exact design must be proven with API compatibility and paired gates.

Catalog admission: classify standard unambiguous evaluation aliases only after
documented NAG verification. Examples to qualify: =, +=, =+, +-, -+, +/-,
-/+, ∞, +/=, =/+, -, -/, ~, ⌓, □, N, D, Z and comma punctuation on standalone
marks. Ambiguous marks are preserved as raw annotation text; never guess a
numeric NAG. The spelling "quiet" is an example of a caller-supplied exact
word, not a default recognized term. Limit vocabulary and token length with
existing resource budgets; never silently accept arbitrary words. Ambiguous
input that could represent a malformed move stays an explicit error. "--",
Z0, numeric castling, results, move numbers, check suffix, tags and comments
retain current meanings. Don't strip or rewrite source prior to parsing.

Attach token to the correct preceding ply or branch-local before-move location
according to lexical context; tokens outside meaningful attachment are either
explicitly represented or diagnosed. Source bytes retain exact spans and
verbatim reconstruction independent of canonical output. Canonical output
emits normalized NAGs or validated brace comments while preserving meaning.
Resident/disk sessions must reject mismatched index policy; unchanged default
index fingerprints remain unchanged. Strict reject malformed unknown SAN even
when publisher marks are admitted; structural/semantic recovery diagnostics
remain distinct.

Evidence: isolated published 0.3.2 local probe (synthetic, no licensed corpus)
showed recovered eight plies for
`1. d4 d5 2. c4 e6 -/+ 3. Nc3 Nf6 =, quiet 4. Nf3 Be7`
but three SanMalformed diagnostics and no attached annotations. Six legal
plies survive `1. e4 e5 2. Nf3 Nc6 -+ 3. Bb5 a6` with lost mark.
Control `1. e4 Qz9 2. Nf3` is genuinely malformed and cannot be treated as an
annotation; the recovered line may truncate. Include these distinctions in
regressions. Existing APIs already admit numeric castling, legal null moves
when enabled, FEN starts, physical semicolon newlines and incomplete
movetext; preserve them. Test owned/borrowed/streaming parity across every
token split, strict and tolerant combinations, u16 bounds, resource/cancel
failure, deterministic native output and 100K/1M published baseline guardrail.
