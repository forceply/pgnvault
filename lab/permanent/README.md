# Permanent laboratory (operational baseline; full admission pending)
The panel is a proposed workload-specific admission matrix, not a ranking.
The historical branch inventory records source locations, not provenance approval.
The gate consumes a frozen required-cell plan and normalized receipts. Exact output
digests and corpus identity must come from an independently produced plan, never
from the candidate. All required executions and rounds must pass; optional
challenge results do not substitute. The validator alone does not attest receipt
authenticity or establish independent builds, same-runner pairing or performance.
Restricted builds remain outside this lane pending Agent 4 review.

Historical corpus and event oracles apply to canonical exports only. P2 counters
do not establish P3 exact payloads; P4/P5 require move/position/branch identity.
Historical sharding excludes preparation and is not P8 native parallelism.
The legacy discovery workflow remains historical and must not be used for
permanent acceptance. No production dependency changes.

## P0 baseline calibration
`range_baseline.py` independently compiles the frozen historical CBVault splitter
twice. The canonical Lichess oracle defines ordered half-open ranges excluding
trailing ASCII whitespace. Output is a stream of little-endian u64 start/end pairs.
Only the hash-pinned canonical Lichess exports are admitted; this is not general
PGN boundary conformance. Six interleaved process rounds include input read,
serialization and output write. The repeatability result is descriptive, not a
frozen acceptance threshold. A2 is independently compiled in a different directory,
not copied from A. No candidate B exists yet. CI runs the 25K/100K cases on Linux
x64 and ARM64; artifact upload does not override execution failure.

## P2/P3 baseline calibration
The original event adapter is recovered from independently reviewed 46cb56b;
the original seven-counter adapter from 97ca6a4 is normalized to deterministic
JSON without its internal timing field. The canonical event oracle and eight
original hand-authored fixtures come from 69cd3de. Independent review receipts
are at 46cb56b:docs/research/permissive-review/README.md. No upstream code or
fixtures are vendored; the permissive header is checked out only for benchmark
builds and verified by SHA-256. P2 counts and P3 framed payloads are separate
contracts. P3 wall includes serialization of events and output writes, and must
not be compared to visitor-only or statistics throughput. Known minipgn
diagnostic and streaming limitations remain outside this canonical profile.

## Scale and challenge profiles
`corpora.json` freezes seven historical public corpus identities, with source
receipt pointers; inconsistent historical hashes are rejected during recovery.
The scale workflow adds rich, extreme and Lichess 1M on both Linux runner classes.
Rich/extreme native archives are exported by the historical pinned CBVault CLI;
the existing corpus preparation enforces archive and PGN hashes before measurement.
Only canonical export P0/P2/P3 contracts are ranked. The standard and smoke
corpora are manifest entries, not new measured cells.

The separately recovered `edge_observations.py` is a challenge probe, not a
required canonical comparator gate. It records proposed diagnostic/tolerance
expectations against minipgn; its zero exit denotes evidence collection only.
Known failures (including silent embedded NUL truncation) disqualify general
lossless/diagnostic claims. Exact numeric diagnostic exit codes are adapter
conventions, not a mandated production interface. Recovery behavior is not yet
specified. These observations must not be used to promote a parser.

## P4 pretokenized replay
The historical released GigaChess 0.5.1 crate and exact previously recorded Cargo
lock are used, not a current development head. Existing cross-engine receipts
from 49429740501 supply the expected standard mainline move-word digest for
25K/100K/rich. Both historical runner classes must agree before a digest is used.
Token extraction is independently reproduced and hash checked; preparation is
reported separately. The new whole-process profile includes reading tokens and
writing little-endian words, unlike historical internal-only timing. The legacy
ffff separator is valid here only because null moves are excluded. Do not extend
this framing to null-enabled workloads. The five original final-FEN fixtures
exercise standard replay, promotion, en passant, ordinary castling and Chess960.
They do not establish full-corpus final-position parity or general SAN validation.
No restricted comparator is rebuilt in this workflow.

## P5 pretokenized variation replay
The historical cross-engine run 49497072618 supplies exact move/branch digests
for 100K, rich and extreme. Both runner architectures must agree. The
historical marker format excludes null moves; a separate tagged framing
(0 + little-endian u16 move, 1 open, 2 close, 3 game end) is verified by an
original null-move fixture. The tagged projection now passes full-corpus checks on both Linux architectures; see the current core matrix.
A nested/sibling fixture checks full FEN after moves and each restoration.
Neither profile verifies annotation attachment, arbitrary FEN-rooted trees,
full-corpus position identity, or end-to-end parsing. Only numeric historical
receipts and dependency lock metadata are recovered, not restricted source.

