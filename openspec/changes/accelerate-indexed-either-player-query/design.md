# Design and qualification

## Exact evidence, not a speed claim

Published registry crate `pgnvault-driver 0.4.1`, SHA-256
`a1dca9230f1374e5a11c6c2b6c3bae649837697a39dd40e94a9ee9471ab037fe`;
published facade 0.4.1 SHA-256
`0bed4ff62af3a0117c7fa5d99e603f692659e50c3696396fd46c043e7afb2dd1`.
The public main revision inspected is
`065c1c4c5d4261e866c5a2aa7caaabc3d756a194`, still version 0.4.1.
The hot-path source is unchanged at the relevant functions from the published driver.

The independent PlyBridge format suite admitted the PGN lane only after strict
canonical content, source order, counts and membership were verified; source
unchanged and disposable scratch cleaned. The query uses a *fresh disposable
PgnVault disk index, 24 indexed mainline plies, exact fallback, default hot-tree
threshold 32*, with index construction reported separately. These are
independently warmed query trials, not paired comparisons of libraries or equal
index construction. SI4 timings below explain practical opportunity, not a
promise that a small PgnVault patch will match another format.

| Corpus/workflow | PgnVault count median | PgnVault page median | ScidVault count median | ScidVault page median |
|---|---:|---:|---:|---:|
| Authored 100k, exact either player | 0.500590 s | 0.019237 s | 0.022711 s | 0.001596 s |
| Authored 100k, player + exact position | 0.353577 s | 0.018840 s | 0.031783 s | 0.001681 s |
| CC0 Lichess 50k, exact either player | 0.920594 s | 0.686855 s | 0.010169 s | 0.009406 s |
| CC0 Lichess 50k, player + exact position | 1.061270 s | 0.737831 s | 0.014593 s | 0.011278 s |

Exact corpus/receipt identities:

- Authored deterministic 100,000 legal standard-start mainlines, seven-tag
  roster, completed results, 23,106,592 bytes, SHA-256
  `4ffae8ec1a0a07ff7e81b3919c363bf6de0a7cc5f0ca7eb41540d2d46a16da45`.
  Receipt SHA-256
  `5315e4d7ca667d0160e00c035f07519df926dad899306ea7b572f1314a403350`.
  Player000: 1,563; conjunction: 1,168. Independent authored ordinal oracle
  SHA-256 `4e0daca8a9db77c8c605b0b781faa9ecf458148621fc65edf24f45470bd050a7`.
  Canonical logical digest `d6760f400ba4571f6619f215df87c8919d470d76b2a9d955ba96ae4edfcf9974`.
- 50,000 comment-free real games from Lichess January 2013 CC0 public archive,
  37,849,606 bytes, SHA-256
  `406a41e5f17b597f2cbc0b87d445bcd7de4097514ab490541adffaebd79a6b58`.
  Receipt SHA-256
  `fc28b858cccad563613eef4283ff726c45b4986f55006bf6297404c5c2597433`.
  Exact player BFG9k: 78 (0.156%); conjunction: 75. Logical digest
  `88c2b7ce151e50098eab72c707587849ba9951cdd5f92202cce2c9e7a9f16166`.
  Raw player counts 0.920594, 1.161306, 0.817193 seconds; page
  0.686855, 0.826147, 0.597005 seconds. Index preparation median not
  separately paired: this run reports 2.125038 s and 14,956,230 index bytes.

Retain source generation/provenance recipe and raw receipts in the qualification
lab; no actual game data is copied by this proposal. Invalid Brett real-data
writer lanes in that suite are not evidence about CBVault read performance.
No 10M extrapolation.

## Concrete hypothesis

In `crates/pgnvault-driver/src/disk_index.rs`:

- `DiskRecordEntry` stores `white_hash` and `black_hash` in its existing
  80-byte layout. `RecordIndexer::tag` already constructs these with
  `str_text_prefilter_hash`, which folds through ChessDB and maps missing STR
  strings to zero; duplicate/error/unparseable metadata and failed move/FEN
  indexing set `FLAG_HAS_NON_EXACT`.
- `collect_conjunctive_atoms` descends only `Expr::All`, emits atoms and
  ignores disjunctions. `CompiledPrefilter::compile` consequently binds
  direct White/Black/Event/Site exact atoms, but not
  `Any([Metadata(Text(White, Exact, name)), Metadata(Text(Black, Exact, name))])`.
  `CompiledEntryExpr` has no compiled name evaluator (hash equality is not
  proof of folded text equality).
- The common either-colour player expression, including conjunction with
  exact position, therefore misses the existing STR prefilter and proceeds
  to `load_indexed_record_from_entry` / full replay-plan evaluation across
  far more records than needed. Query-count and ID-page share prefilter paths.
  Position candidate pruning may reduce candidates independently, but is not
  a player predicate filter.

Hypothesis: a conservative positive exact player OR rejection will avoid
constructing/parsing/replaying many nonmatching records for sparse exact players, while retaining the same raw slice integrity checks and I/O initially. It may provide
small or no gains for dense players or non-exact files; measure rather than
claim guaranteed improvement.

## Candidate, narrow and internal

