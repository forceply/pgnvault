# PgnVault Normative Freezes (Errata C2, C3, C4 & REQ-GC-01)

This document freezes the exact pre-implementation behavioral contracts required
by Independent Reviewer Errata `C2`–`C4` and Owner Decision `REQ-GC-01 (Option A)`
prior to implementing `pgnvault-core` profiles `P0`–`P8`.

## 1. Erratum C4(a) — `N01` Pre-record `%` and Non-Offset-0 BOM Gap Ownership
- **Offset-0 UTF-8 BOM (`0xEF 0xBB 0xBF`):** Owned exclusively by `leading_gap`
  (preceding `RecordId(0)`). Never duplicated into `RecordSpan.trimmed_range`,
  and always preserved verbatim by `PassthroughWriter` whole-file reconstruction.
- **Pre-record column-1 `%` escape lines & trivia:** Any column-1 `%...` escape
  lines (including immediately after an offset-0 BOM) and whitespace occurring
  before the first record's starting byte (`[` tag header or first movetext
  token of a tagless game) belong to `leading_gap`. They do NOT start a record
  and do NOT trigger `Incomplete`.
- **Non-offset-0 BOM (`0xEF 0xBB 0xBF` at decoded offset > 0):**
  - Never stripped as a leading file BOM.
  - Inside a comment or quoted tag value: ordinary UTF-8 bytes (`U+FEFF`), preserved.
  - Outside comments/quotes (inter-record gap or movetext): emits typed
    `DiagnosticKind::NonLeadingBom` at its exact byte span `[offset, offset + 3)`.
    In `ParseMode::Strict`, parsing stops with error; in `ParseMode::Tolerant`,
    those 3 bytes remain in the enclosing inter-record gap (never dropped from
    partition coverage) and the following record is stamped `RecoveredWithErrors`.
- **Lossless contiguous partition invariant:** `leading_gap.start == 0`, every
  adjacent `(preceding_gap, trimmed_range)` pair abuts without overlap or hole,
  and `trailing_gap.end == total_decoded_bytes`.

## 2. Erratum C4(b) — `N03` `variations` Entry Count & Incomplete-Record Counting
- **`variations` counter:** Counts each entered Recursive Annotation Variation
  (each matched `(` entry event), including both sibling RAVs and nested RAVs
  at any depth. Closing `)` does NOT double-increment `variations`.
- **`records` vs. `results` vs. incomplete/error counting:**
  - `StatsCounters.records` counts every structurally identified record (complete
    or incomplete).
  - `StatsCounters.results` counts only valid game-level termination markers
    (`1-0`, `0-1`, `1/2-1/2`, `*`) outside quotes, comments, `%` lines, and RAVs.
  - A syntactically complete record ending in `*` has
    `RecordStatus::Terminated(GameTermination::Star)`, increments `records` and
    `results`, and does **NOT** increment `CoverageReport.incomplete_records`.
  - A record terminating at EOF or a subsequent `[Tag` without a game-level
    termination marker has `RecordStatus::Incomplete`, increments `records` and
    `CoverageReport.incomplete_records`, does **NOT** increment `results`, and
    emits `DiagnosticKind::IncompleteRecord`.

## 3. Erratum C4(c) — `N04` Move-Number/Trivia Emission, `;` CRLF & `Tolerant` UTF-8
- **Move numbers & whitespace trivia:**
  - `LexMode::Normalized`: Move-number indicators (`1.`, `1...`, `12.`) and
    inter-token whitespace trivia are **omitted** from the normalized event stream.
    Symbolic NAG suffixes attached to SAN (e.g., `b3!?`) are split into
    `LexEvent::San("b3")` followed by `LexEvent::Nag { code: 5, .. }`.
  - `LexMode::Raw`: Move numbers are explicitly emitted as `LexEvent::MoveNumber`
    with exact source spans; SAN tokens preserve raw spelling (`b3!?`), tag values
    retain raw backslash escapes (`\"`, `\\`), and comment delimiters/newlines
    are preserved verbatim. Whitespace trivia between tokens is represented via
    inter-event span gaps (never synthesized).
- **`;` line-comment CRLF normalization:**
  - In `LexMode::Normalized`, `;` comments strip the leading `;` and exclude the
    terminating `\r\n` or `\n` line break; any internal `\r\n` inside `{...}`
    comments normalizes to `\n`, and inner whitespace follows `PreserveInner`.
  - In `LexMode::Raw`, the `;` comment span covers from `;` through the last byte
    before `\r\n` or `\n`, preserving raw content bytes verbatim; the line ending
    remains in source byte coverage for passthrough.