## P1/P7 external streaming baseline
Disservin is checked out at the frozen pin and generated header hash, only for
benchmark builds. The original adapter uses public visitor callbacks; no upstream
code or tests enter the repo. P1 emits Event/White/Black/Result raw tag payloads in
source order, game delimiters, and requests skip at startMoves. P7 emits ordered
mainline SAN lines (annotation suffixes stripped), verified against historical
token digests. File input and zstd streaming through a pipe are separate profiles.
The pipe includes decoder and parser wall time, but RSS is not concurrent
aggregate memory. Archive creation is separate; decompressed bytes are checked
before timing. Neither profile claims general-PGN diagnostics, arbitrary chunk
boundaries, bounded-memory conformance, or equivalent annotation processing.

## P6/P8 native export
The frozen CBVault CLI exports both CBH and 2CBH public fixtures to stdout.
The native manifest supplies the expected byte-exact PGN digest. All native
members are checked before and after the measurements, with their descriptor
used as the paired-run corpus identity. A/A2 are independent builds with one
worker; B uses the exact A binary with up to four workers. The comparison is
worker scaling, not a new implementation. Whole-process wall includes opening
the database, internal scheduling, formatting, ordered output and I/O.
Archive acquisition and verified extraction are separately timed once;
they are not part of warm export latency. This is native parallel *writing*,
not native parallel PGN parsing. P8 parser scheduling remains unqualified.
No private or commercial native files are used.

## Timing epoch correction
Receipts without `timing_epoch` used CPython's timeout-enabled POSIX wait loop,
which backs off to 50 ms polling intervals. Exact output and exit observations
remain valid, but these wall timings are descriptive historical observations,
not admissible regression thresholds or speedup claims. The blocking-wait-v2
runner delegates deadline enforcement to GNU timeout and uses blocking wait.
It includes supervisor startup overhead. Fresh calibration is mandatory for all
performance claims, including native writer scaling. Never mix timing epochs.

## Q0 classic query baseline
The pinned historical CBVault CLI executes ChessDB expressions through its
native query session. An independently written canonical PGN tag scan computes
exact ordered dense classic CBH IDs, checked against the frozen public export
digest. Profiles cover all three result classes, compound year/result, first
32 IDs and byte-exact retrieval of the first 16 games. Page output checks IDs
only, not total count diagnostics. Whole-process timings include database open.
No inference of 2CBH slot mapping, warm native session latency, current
dependency approval, position/material queries, opening explorer or cache
qualification is made.

## Q1/Q2 predicate qualification
The original benchmark-only oracle uses the independent Disservin board API,
at the same externally pinned header as P1/P7. It replays canonical standard
mainlines and evaluates square occupancy, consecutive-position persistence,
queen counts, white doubled pawns, and an AND of independently witnessed
position/material predicates. Exact ordered native IDs are checked in classic
CBH only. This is partial Q1/Q2 qualification: fragments are not exact full
positions, and transposition, variations, alternative/mirrored pieces,
FEN roots and broader material/pawn semantics remain open. The oracle is not
production code. No external library is vendored.

## Q3 root explorer and preliminary prepared lifecycle
The original adapter calls the published ChessDB opening count, statistics
and rows interfaces through the frozen CBVault checkout. A/A2 are ordinary
execution and B uses the same A binary with a prepared handle. All return
the same root continuation count and score buckets, and the first two
25-row ID-sorted pages (ID, ply, continuation). An independent standard-root
oracle derives the moves2 first move from the 20 legal initial moves, and
scores from verified canonical PGN tags. It does not use the candidate engine.
Both preparation and subsequent use are inside the measured B process;
preflight records preparation time and retained bytes separately. This is
not full Q3/Q4 coverage: rating aggregates, sparse/transposed targets,
ranked non-ID pages, cache invalidation, disk persistence, reopening and
amortization require additional profiles.

The e90cf90 query runs failed before measurement due to local variable
shadowing in the harness. c7a7563 fixes the error and adds a regression test;
the earlier passing Q0 receipts remain valid only for their original revision.

## Proposed promotion policy and hardened receipt validation

The gate now rejects extra rows, missing/duplicate/out-of-range round identities,
plans with fewer than five rounds, boolean exits, and mismatches in any planned
field. Current timing-epoch receipts also bind the complete plan digest, runner
environment, executable hashes, and round execution order. Legacy receipts
retain correctness-only interpretation; changing or omitting their epoch never
makes them eligible for performance promotion.

The proposed policy in performance_policy.py requires the blocking-wait-v2
epoch and at least six matched rounds. Its practical difference floor is a
factor of 1.05; the comparison threshold is the greater of that floor and
maximum observed absolute A/A2 paired log ratio. If A/A2 disagreement exceeds
a factor of 1.15 in any round, repeat the measurement. B must beat both baseline
rebuilds in every round by the threshold to receive a directional improvement
label; regression is symmetric. All other cases are inconclusive. A single
group never establishes a promoted performance result. Independent repeat on
the same frozen workload, environment class and build policy is mandatory,
as are reviewer approval and mandatory correctness, RSS and coverage gates.
These thresholds are proposed engineering choices, not statistically calibrated
confidence bounds or owner-approved policy. An opening-specific independent-repeat gate is implemented below; general candidate repeat admission remains open. Process-level RSS is not aggregate pipeline memory.