Compile only a positive conjunct in the enclosing expression tree of the
precise two-branch White/Black exact-text disjunction, either branch order.
Require a valid nonmissing exact needle and the *same folded text* (not merely
same fingerprint); disable the shortcut for empty/unknown sentinels and
unsupported or ambiguous shapes. Collect such conjuncts by traversing only
positive `All` nodes, never beneath `Not` or an unrelated `Any`. Retain
existing conjunct compilation and all eligibility checks. Only for authoritative exact disk entries, classify an impossible membership when **both** stored
name hashes differ from the needle hash. Do not reject before the original required raw slice checks. A hash equality is merely possible
membership; still load and evaluate the original ChessDB expression, preserving
three-valued semantics and hash collisions. Missing stored hashes cannot match
a validated nonmissing needle; uncertain records always use the original
fallback.

## Mandatory raw-slice integrity and opt-in scope

In the pinned driver, `load_indexed_record_from_entry` validates the PGN byte span and newly reads and checks the per-record `pgn_slice_hash` before constructing a playable record. The source SHA-256 is verified at open; `verify_pinned_integrity` verifies stamps and runtime content seals. A full per-query source hash applies only up to 512 KiB, with sampled/coarse/stamp checks for larger files. Consequently, a new OR early-out may not skip baseline raw-slice bounds/checksum verification, which could change detection of corruption in an unsampled, would-be rejected record.

The first candidate is an internal test-only opt-in A/B experiment (no public query option, feature or production default change). For proven nonmatches, retain the equivalent baseline raw byte read, span and per-record checksum verification, at the same point in evaluation and with the same error class/order. A bounded reusable scratch buffer is permitted within the existing record-byte budget. Only skip construction, parse or replay where index evidence and identical dialect/duplicate/error policies establish that no earlier construction/error observation can be lost. Otherwise use the unchanged full path. If safe nonmatch elimination cannot be established, keep the original evaluator even at the expense of speed.

True no-read rejection is a deferred experiment only, requiring separate proof of existing immutable-source/integrity contract and exact adversarial error and cancellation parity; never relax verification policy. See [experiment-plan.md](experiment-plan.md) for A/B/C lanes and source mutation cases.

Use existing bounded local compilation/scratch (small number of query
predicates, no per-record allocation, no unbounded postings build). Preserve
all non-exact fallback and snapshot-integrity checks, cancellation, and original
left-to-right error behavior; if any earlier error-producing condition or
index authority is not provably safe for rejection, use the unchanged path.
Prove the latter through malformed/duplicate/error-policy test cases before
admitting the optimization; no ignoring unparseable data for speed.
Do not alter index version, format, entry hashes or PGN source. Reopen
existing v0.4.1 indexes as well as fresh indexes in tests.

Experimental counters, only during qualification, must distinguish raw bytes/read/checksum checks from record construction/parse/replay calls. Candidate raw checks must match identical baseline work in the initial experiment, including early page termination and exact errors; reduction in construction/replay is the causal hypothesis. Compare candidate counts, p50/p95, CPU and allocations rather than assume this is the only cost. If scan/IO dominates after the minimal fix, retain evidence
and consider a separately proposed postings index only after a measured
need. Do not expand this change into arbitrary Boolean planner optimization.

## Correctness first, predeclared paired qualification

1. Establish source-only baseline exact release/main, immutable dependency
   graph and binary identities. Same source bytes, exact index config and
   same query shape, page size/order/limit, eligibility, independent oracle,
   and snapshot state. Test both count and complete ordered membership;
   first/last/boundary pages, exact fixed player on White only, Black only,
   either/both, no hit, dense/common and rare names. Verify canonical
   ordinal sequence and source-local IDs independently, not just totals.
2. Case/diacritic/folding semantics as ChessDB defines them; Unicode, escaped
   names, duplicate FirstWins/LastWins/ErrorOnDuplicate, whitespace, unknown
   sentinels, empty/invalid needles, hash collision (forced test seam),
   missing/uncertain fields, malformed SAN/FEN, cancellation and snapshot
   mutation (same-size changes to would-be rejected records outside sampled windows; malformed spans, raw checksum and exact error-order parity under small-full and large sampled/coarse seals). Nested `All` recognition, swapped branches, differing
   names/modes, unrelated `Any`, negative expression, earlier error and
   unsupported atoms. Candidate/baseline exact result AND error parity;
   no partial successful result.
3. Use the exact authored100k and CC0 real50k sources above. Fixed player
   queries plus rare/middle/common/absent, count and first-page, full-page
   membership verification outside timing, player-and-position query with
   the standard position after 1.e4. Same 24-ply index and fallback,
   same query/config both sides; include explicit full-mainline index and
   long position windows as secondary safeguards. Preserve pure Year,
   position, material, opening explorer and direct White/Black exact
   controls; include non-exact fallback and annotation/replay controls.
4. Qualify on predeclared 9 paired runs per primary workflow, one warmup
   each, alternating ABBA/BAAB order with fresh session, warmed same
   filesystem cache; disclose all raw measurements and p50/p95, CPU,
   raw-byte/checksum and construction/replay counters, RSS, exact source/output proof. Separate preparation
   times and cold/open measurements (no selective exclusion, GC forcing or
   timing different work). Use repeat A/A control if variance crosses
   threshold. Aim for >=2x median improvement in sparse player count and
   real first-page/conjunction workflows; this is a goal, not a claim.
   Require no material reproducible regression (>5% paired median not
   explained by A/A) in unaffected controls, no index storage growth
   and no notable memory increase. If not met, investigate or HOLD.
5. Full native tests and existing correctness/performance/strict OpenSpec
   gates, independently reviewed proof, exact consumer integration
   with PlyBridge candidate. Larger 1M/10M trials require separately
   budgeted resources; no extrapolation or publication from small tests.

No external restricted implementation source, private games, host paths or
credentials admitted. No external package changes or downstream migration
without qualified owner decision.