- **`Tolerant` invalid-UTF-8 handling & NUL rule:**
  - NUL (`0x00`) ALWAYS emits `DiagnosticKind::NulByte` and fails in BOTH
    `Strict` and `Tolerant` modes (zero silent acceptance).
  - Non-NUL invalid UTF-8 sequences (including truncated multibyte sequences split
    across chunk boundaries or ending at EOF):
    - `ParseMode::Strict`: emits `DiagnosticKind::InvalidUtf8` at the exact
      offending byte span and halts without fabricating output.
    - `ParseMode::Tolerant`: emits `DiagnosticKind::InvalidUtf8` at the exact
      byte span, replaces each maximal invalid subpart per WHATWG/Unicode U+FFFD
      substitution in decoded string projections (`DecodedTag`, normalized comments),
      never fabricates structural tokens (`[`, `]`, `{`, `}`, `(`, `)`, result),
      preserves original raw bytes in `Raw` slices, and stamps the record
      `RecordStatus::RecoveredWithErrors`.

## 4. Erratum C4(d) — `N05` Legal-Only EP Normalization & `[FEN]`-Without-`[SetUp "1"]`
- **Canonical logical position identity (`Board96` + legal-only EP):**
  - `gigachess =0.6.0` is the sole chess rules authority.
  - Canonical position identity for `N05` / `Board96` comparison clears the
    en-passant field (`byte[72] = NO_EP = 0xFF`, with refreshed Zobrist hash)
    whenever `Board::legal_en_passant()` is `None` (including both no adjacent
    enemy pawn and horizontally pinned EP captures where removing both pawns
    exposes the mover's king).
  - Positions with a genuinely legal EP capture retain `ep = legal_ep_square`.
- **`[FEN "..."]` without `[SetUp "1"]`:**
  - Per Edwards 1994 §9.7, a `[FEN]` tag requires `[SetUp "1"]`.
  - `ParseMode::Strict`: `[FEN "..."]` without `[SetUp "1"]` emits
    `DiagnosticKind::FenWithoutSetUp` and rejects the record.
  - `ParseMode::Tolerant`: emits `DiagnosticKind::FenWithoutSetUp`, honors the
    `[FEN]` starting position if valid, and marks the record `RecoveredWithErrors`.
  - `[SetUp "0"]` with `[FEN "..."]` is rejected in `Strict` and diagnosed in
    `Tolerant` identically; `[SetUp "1"]` without `[FEN]` emits `InvalidFen`.

## 5. Erratum C2 (N04) — Internal Symbolic NAG Ownership
- `pgnvault-core::nag::SYMBOLIC_NAGS` owns the 6-entry Edwards 1994 §10 table:
  `!` -> `$1`, `?` -> `$2`, `!!` -> `$3`, `??` -> `$4`, `!?` -> `$5`, `?!` -> `$6`.
- `pgnvault-core` has zero `chessdb` and zero `cbvault` dependency.

## 6. Erratum C3 (G06) — Pinned-Knight Disambiguation Fixture
- Canonical FEN: `4k3/8/8/1b6/8/3N4/2N5/5K2 w - - 0 1`.
- `Bb5` pins `Nd3` along the `b5-c4-d3-e2-f1` diagonal to `Kf1`.
- Both `Nb4` (`c2-b4`) and `Ne1` (`c2-e1`) are uniquely legal and therefore
  require no file/rank disambiguation under strict SAN rules.

## 7. REQ-GC-01 (Option A) — Strict Edwards 1994 SAN Contract
- Implemented directly in `pgnvault-core::san` over `gigachess =0.6.0` public
  `Board` / `attacks` / `bitboard` / `is_legal` primitives.
- Enforces strict Edwards 1994 SAN grammar (rejecting relaxed forms `0-0`, `OO`,
  `Pe4`, `e8Q`, `X`, `--`, `Z0` as `SanError::Malformed`), exact capture flag
  `x` (`SanError::Illegal` if `x` is present on a quiet move or omitted on a
  capture), disambiguation (`SanError::Ambiguous` when >= 2 legal moves match),
  and `SuffixPolicy` (`SanError::InvalidSuffix` checked after advancing via
  `play` / `play_checkered` / `make_move_checkered` + `check_mate_suffix`).

Current 0.4.1 release qualification intentionally repins the sole chess authority to published GigaChess 0.6.1. Historical normative 0.6.0 statements above remain historical; all current semantic fixtures and nominal identity guards rerun on the new exact dependency, with no chess-model change or alternate implementation.