PERFORMANCE-AUDIT.json is a snapshot applying this proposed policy to all
permanent receipt groups retained at this checkpoint. Historical cross-engine
reports are not counted as current paired groups. There are 126 groups / 1,584
executions with no receipt validation failures, of which 66 groups are legacy
correctness-only. Among the 60 current groups, 46 are calibration-only, 13
require repeat due to observed noise, and one rich x64 root explorer group
shows a directional prepared-execution benefit requiring independent repeat.
No performance promotion has been made.

### Independent repeat gate (opening-explorer profile)
The repeat gate compares two distinct successful hosted run IDs, equal frozen
plans, runner class, machine class and harness identities, identical stable
build receipts, complete current-epoch parity, and the same directional
outcome. The caller must obtain run metadata and harness/host identity from
verified hosted evidence; the gate is not a hosted API attestation verifier.
The opening profile now records separate wrapper hashes and normalized
invocations, and checks wrappers, Rust binaries and native members after
measurement. Absolute wrapper paths may vary across hosts, so wrapper hashes
bind the individual run rather than cross-run build identity. Older opening
receipts do not contain this binding and are not repeat-admissible. This is
deliberately conservative; differing binary hashes also require investigation.
The gate is scoped to this wrapper-based prepared opening profile, not a
general promotion or release authorization. The coverage ledger records all
outstanding workload families and cross-cutting requirements.

## Additional core correctness checks
The tagged variation stream now has an untimed full-corpus projection check
against the independent historical null-free move/branch digest, with exact
counts and frame-size validation. Both independent rebuilds must pass.
Three original FEN-rooted tree fixtures check promotion alternatives,
en-passant restoration and both Chess960 castling sides. The Chess960
fixture uses HA input rights and checks the historical API's KQ normalized
output for the specific a/h-rook position, not general lossless FEN spelling.
Null framing has a separate hand-authored fixture. No annotation attachment
or unrestricted FEN-root corpus coverage is claimed.

The Disservin refill-capacity challenge varies nominal buffer capacities and
closing-comment offsets, comparing selected-header and SAN projections on
stdin. Local 28/42 checks passed; all 14 failures were in the 4096-capacity
configuration (process terminated). That configuration's supported status is
unverified. Preserve all observations as challenge evidence, not a ranked
profile or a proof of arbitrary incremental chunk boundaries. Default parser
capacity remains unchanged. The full challenge intentionally returns failure.

## Operator quick start (permanent entry point)

From the repository root, Python 3 with the standard library is sufficient
for retained evidence validation on Linux, Windows and macOS.

    python3 -B lab/permanent/lab.py check
    python3 -B lab/permanent/lab.py list
    python3 -B lab/permanent/lab.py audit --out /tmp/core-audit.json

The check command runs the test suite and independently enumerated frozen
62-group evidence matrix. Missing/invalid records fail CI. The list command
prints stable group numbers for this checkpoint, not a competitive ranking.

To prepare a native candidate comparison once independently authorized:

    python3 -B lab/permanent/lab.py candidate-plan 1 pgnvault-native EXACT_COMMIT plan.json

The plan inherits the independent corpus and expected output hashes. Group
1 is the canonical 25K P0 x64 baseline. Choose another group for a different
profile. The plan does not build or approve source. Build A and A2 independently
from the selected pinned baseline and B from the authorized candidate revision,
using the same intended build policy. Preserve compiler/lock/flags/source
and executable digests. Provide a JSON commands map, e.g.
{"A":["/absolute/path/to/A"],"A2":["/absolute/path/to/A2"],"B":["/absolute/path/to/B"]}.
The runner appends the input path; supply any profile-specific arguments in
the arrays. Commands must be reviewed and point to trusted local executables.
Use separate executable paths, the exact frozen corpus (or token/archive
input for the selected profile), and a fresh output directory. Do not use
this entry point to access restricted source or private research.

    python3 -B lab/permanent/lab.py compare plan.json commands.json input.pgn receipt.json
    python3 -B lab/permanent/lab.py review plan.json receipt.json

Comparison requires Linux with GNU time and timeout. The CI self-tests
exercise actual subprocess success, wrong output, nonzero exit and deadline
failure; other operating systems execute the portable validation tests.
Do not treat a directional single-run report as acceptance. Independent
repeat, build attestation, resource gates, equivalent work and independent
review remain necessary. The generic compare command does not independently
attest that the supplied binaries came from the declared source pins.

For reproducible historical baselines use the permanent range, lexical,
stream, semantic, tree, rich, writer, query, predicates and opening workflows
via Actions workflow dispatch at an immutable lab revision; the workflow
files specify exact checkouts and toolchains. Retain raw JSON and CPU/build
receipts. The frozen checkpoint matrix is not a substitute for running a
new candidate or a new release head. The old broad discovery workflow
must not be used for promotion. See SYNTHESIS-LAB-SCOPE.md and the coverage
ledger for outstanding admission/implementation obligations.
