//! Zero-allocation single-pass byte-level PGN visitor (`P0`/`P2`/`P3`/`P4`).
//!
//! Provides both [`visit_pgn_bytes`] (resident `&[u8]`) and [`visit_pgn_reader`]
//! (true single-pass 64 KiB buffered streaming `io::Read` with ~2–3 MiB peak RSS)
//! without an intermediate `PartitionSummary`, `Vec<LexEvent>`, or chunk pre-scan.

use std::io::{self, Read};
use std::ops::ControlFlow;

use crate::fastscan::{
    CLS_ALPHA, CLS_DIGIT, CLS_DOLLAR, CLS_DOT, CLS_LBRACE, CLS_LBRACK, CLS_LPAREN, CLS_NON_ASCII,
    CLS_NUL, CLS_PERCENT, CLS_RPAREN, CLS_SEMI, CLS_STAR, CLS_SYM_NAG, CLS_WS, FAST_SAN_CONT_LUT,
    MOVETEXT_CLASS, TOKEN_DELIM_LUT, WS_LUT, find_brace_end_or_nul, find_nl_or_nul,
    find_p0_movetext_special_depth0, find_p0_movetext_special_nested, find_tag_outer_special,
    find_tag_quote_special, scan_tag_name, scan_token, skip_canonical_tag_block,
    split_symbolic_nag_bytes, symbolic_to_nag_bytes,
};
use crate::lex::{CommentStyle, parse_numeric_nag_digits};
use crate::policy::{
    BudgetDimension, ByteSpan, CoverageReport, Diagnostic, DiagnosticKind, GameTermination,
    ParseMode, RecordId, RecordStatus,
};
use crate::publisher::{PublisherAnnotation, PublisherDialect, charge_annotation};
use crate::scan::{ParseOptions, UTF8_BOM, match_termination_at};

/// Zero-allocation single-pass PGN visitor receiving borrowed `&[u8]` slices.
pub trait PgnVisitor {
    /// Return `false` to skip tag name/value extraction (still enforces NUL & structural validity).
    #[inline(always)]
    fn wants_tags(&self) -> bool {
        true
    }

    /// Return `false` to skip movetext tokenization (uses SWAR fast-skip to game termination).
    #[inline(always)]
    fn wants_movetext(&self) -> bool {
        true
    }

    /// Return `false` to ignore tokens inside RAV variations (still enforces depth/NUL/comments).
    #[inline(always)]
    fn wants_variations(&self) -> bool {
        true
    }

    /// Called when a new game record begins.
    #[inline(always)]
    fn begin_game(&mut self, _id: RecordId) -> ControlFlow<()> {
        ControlFlow::Continue(())
    }

    /// Called for each tag pair `[Name "Value"]` with raw (un-unescaped) value bytes.
    #[inline(always)]
    fn tag(&mut self, _name: &[u8], _raw_value: &[u8]) -> ControlFlow<()> {
        ControlFlow::Continue(())
    }

    /// Called once when transitioning from tags into movetext.
    #[inline(always)]
    fn begin_movetext(&mut self) -> ControlFlow<()> {
        ControlFlow::Continue(())
    }

    /// Called for each SAN token, with optional trailing symbolic NAG code (`1..=6`).
    #[inline(always)]
    fn san(&mut self, _san: &[u8], _symbolic_nag: Option<u8>) -> ControlFlow<()> {
        ControlFlow::Continue(())
    }

    /// Return `true` to receive [`PgnVisitor::move_number`] callbacks for move indicators
    /// (`1.`, `12...`, `...`). Defaults to `false` so fast skip/stats/replay visitors pay zero overhead.
    #[inline(always)]
    fn wants_move_numbers(&self) -> bool {
        false
    }

    /// Called for move-number indicator tokens (`1.`, `12...`, etc.) when
    /// [`PgnVisitor::wants_move_numbers`] returns `true`.
    #[inline(always)]
    fn move_number(&mut self, _raw: &[u8]) -> ControlFlow<()> {
        ControlFlow::Continue(())
    }

    /// Called for numeric (`$N`) or standalone symbolic NAGs (`u16` width under `NagPolicy::ExtendedU16`).
    #[inline(always)]
    fn nag(&mut self, _code: u16) -> ControlFlow<()> {
        ControlFlow::Continue(())
    }

    /// Called for brace `{...}` or semicolon `;...` comments with raw body bytes.
    #[inline(always)]
    fn comment(&mut self, _style: CommentStyle, _body: &[u8]) -> ControlFlow<()> {
        ControlFlow::Continue(())
    }

    /// Exact opt-in publisher token and its original decoded source span.
    /// The default implementation forwards canonical NAGs or typed raw comments
    /// through the existing semantic callbacks, so current visitors retain meaning.
    #[inline]
    fn publisher_annotation(
        &mut self,
        kind: PublisherAnnotation,
        raw: &[u8],
        _span: ByteSpan,
    ) -> ControlFlow<()> {
        match kind {
            PublisherAnnotation::Nag(code) => self.nag(code),
            PublisherAnnotation::Raw => self.comment(CommentStyle::Publisher, raw),
        }
    }

    /// Called on `(` entering a RAV.
    #[inline(always)]
    fn begin_variation(&mut self) -> ControlFlow<()> {
        ControlFlow::Continue(())
    }

    /// Called on `)` leaving a RAV.
    #[inline(always)]
    fn end_variation(&mut self) -> ControlFlow<()> {
        ControlFlow::Continue(())
    }

    /// Called when a game terminates or ends incomplete.
    #[inline(always)]
    fn end_game(&mut self, _id: RecordId, _status: RecordStatus) -> ControlFlow<()> {
        ControlFlow::Continue(())
    }
}

#[inline(never)]
fn validate_utf8_slow(
    bytes: &[u8],
    base_offset: u64,
    record_id: Option<RecordId>,
    mode: ParseMode,
    diagnostics: &mut Vec<Diagnostic>,
) -> Result<(), ()> {
    if std::str::from_utf8(bytes).is_ok() {
        return Ok(());
    }
    let mut i = 0usize;
    while i < bytes.len() {
        match std::str::from_utf8(&bytes[i..]) {
            Ok(_) => break,
            Err(e) => {
                i += e.valid_up_to();
                let err_len = e.error_len().unwrap_or(bytes.len() - i).max(1);
                diagnostics.push(Diagnostic {
                    record_id,
                    span: ByteSpan::new(base_offset + i as u64, base_offset + (i + err_len) as u64),
                    kind: DiagnosticKind::InvalidUtf8,
                    detail: "invalid UTF-8 byte sequence".into(),
                });
                if mode == ParseMode::Strict {
                    return Err(());
                }
                i += err_len;
            }
        }
    }
    Ok(())
}

/// Persistent state for chunk-invariant single-pass streaming (`visit_pgn_bytes` & `visit_pgn_reader`).
struct StreamState {
    next_record_id: u64,
    stream_offset: u64,
    rec_start_offset: u64,
    prev_byte: u8,
    bom_checked: bool,
    in_record: bool,
    in_movetext: bool,
    rec_had_error: bool,
    rec_had_unclosed: bool,
    pending_gap_error: bool,
    rav_depth: usize,
    tag_count: usize,
    move_count: usize,
    publisher_bytes: usize,
    fatal_stop: bool,
}

impl StreamState {
    #[inline]
    fn new() -> Self {
        Self {
            next_record_id: 0,
            stream_offset: 0,
            rec_start_offset: 0,
            prev_byte: b'\n',
            bom_checked: false,
            in_record: false,
            in_movetext: false,
            rec_had_error: false,
            rec_had_unclosed: false,
            pending_gap_error: false,
            rav_depth: 0,
            tag_count: 0,
            move_count: 0,
            publisher_bytes: 0,
            fatal_stop: false,
        }
    }

    /// Consume as many complete tokens/constructs as possible from `input`.
    ///
    /// When `IS_EOF == false`, any construct that reaches `input.len()` without its
    /// terminating delimiter causes the scanner to stop cleanly at that construct's
    /// start offset so the caller can shift only the small incomplete tail and refill.
    /// When `IS_EOF == true`, all remaining bytes are consumed and any open record is
    /// finalized; the `!IS_EOF` branches compile out completely for resident slices.
    #[inline]
    fn feed<const IS_EOF: bool, const DIALECT: bool, V: PgnVisitor>(
        &mut self,
        input: &[u8],
        options: &ParseOptions,
        dialect: Option<&PublisherDialect>,
        visitor: &mut V,
        report: &mut CoverageReport,
    ) -> usize {
        let total = input.len();
        let mut pos = 0usize;

        if !self.bom_checked {
            if !IS_EOF && total < 3 {
                return 0;
            }
            self.bom_checked = true;
            if total >= 3 && input[..3] == UTF8_BOM {
                pos = 3;
            }
        }

        let cancel = options.cancel.as_ref();
        let strict = options.parse_mode == ParseMode::Strict;
        let wants_tags = visitor.wants_tags();
        let wants_movetext = visitor.wants_movetext();
        let wants_vars = visitor.wants_variations();
        let wants_move_numbers = visitor.wants_move_numbers();
        let max_tag_name = options.budget.max_tag_name_bytes;
        let max_tag_val = options.budget.max_tag_value_bytes;
        let max_tags = options.budget.max_tags_per_record;
        let max_comment = options.budget.max_comment_bytes;
        let max_work_mem = options.budget.max_working_memory_bytes;
        let max_rav = options.budget.max_rav_depth;
        let max_moves = options.budget.max_moves_per_record;

        let stream_offset = self.stream_offset;
        let prev_byte = self.prev_byte;
        let mut next_record_id = self.next_record_id;
        let mut rec_start_offset = self.rec_start_offset;
        let mut in_record = self.in_record;
        let mut in_movetext = self.in_movetext;
        let mut rec_had_error = self.rec_had_error;
        let mut rec_had_unclosed = self.rec_had_unclosed;
        let mut pending_gap_error = self.pending_gap_error;
        let mut rav_depth = self.rav_depth;
        let mut tag_count = self.tag_count;
        let mut move_count = self.move_count;
        let mut publisher_bytes = self.publisher_bytes;
        let mut fatal_stop = self.fatal_stop;

        macro_rules! admit_publisher {
            ($tok:expr,$start:expr) => {
                if DIALECT && let Some(mark) = dialect.and_then(|p| p.classify($tok)) {
                    let span =
                        ByteSpan::new(stream_offset + $start as u64, stream_offset + pos as u64);
                    if $tok.len() > max_comment {
                        report.diagnostics.push(Diagnostic {
                            record_id: Some(RecordId(next_record_id)),
                            span,
                            kind: DiagnosticKind::BudgetExceeded(BudgetDimension::CommentBytes),
                            detail: "publisher annotation exceeds max_comment_bytes".into(),
                        });
                        report.error_records += 1;
                        fatal_stop = true;
                        break;
                    }
                    if !charge_annotation(&mut publisher_bytes, $tok.len(), max_work_mem) {
                        report.diagnostics.push(Diagnostic {
                            record_id: Some(RecordId(next_record_id)),
                            span,
                            kind: DiagnosticKind::BudgetExceeded(
                                BudgetDimension::WorkingMemoryBytes,
                            ),
                            detail: "publisher annotation budget exceeded".into(),
                        });
                        report.error_records += 1;
                        fatal_stop = true;
                        break;
                    }
                    if (rav_depth == 0 || wants_vars)
                        && visitor.publisher_annotation(mark, $tok, span).is_break()
                    {
                        report.observer_stopped = true;
                        fatal_stop = true;
                        break;
                    }
                    continue;
                }
            };
        }
        macro_rules! ensure_record_only {
            ($start_pos:expr) => {
                if !in_record {
                    in_record = true;
                    in_movetext = false;
                    rec_start_offset = stream_offset + ($start_pos as u64);
                    rec_had_error = pending_gap_error;
                    pending_gap_error = false;
                    rec_had_unclosed = false;
                    rav_depth = 0;
                    tag_count = 0;
                    move_count = 0;
                    if DIALECT {
                        publisher_bytes = 0;
                    }
                    if visitor.begin_game(RecordId(next_record_id)).is_break() {
                        report.observer_stopped = true;
                        fatal_stop = true;
                        break;
                    }
                }
            };
        }

        macro_rules! ensure_record_and_movetext {
            ($start_pos:expr) => {
                if !in_record {
                    in_record = true;
                    in_movetext = true;
                    rec_start_offset = stream_offset + ($start_pos as u64);
                    rec_had_error = pending_gap_error;
                    pending_gap_error = false;
                    rec_had_unclosed = false;
                    rav_depth = 0;
                    tag_count = 0;
                    move_count = 0;
                    if DIALECT {
                        publisher_bytes = 0;
                    }
                    if visitor.begin_game(RecordId(next_record_id)).is_break()
                        || visitor.begin_movetext().is_break()
                    {
                        report.observer_stopped = true;
                        fatal_stop = true;
                        break;
                    }
                } else if !in_movetext {
                    in_movetext = true;
                    if visitor.begin_movetext().is_break() {
                        report.observer_stopped = true;
                        fatal_stop = true;
                        break;
                    }
                }
            };
        }

        while pos < total {
            if let Some(c) = cancel
                && c.is_cancelled()
            {
                report.cancelled = true;
                report.diagnostics.push(Diagnostic {
                    record_id: in_record.then_some(RecordId(next_record_id)),
                    span: ByteSpan::new(stream_offset + pos as u64, stream_offset + pos as u64),
                    kind: DiagnosticKind::Cancelled,
                    detail: "cancelled via CancelToken".into(),
                });
                fatal_stop = true;
                break;
            }

            // Fast P0 entry: skip canonical tag block and transition straight into movetext skip
            // without bouncing through the outer MOVETEXT_CLASS dispatch twice per game.
            if !wants_tags
                && !wants_movetext
                && !in_record
                && cancel.is_none()
                && input[pos] == b'['
            {
                let (consumed, _, skipped) = skip_canonical_tag_block(&input[pos..], max_tags);
                if skipped > 0 {
                    in_record = true;
                    in_movetext = false;
                    rec_start_offset = stream_offset + pos as u64;
                    rec_had_error = pending_gap_error;
                    pending_gap_error = false;
                    rec_had_unclosed = false;
                    rav_depth = 0;
                    tag_count = skipped;
                    move_count = 0;
                    if DIALECT {
                        publisher_bytes = 0;
                    }
                    if visitor.begin_game(RecordId(next_record_id)).is_break() {
                        report.observer_stopped = true;
                        fatal_stop = true;
                        break;
                    }
                    pos += consumed;
                    while pos < total && (input[pos] == b'\n' || input[pos] == b'\r') {
                        pos += 1;
                    }
                    if pos >= total {
                        break;
                    }
                    let nb = input[pos];
                    if !WS_LUT[nb as usize] && !matches!(nb, b'[' | b'%' | b'{' | b';' | 0 | 0xEF) {
                        in_movetext = true;
                        if visitor.begin_movetext().is_break() {
                            report.observer_stopped = true;
                            fatal_stop = true;
                            break;
                        }
                    } else {
                        continue;
                    }
                }
            }

            // Fast SWAR skip when visitor does not want movetext (with inline O-O castling skip)
            if !wants_movetext && in_record && in_movetext {
                if rav_depth == 0 {
                    let mut ended_or_break = false;
                    loop {
                        let swar_start = pos;
                        pos += find_p0_movetext_special_depth0(&input[pos..]);
                        if pos >= total {
                            if !IS_EOF {
                                pos = total.saturating_sub(4).max(swar_start);
                            }
                            ended_or_break = true;
                            break;
                        }
                        if input[pos] == b'-' {
                            let prev_b = if pos >= 1 { input[pos - 1] } else { prev_byte };
                            // Fast reject castling (`O-O`, `O-O-O`) and non-result dashes (~65% of dashes)
                            if !matches!(prev_b, b'1' | b'0' | b'2') {
                                pos += 1;
                                continue;
                            }
                            if !IS_EOF && pos + 5 > total {
                                pos = pos.saturating_sub(4).max(swar_start);
                                ended_or_break = true;
                                break;
                            }
                            let term = if pos >= 1 && pos + 1 < total {
                                let prev = input[pos - 1];
                                let next = input[pos + 1];
                                let before_1 = if pos >= 2 { input[pos - 2] } else { prev_byte };
                                if prev == b'1'
                                    && next == b'0'
                                    && (stream_offset + (pos - 1) as u64 == rec_start_offset
                                        || TOKEN_DELIM_LUT[before_1 as usize])
                                    && (pos + 2 == total
                                        || TOKEN_DELIM_LUT[input[pos + 2] as usize])
                                {
                                    Some((GameTermination::WhiteWins, pos + 2))
                                } else if prev == b'0'
                                    && next == b'1'
                                    && (stream_offset + (pos - 1) as u64 == rec_start_offset
                                        || TOKEN_DELIM_LUT[before_1 as usize])
                                    && (pos + 2 == total
                                        || TOKEN_DELIM_LUT[input[pos + 2] as usize])
                                {
                                    Some((GameTermination::BlackWins, pos + 2))
                                } else if prev == b'2'
                                    && next == b'1'
                                    && pos >= 3
                                    && pos + 4 <= total
                                    && input[pos - 3] == b'1'
                                    && input[pos - 2] == b'/'
                                    && input[pos + 2] == b'/'
                                    && input[pos + 3] == b'2'
                                    && {
                                        let before_3 =
                                            if pos >= 4 { input[pos - 4] } else { prev_byte };
                                        stream_offset + (pos - 3) as u64 == rec_start_offset
                                            || TOKEN_DELIM_LUT[before_3 as usize]
                                    }
                                    && (pos + 4 == total
                                        || TOKEN_DELIM_LUT[input[pos + 4] as usize])
                                {
                                    Some((GameTermination::Draw, pos + 4))
                                } else {
                                    None
                                }
                            } else {
                                None
                            };
                            if let Some((marker, end_pos)) = term {
                                pos = end_pos;
                                let id = RecordId(next_record_id);
                                let status = if rec_had_error {
                                    report.error_records += 1;
                                    RecordStatus::RecoveredWithErrors(Some(marker))
                                } else {
                                    RecordStatus::Terminated(marker)
                                };
                                report.committed_records += 1;
                                next_record_id += 1;
                                in_record = false;
                                in_movetext = false;
                                rec_had_error = false;
                                rec_had_unclosed = false;
                                tag_count = 0;
                                move_count = 0;
                                if DIALECT {
                                    publisher_bytes = 0;
                                }
                                if visitor.end_game(id, status).is_break() {
                                    report.observer_stopped = true;
                                    fatal_stop = true;
                                    ended_or_break = true;
                                    break;
                                }
                                while pos < total && (input[pos] == b'\n' || input[pos] == b'\r') {
                                    pos += 1;
                                }
                                break;
                            }
                            pos += 1;
                            continue;
                        }
                        break;
                    }
                    if ended_or_break {
                        break;
                    }
                    if !in_record || pos >= total {
                        continue;
                    }
                } else {
                    pos += find_p0_movetext_special_nested(&input[pos..]);
                    if pos >= total {
                        break;
                    }
                }
            }

            // Tight inner ASCII movetext loop at rav_depth == 0 when visitor wants movetext:
            // eliminates per-token outer-loop dispatch, cancel checks, and cold diagnostic code.
            if wants_movetext && in_record && in_movetext && rav_depth == 0 && cancel.is_none() {
                let limit = if IS_EOF {
                    total
                } else {
                    total.saturating_sub(16)
                };
                let mut rem_moves = max_moves.saturating_sub(move_count);
                let mut moves_done = 0usize;
                let mut stopped = false;
                while pos < limit {
                    let b = input[pos];
                    if b == b' ' || b == b'\n' || b == b'\r' {
                        pos += 1;
                        continue;
                    }
                    if b.is_ascii_alphabetic() {
                        if rem_moves == 0 {
                            break;
                        }
                        let start = pos;
                        let mut p = pos + 1;
                        while p < total && FAST_SAN_CONT_LUT[input[p] as usize] {
                            p += 1;
                        }
                        if (!IS_EOF && p >= total)
                            || (p < total && (input[p] == 0 || input[p] >= 0x80))
                        {
                            break;
                        }
                        // Route admitted alphabetic annotations to the common outer
                        // classifier. All ordinary SAN stays on the tight loop.
                        if DIALECT
                            && dialect.is_some_and(|d| d.classify(&input[start..p]).is_some())
                        {
                            break;
                        }
                        let last = input[p - 1];
                        let (san_bytes, sym_nag) = if last == b'!' || last == b'?' {
                            split_symbolic_nag_bytes(&input[start..p])
                        } else {
                            (&input[start..p], None)
                        };
                        moves_done += 1;
                        rem_moves -= 1;
                        pos = p;
                        if visitor.san(san_bytes, sym_nag).is_break() {
                            stopped = true;
                            break;
                        }
                        if pos < total && input[pos] == b' ' {
                            pos += 1;
                        }
                        continue;
                    }
                    if b.is_ascii_digit() {
                        let mut p = pos + 1;
                        while p < total && input[p].is_ascii_digit() {
                            p += 1;
                        }
                        if p < total && input[p] == b'.' {
                            p += 1;
                            while p < total && input[p] == b'.' {
                                p += 1;
                            }
                            if !IS_EOF && p >= total {
                                break;
                            }
                            let mn_start = pos;
                            pos = p;
                            if wants_move_numbers
                                && visitor.move_number(&input[mn_start..p]).is_break()
                            {
                                stopped = true;
                                break;
                            }
                            if pos < total && input[pos] == b' ' {
                                pos += 1;
                            }
                            continue;
                        }
                        break;
                    }
                    break;
                }
                move_count += moves_done;
                if stopped {
                    report.observer_stopped = true;
                    fatal_stop = true;
                    break;
                }
                if pos >= total {
                    break;
                }
            }

            let b = input[pos];

            // When skipping movetext, transition immediately to the SWAR skip loop on any
            // non-structural movetext byte so the first token is never tokenized.
            if !wants_movetext
                && !in_movetext
                && !WS_LUT[b as usize]
                && !matches!(b, b'[' | b'%' | b'{' | b';' | 0 | 0xEF)
            {
                ensure_record_and_movetext!(pos);
                continue;
            }

            match MOVETEXT_CLASS[b as usize] {
                CLS_WS => {
                    pos += 1;
                }
                CLS_ALPHA => {
                    let start = pos;
                    let (rel, non_ascii) = scan_token(&input[pos + 1..]);
                    let end = pos + 1 + rel;
                    if !IS_EOF && end >= total {
                        pos = start;
                        break;
                    }
                    ensure_record_and_movetext!(start);
                    pos = end;
                    if pos < total && input[pos] == 0 {
                        report.diagnostics.push(Diagnostic {
                            record_id: Some(RecordId(next_record_id)),
                            span: ByteSpan::new(
                                stream_offset + pos as u64,
                                stream_offset + pos as u64 + 1,
                            ),
                            kind: DiagnosticKind::NulByte,
                            detail: "NUL byte in token".into(),
                        });
                        report.error_records += 1;
                        fatal_stop = true;
                        break;
                    }
                    let tok = &input[start..pos];
                    if non_ascii
                        && validate_utf8_slow(
                            tok,
                            stream_offset + start as u64,
                            Some(RecordId(next_record_id)),
                            options.parse_mode,
                            &mut report.diagnostics,
                        )
                        .is_err()
                    {
                        report.error_records += 1;
                        fatal_stop = true;
                        break;
                    }
                    admit_publisher!(tok, start);
                    move_count += 1;
                    if move_count > max_moves {
                        report.diagnostics.push(Diagnostic {
                            record_id: Some(RecordId(next_record_id)),
                            span: ByteSpan::new(
                                stream_offset + start as u64,
                                stream_offset + pos as u64,
                            ),
                            kind: DiagnosticKind::BudgetExceeded(BudgetDimension::MovesPerRecord),
                            detail: "move count exceeds max_moves_per_record".into(),
                        });
                        report.error_records += 1;
                        fatal_stop = true;
                        break;
                    }
                    if rav_depth == 0 || wants_vars {
                        let (san_bytes, sym_nag) = split_symbolic_nag_bytes(tok);
                        if visitor.san(san_bytes, sym_nag).is_break() {
                            report.observer_stopped = true;
                            fatal_stop = true;
                            break;
                        }
                    }
                    // Skip the single space separating almost every SAN token from the next
                    if pos < total && input[pos] == b' ' {
                        pos += 1;
                    }
                }
                CLS_DIGIT => {
                    let start = pos;
                    if !IS_EOF && start + 8 > total {
                        pos = start;
                        break;
                    }
                    // Fast path (~97% of digit tokens): move numbers like `1.`, `12.`, `34...`
                    let mut end = start + 1;
                    while end < total && input[end].is_ascii_digit() {
                        end += 1;
                    }
                    if !IS_EOF && end >= total {
                        pos = start;
                        break;
                    }
                    if end >= total || input[end] == b'.' || TOKEN_DELIM_LUT[input[end] as usize] {
                        while end < total && input[end] == b'.' {
                            end += 1;
                        }
                        if !IS_EOF && end >= total {
                            pos = start;
                            break;
                        }
                        ensure_record_and_movetext!(start);
                        pos = end;
                        if wants_move_numbers
                            && (rav_depth == 0 || wants_vars)
                            && visitor.move_number(&input[start..end]).is_break()
                        {
                            report.observer_stopped = true;
                            fatal_stop = true;
                            break;
                        }
                        if pos < total && input[pos] == b' ' {
                            pos += 1;
                        }
                        continue;
                    }

                    // Only check termination markers when followed by `-` or `/` (`1-0`, `0-1`, `1/2-1/2`)
                    if rav_depth == 0
                        && (input[end] == b'-' || input[end] == b'/')
                        && let Some((marker, len)) = match_termination_at(input, start)
                    {
                        ensure_record_and_movetext!(start);
                        pos = start + len;
                        let id = RecordId(next_record_id);
                        let status = if rec_had_error {
                            report.error_records += 1;
                            RecordStatus::RecoveredWithErrors(Some(marker))
                        } else {
                            RecordStatus::Terminated(marker)
                        };
                        report.committed_records += 1;
                        next_record_id += 1;
                        in_record = false;
                        in_movetext = false;
                        rec_had_error = false;
                        rec_had_unclosed = false;
                        tag_count = 0;
                        move_count = 0;
                        if DIALECT {
                            publisher_bytes = 0;
                        }
                        if visitor.end_game(id, status).is_break() {
                            report.observer_stopped = true;
                            fatal_stop = true;
                            break;
                        }
                        continue;
                    }

                    let (rel, non_ascii) = scan_token(&input[end..]);
                    end += rel;
                    if !IS_EOF && end >= total {
                        pos = start;
                        break;
                    }
                    ensure_record_and_movetext!(start);
                    pos = end;
                    if pos < total && input[pos] == 0 {
                        report.diagnostics.push(Diagnostic {
                            record_id: Some(RecordId(next_record_id)),
                            span: ByteSpan::new(
                                stream_offset + pos as u64,
                                stream_offset + pos as u64 + 1,
                            ),
                            kind: DiagnosticKind::NulByte,
                            detail: "NUL byte in token".into(),
                        });
                        report.error_records += 1;
                        fatal_stop = true;
                        break;
                    }
                    let tok = &input[start..pos];
                    if non_ascii
                        && validate_utf8_slow(
                            tok,
                            stream_offset + start as u64,
                            Some(RecordId(next_record_id)),
                            options.parse_mode,
                            &mut report.diagnostics,
                        )
                        .is_err()
                    {
                        report.error_records += 1;
                        fatal_stop = true;
                        break;
                    }
                    if rav_depth > 0 && matches!(tok, b"1-0" | b"0-1" | b"1/2-1/2") {
                        continue;
                    }
                    move_count += 1;
                    if move_count > max_moves {
                        report.diagnostics.push(Diagnostic {
                            record_id: Some(RecordId(next_record_id)),
                            span: ByteSpan::new(
                                stream_offset + start as u64,
                                stream_offset + pos as u64,
                            ),
                            kind: DiagnosticKind::BudgetExceeded(BudgetDimension::MovesPerRecord),
                            detail: "move count exceeds max_moves_per_record".into(),
                        });
                        report.error_records += 1;
                        fatal_stop = true;
                        break;
                    }
                    if rav_depth == 0 || wants_vars {
                        let (san_bytes, sym_nag) = split_symbolic_nag_bytes(tok);
                        if visitor.san(san_bytes, sym_nag).is_break() {
                            report.observer_stopped = true;
                            fatal_stop = true;
                            break;
                        }
                    }
                }
                CLS_DOT => {
                    let start = pos;
                    let mut end = pos + 1;
                    while end < total && input[end] == b'.' {
                        end += 1;
                    }
                    if !IS_EOF && end >= total {
                        pos = start;
                        break;
                    }
                    ensure_record_and_movetext!(start);
                    pos = end;
                    if wants_move_numbers
                        && (rav_depth == 0 || wants_vars)
                        && visitor.move_number(&input[start..end]).is_break()
                    {
                        report.observer_stopped = true;
                        fatal_stop = true;
                        break;
                    }
                }
                CLS_STAR => {
                    ensure_record_and_movetext!(pos);
                    pos += 1;
                    if rav_depth == 0 {
                        let id = RecordId(next_record_id);
                        let status = if rec_had_error {
                            report.error_records += 1;
                            RecordStatus::RecoveredWithErrors(Some(GameTermination::Star))
                        } else {
                            RecordStatus::Terminated(GameTermination::Star)
                        };
                        report.committed_records += 1;
                        next_record_id += 1;
                        in_record = false;
                        in_movetext = false;
                        rec_had_error = false;
                        rec_had_unclosed = false;
                        tag_count = 0;
                        move_count = 0;
                        if DIALECT {
                            publisher_bytes = 0;
                        }
                        if visitor.end_game(id, status).is_break() {
                            report.observer_stopped = true;
                            fatal_stop = true;
                            break;
                        }
                    }
                }
                CLS_LBRACK => {
                    if in_record && in_movetext && rav_depth == 0 {
                        let id = RecordId(next_record_id);
                        report.diagnostics.push(Diagnostic {
                            record_id: Some(id),
                            span: ByteSpan::new(
                                stream_offset + pos as u64,
                                stream_offset + pos as u64,
                            ),
                            kind: DiagnosticKind::IncompleteRecord,
                            detail: "record ended before next tag without game termination marker"
                                .into(),
                        });
                        report.incomplete_records += 1;
                        report.committed_records += 1;
                        let status = if rec_had_error && !strict {
                            RecordStatus::RecoveredWithErrors(None)
                        } else {
                            RecordStatus::Incomplete
                        };
                        next_record_id += 1;
                        in_record = false;
                        in_movetext = false;
                        rec_had_error = false;
                        rec_had_unclosed = false;
                        tag_count = 0;
                        move_count = 0;
                        if DIALECT {
                            publisher_bytes = 0;
                        }
                        if visitor.end_game(id, status).is_break() {
                            report.observer_stopped = true;
                            fatal_stop = true;
                            break;
                        }
                    }

                    if !wants_tags {
                        // Fast-skip an entire block of consecutive canonical tag lines in one 8-byte SWAR pass.
                        if cancel.is_none() && tag_count < max_tags {
                            let (consumed, _, skipped) =
                                skip_canonical_tag_block(&input[pos..], max_tags - tag_count);
                            if skipped > 0 {
                                if !in_record {
                                    in_record = true;
                                    in_movetext = false;
                                    rec_start_offset = stream_offset + pos as u64;
                                    rec_had_error = pending_gap_error;
                                    pending_gap_error = false;
                                    rec_had_unclosed = false;
                                    rav_depth = 0;
                                    tag_count = 0;
                                    move_count = 0;
                                    if DIALECT {
                                        publisher_bytes = 0;
                                    }
                                    if visitor.begin_game(RecordId(next_record_id)).is_break() {
                                        report.observer_stopped = true;
                                        fatal_stop = true;
                                        break;
                                    }
                                }
                                tag_count += skipped;
                                pos += consumed;
                                while pos < total && (input[pos] == b'\n' || input[pos] == b'\r') {
                                    pos += 1;
                                }
                                if pos >= total || input[pos] != b'[' {
                                    continue;
                                }
                            }
                        }

                        let tag_start = pos;
                        let mut p = pos + 1;
                        let mut in_quote = false;
                        let mut closed = false;
                        let mut need_more = false;
                        while p < total {
                            if in_quote {
                                let (rel, _) = find_tag_quote_special(&input[p..]);
                                p += rel;
                                if p >= total {
                                    if !IS_EOF {
                                        need_more = true;
                                    }
                                    break;
                                }
                                match input[p] {
                                    0 => {
                                        report.error_records += 1;
                                        fatal_stop = true;
                                        break;
                                    }
                                    b'\\' => {
                                        if !IS_EOF && p + 1 >= total {
                                            need_more = true;
                                            break;
                                        }
                                        p += 1;
                                        if p < total {
                                            if input[p] == 0 {
                                                report.error_records += 1;
                                                fatal_stop = true;
                                                break;
                                            }
                                            p += 1;
                                        }
                                    }
                                    b'"' => {
                                        p += 1;
                                        // Canonical fast path: `"]` directly ends the tag!
                                        if p < total && input[p] == b']' {
                                            p += 1;
                                            closed = true;
                                            break;
                                        }
                                        in_quote = false;
                                    }
                                    b'\n' => {
                                        rec_had_error = true;
                                        rec_had_unclosed = true;
                                        p += 1;
                                        break;
                                    }
                                    _ => unreachable!(),
                                }
                            } else {
                                let rel = find_tag_outer_special(&input[p..]);
                                p += rel;
                                if p >= total {
                                    if !IS_EOF {
                                        need_more = true;
                                    }
                                    break;
                                }
                                match input[p] {
                                    0 => {
                                        report.error_records += 1;
                                        fatal_stop = true;
                                        break;
                                    }
                                    b'"' => {
                                        in_quote = true;
                                        p += 1;
                                    }
                                    b']' => {
                                        p += 1;
                                        closed = true;
                                        break;
                                    }
                                    b'\n' => {
                                        rec_had_error = true;
                                        rec_had_unclosed = true;
                                        p += 1;
                                        break;
                                    }
                                    _ => unreachable!(),
                                }
                            }
                        }
                        if fatal_stop {
                            break;
                        }
                        if need_more || (!IS_EOF && !closed && !rec_had_unclosed && p >= total) {
                            pos = tag_start;
                            break;
                        }
                        if !in_record {
                            in_record = true;
                            in_movetext = false;
                            rec_start_offset = stream_offset + tag_start as u64;
                            rec_had_error = pending_gap_error;
                            pending_gap_error = false;
                            rec_had_unclosed = false;
                            rav_depth = 0;
                            tag_count = 0;
                            move_count = 0;
                            if DIALECT {
                                publisher_bytes = 0;
                            }
                            if visitor.begin_game(RecordId(next_record_id)).is_break() {
                                report.observer_stopped = true;
                                fatal_stop = true;
                                break;
                            }
                        }
                        pos = p;
                        if !closed && strict {
                            report.incomplete_records += 1;
                            report.error_records += 1;
                            report.committed_records += 1;
                            in_record = false;
                            fatal_stop = true;
                            break;
                        }
                        tag_count += 1;
                        if tag_count > max_tags {
                            report.error_records += 1;
                            fatal_stop = true;
                            break;
                        }
                        if pos < total && input[pos] == b'\n' {
                            pos += 1;
                        }
                        continue;
                    }

                    // Full tag extraction (`wants_tags == true`):
                    // Tight 8-byte SWAR canonical loop for `[Name "Value"]\n` lines (~99.9% of tags).
                    if cancel.is_none() {
                        while pos < total && input[pos] == b'[' && tag_count < max_tags {
                            let ns = pos + 1;
                            if ns >= total || WS_LUT[input[ns] as usize] || input[ns] == b'"' {
                                break;
                            }
                            let (nrel, n_na) = scan_tag_name(&input[ns..]);
                            let ne = ns + nrel;
                            if n_na || ne - ns > max_tag_name || ne + 2 >= total {
                                break;
                            }
                            if input[ne] != b' ' || input[ne + 1] != b'"' {
                                break;
                            }
                            let vs = ne + 2;
                            let (vrel, v_na) = find_tag_quote_special(&input[vs..]);
                            let ve = vs + vrel;
                            if v_na
                                || ve - vs > max_tag_val
                                || ve + 1 >= total
                                || input[ve] != b'"'
                                || input[ve + 1] != b']'
                            {
                                break;
                            }
                            if !in_record {
                                in_record = true;
                                in_movetext = false;
                                rec_start_offset = stream_offset + pos as u64;
                                rec_had_error = pending_gap_error;
                                pending_gap_error = false;
                                rec_had_unclosed = false;
                                rav_depth = 0;
                                tag_count = 0;
                                move_count = 0;
                                if DIALECT {
                                    publisher_bytes = 0;
                                }
                                if visitor.begin_game(RecordId(next_record_id)).is_break() {
                                    report.observer_stopped = true;
                                    fatal_stop = true;
                                    break;
                                }
                            }
                            tag_count += 1;
                            pos = ve + 2;
                            if pos < total && input[pos] == b'\r' {
                                pos += 1;
                            }
                            if pos < total && input[pos] == b'\n' {
                                pos += 1;
                            }
                            if visitor.tag(&input[ns..ne], &input[vs..ve]).is_break() {
                                report.observer_stopped = true;
                                fatal_stop = true;
                                break;
                            }
                        }
                        if fatal_stop {
                            break;
                        }
                        while pos < total && (input[pos] == b'\n' || input[pos] == b'\r') {
                            pos += 1;
                        }
                        if pos >= total || input[pos] != b'[' {
                            continue;
                        }
                    }

                    let tag_start = pos;
                    let mut p = pos + 1;
                    while p < total && WS_LUT[input[p] as usize] {
                        p += 1;
                    }
                    if !IS_EOF && p >= total {
                        pos = tag_start;
                        break;
                    }
                    let name_start = p;
                    let (nrel, n_non_ascii) = scan_tag_name(&input[p..]);
                    p += nrel;
                    if !IS_EOF && p >= total {
                        pos = tag_start;
                        break;
                    }
                    let name_end = p;
                    if name_end - name_start > max_tag_name {
                        report.diagnostics.push(Diagnostic {
                            record_id: Some(RecordId(next_record_id)),
                            span: ByteSpan::new(
                                stream_offset + name_start as u64,
                                stream_offset + name_end as u64,
                            ),
                            kind: DiagnosticKind::BudgetExceeded(BudgetDimension::TagNameBytes),
                            detail: "tag name exceeds max_tag_name_bytes".into(),
                        });
                        report.error_records += 1;
                        fatal_stop = true;
                        break;
                    }
                    while p < total && WS_LUT[input[p] as usize] {
                        p += 1;
                    }
                    if !IS_EOF && p >= total {
                        pos = tag_start;
                        break;
                    }
                    if p >= total || input[p] != b'"' {
                        let mut end_p = p;
                        while end_p < total && input[end_p] != b']' && input[end_p] != b'\n' {
                            end_p += 1;
                        }
                        if !IS_EOF && end_p >= total {
                            pos = tag_start;
                            break;
                        }
                        if !in_record {
                            in_record = true;
                            in_movetext = false;
                            rec_start_offset = stream_offset + tag_start as u64;
                            rec_had_error = pending_gap_error;
                            pending_gap_error = false;
                            rec_had_unclosed = false;
                            rav_depth = 0;
                            tag_count = 0;
                            move_count = 0;
                            if DIALECT {
                                publisher_bytes = 0;
                            }
                            if visitor.begin_game(RecordId(next_record_id)).is_break() {
                                report.observer_stopped = true;
                                fatal_stop = true;
                                break;
                            }
                        }
                        report.diagnostics.push(Diagnostic {
                            record_id: Some(RecordId(next_record_id)),
                            span: ByteSpan::new(
                                stream_offset + tag_start as u64,
                                stream_offset + p as u64,
                            ),
                            kind: DiagnosticKind::MalformedTag,
                            detail: "missing '\"' in tag".into(),
                        });
                        rec_had_error = true;
                        if strict {
                            report.error_records += 1;
                            fatal_stop = true;
                            break;
                        }
                        if end_p < total && input[end_p] == b']' {
                            end_p += 1;
                        }
                        pos = end_p;
                        continue;
                    }
                    p += 1; // skip opening '"'
                    let val_start = p;
                    let mut closed = false;
                    let mut unescaped_len = 0usize;
                    let mut val_non_ascii = false;
                    let mut need_more = false;
                    while p < total {
                        let (rel, na) = find_tag_quote_special(&input[p..]);
                        val_non_ascii |= na;
                        unescaped_len += rel;
                        p += rel;
                        if p >= total {
                            if !IS_EOF {
                                need_more = true;
                            }
                            break;
                        }
                        match input[p] {
                            0 => {
                                report.diagnostics.push(Diagnostic {
                                    record_id: Some(RecordId(next_record_id)),
                                    span: ByteSpan::new(
                                        stream_offset + p as u64,
                                        stream_offset + p as u64 + 1,
                                    ),
                                    kind: DiagnosticKind::NulByte,
                                    detail: "NUL byte in tag value".into(),
                                });
                                report.error_records += 1;
                                fatal_stop = true;
                                break;
                            }
                            b'"' => {
                                closed = true;
                                break;
                            }
                            b'\\' => {
                                if !IS_EOF && p + 1 >= total {
                                    need_more = true;
                                    break;
                                }
                                p += 1;
                                if p < total {
                                    if input[p] == 0 {
                                        report.error_records += 1;
                                        fatal_stop = true;
                                        break;
                                    }
                                    val_non_ascii |= input[p] >= 0x80;
                                    unescaped_len += 1;
                                    p += 1;
                                }
                            }
                            b'\n' => break,
                            _ => unreachable!(),
                        }
                    }
                    if fatal_stop {
                        break;
                    }
                    if need_more {
                        if unescaped_len > max_tag_val {
                            report.error_records += 1;
                            fatal_stop = true;
                            break;
                        }
                        pos = tag_start;
                        break;
                    }
                    let val_end = p;
                    if !closed {
                        if !IS_EOF && p >= total {
                            pos = tag_start;
                            break;
                        }
                        if !in_record {
                            in_record = true;
                            in_movetext = false;
                            rec_start_offset = stream_offset + tag_start as u64;
                            rec_had_error = pending_gap_error;
                            pending_gap_error = false;
                            rec_had_unclosed = false;
                            rav_depth = 0;
                            tag_count = 0;
                            move_count = 0;
                            if DIALECT {
                                publisher_bytes = 0;
                            }
                            if visitor.begin_game(RecordId(next_record_id)).is_break() {
                                report.observer_stopped = true;
                                fatal_stop = true;
                                break;
                            }
                        }
                        rec_had_error = true;
                        rec_had_unclosed = true;
                        if strict {
                            report.incomplete_records += 1;
                            report.error_records += 1;
                            report.committed_records += 1;
                            in_record = false;
                            fatal_stop = true;
                            break;
                        }
                        if p < total && input[p] == b'\n' {
                            p += 1;
                        }
                        pos = p;
                        continue;
                    }
                    p += 1; // skip closing '"'
                    while p < total && WS_LUT[input[p] as usize] {
                        p += 1;
                    }
                    if !IS_EOF && p >= total {
                        pos = tag_start;
                        break;
                    }
                    if !in_record {
                        in_record = true;
                        in_movetext = false;
                        rec_start_offset = stream_offset + tag_start as u64;
                        rec_had_error = pending_gap_error;
                        pending_gap_error = false;
                        rec_had_unclosed = false;
                        rav_depth = 0;
                        tag_count = 0;
                        move_count = 0;
                        if DIALECT {
                            publisher_bytes = 0;
                        }
                        if visitor.begin_game(RecordId(next_record_id)).is_break() {
                            report.observer_stopped = true;
                            fatal_stop = true;
                            break;
                        }
                    }
                    if n_non_ascii
                        && validate_utf8_slow(
                            &input[name_start..name_end],
                            stream_offset + name_start as u64,
                            Some(RecordId(next_record_id)),
                            options.parse_mode,
                            &mut report.diagnostics,
                        )
                        .is_err()
                    {
                        report.error_records += 1;
                        fatal_stop = true;
                        break;
                    }
                    if val_non_ascii
                        && validate_utf8_slow(
                            &input[val_start..val_end],
                            stream_offset + val_start as u64,
                            Some(RecordId(next_record_id)),
                            options.parse_mode,
                            &mut report.diagnostics,
                        )
                        .is_err()
                    {
                        report.error_records += 1;
                        fatal_stop = true;
                        break;
                    }
                    if unescaped_len > max_tag_val {
                        report.error_records += 1;
                        fatal_stop = true;
                        break;
                    }
                    if p >= total || input[p] != b']' {
                        rec_had_error = true;
                        rec_had_unclosed = true;
                        pos = p;
                        if strict {
                            report.incomplete_records += 1;
                            report.error_records += 1;
                            report.committed_records += 1;
                            in_record = false;
                            fatal_stop = true;
                            break;
                        }
                        continue;
                    }
                    p += 1;
                    pos = p;
                    tag_count += 1;
                    if tag_count > max_tags {
                        report.error_records += 1;
                        fatal_stop = true;
                        break;
                    }
                    if visitor
                        .tag(&input[name_start..name_end], &input[val_start..val_end])
                        .is_break()
                    {
                        report.observer_stopped = true;
                        fatal_stop = true;
                        break;
                    }
                }
                CLS_LBRACE => {
                    let start = pos;
                    let body_start = pos + 1;
                    let (rel, non_ascii) = find_brace_end_or_nul(&input[body_start..]);
                    let body_end = body_start + rel;
                    if !IS_EOF && body_end >= total {
                        let inner_len = body_end - body_start;
                        if inner_len > max_comment {
                            report.diagnostics.push(Diagnostic {
                                record_id: Some(RecordId(next_record_id)),
                                span: ByteSpan::new(
                                    stream_offset + start as u64,
                                    stream_offset + body_end as u64,
                                ),
                                kind: DiagnosticKind::BudgetExceeded(BudgetDimension::CommentBytes),
                                detail: "comment exceeds max_comment_bytes".into(),
                            });
                            report.error_records += 1;
                            fatal_stop = true;
                            break;
                        }
                        if inner_len > max_work_mem {
                            report.diagnostics.push(Diagnostic {
                                record_id: Some(RecordId(next_record_id)),
                                span: ByteSpan::new(
                                    stream_offset + start as u64,
                                    stream_offset + body_end as u64,
                                ),
                                kind: DiagnosticKind::BudgetExceeded(
                                    BudgetDimension::WorkingMemoryBytes,
                                ),
                                detail: "comment exceeds max_working_memory_bytes".into(),
                            });
                            report.error_records += 1;
                            fatal_stop = true;
                            break;
                        }
                        pos = start;
                        break;
                    }
                    ensure_record_only!(start);
                    pos = body_end;
                    if pos < total && input[pos] == 0 {
                        report.error_records += 1;
                        fatal_stop = true;
                        break;
                    }
                    let closed = pos < total && input[pos] == b'}';
                    if closed {
                        pos += 1;
                    } else {
                        rec_had_error = true;
                        rec_had_unclosed = true;
                        if strict {
                            report.error_records += 1;
                            fatal_stop = true;
                            break;
                        }
                    }
                    let inner_len = body_end - body_start;
                    if inner_len > max_comment {
                        report.diagnostics.push(Diagnostic {
                            record_id: Some(RecordId(next_record_id)),
                            span: ByteSpan::new(
                                stream_offset + start as u64,
                                stream_offset + pos as u64,
                            ),
                            kind: DiagnosticKind::BudgetExceeded(BudgetDimension::CommentBytes),
                            detail: "comment exceeds max_comment_bytes".into(),
                        });
                        report.error_records += 1;
                        fatal_stop = true;
                        break;
                    }
                    if inner_len > max_work_mem {
                        report.diagnostics.push(Diagnostic {
                            record_id: Some(RecordId(next_record_id)),
                            span: ByteSpan::new(
                                stream_offset + start as u64,
                                stream_offset + pos as u64,
                            ),
                            kind: DiagnosticKind::BudgetExceeded(
                                BudgetDimension::WorkingMemoryBytes,
                            ),
                            detail: "comment exceeds max_working_memory_bytes".into(),
                        });
                        report.error_records += 1;
                        fatal_stop = true;
                        break;
                    }
                    if non_ascii
                        && validate_utf8_slow(
                            &input[body_start..body_end],
                            stream_offset + body_start as u64,
                            Some(RecordId(next_record_id)),
                            options.parse_mode,
                            &mut report.diagnostics,
                        )
                        .is_err()
                    {
                        report.error_records += 1;
                        fatal_stop = true;
                        break;
                    }
                    if wants_movetext
                        && (rav_depth == 0 || wants_vars)
                        && visitor
                            .comment(CommentStyle::Brace, &input[body_start..body_end])
                            .is_break()
                    {
                        report.observer_stopped = true;
                        fatal_stop = true;
                        break;
                    }
                }
                CLS_SEMI => {
                    let start = pos;
                    let body_start = pos + 1;
                    let (rel, non_ascii) = find_nl_or_nul(&input[body_start..]);
                    let end = body_start + rel;
                    if !IS_EOF && end >= total {
                        // A single trailing CR at a chunk boundary may belong to a CRLF
                        // line terminator whose LF arrives in the next chunk; exclude that
                        // provisional CR consistently with completed comment handling below.
                        let provisional_end = if end > body_start && input[end - 1] == b'\r' {
                            end - 1
                        } else {
                            end
                        };
                        let partial_len = provisional_end - body_start;
                        if partial_len > max_comment {
                            report.diagnostics.push(Diagnostic {
                                record_id: Some(RecordId(next_record_id)),
                                span: ByteSpan::new(
                                    stream_offset + start as u64,
                                    stream_offset + provisional_end as u64,
                                ),
                                kind: DiagnosticKind::BudgetExceeded(BudgetDimension::CommentBytes),
                                detail: "semicolon comment exceeds max_comment_bytes".into(),
                            });
                            report.error_records += 1;
                            fatal_stop = true;
                            break;
                        }
                        if partial_len > max_work_mem {
                            report.diagnostics.push(Diagnostic {
                                record_id: Some(RecordId(next_record_id)),
                                span: ByteSpan::new(
                                    stream_offset + start as u64,
                                    stream_offset + provisional_end as u64,
                                ),
                                kind: DiagnosticKind::BudgetExceeded(
                                    BudgetDimension::WorkingMemoryBytes,
                                ),
                                detail: "semicolon comment exceeds max_working_memory_bytes".into(),
                            });
                            report.error_records += 1;
                            fatal_stop = true;
                            break;
                        }
                        pos = start;
                        break;
                    }
                    ensure_record_only!(start);
                    pos = end;
                    if pos < total && input[pos] == 0 {
                        report.error_records += 1;
                        fatal_stop = true;
                        break;
                    }
                    let content_end = if pos > body_start && input[pos - 1] == b'\r' {
                        pos - 1
                    } else {
                        pos
                    };
                    let semi_len = content_end - body_start;
                    if semi_len > max_comment {
                        report.diagnostics.push(Diagnostic {
                            record_id: Some(RecordId(next_record_id)),
                            span: ByteSpan::new(
                                stream_offset + start as u64,
                                stream_offset + content_end as u64,
                            ),
                            kind: DiagnosticKind::BudgetExceeded(BudgetDimension::CommentBytes),
                            detail: "semicolon comment exceeds max_comment_bytes".into(),
                        });
                        report.error_records += 1;
                        fatal_stop = true;
                        break;
                    }
                    if semi_len > max_work_mem {
                        report.diagnostics.push(Diagnostic {
                            record_id: Some(RecordId(next_record_id)),
                            span: ByteSpan::new(
                                stream_offset + start as u64,
                                stream_offset + content_end as u64,
                            ),
                            kind: DiagnosticKind::BudgetExceeded(
                                BudgetDimension::WorkingMemoryBytes,
                            ),
                            detail: "semicolon comment exceeds max_working_memory_bytes".into(),
                        });
                        report.error_records += 1;
                        fatal_stop = true;
                        break;
                    }
                    if non_ascii
                        && validate_utf8_slow(
                            &input[body_start..content_end],
                            stream_offset + body_start as u64,
                            Some(RecordId(next_record_id)),
                            options.parse_mode,
                            &mut report.diagnostics,
                        )
                        .is_err()
                    {
                        report.error_records += 1;
                        fatal_stop = true;
                        break;
                    }
                    if pos < total && input[pos] == b'\n' {
                        pos += 1;
                    }
                    if wants_movetext
                        && (rav_depth == 0 || wants_vars)
                        && visitor
                            .comment(CommentStyle::Semicolon, &input[body_start..content_end])
                            .is_break()
                    {
                        report.observer_stopped = true;
                        fatal_stop = true;
                        break;
                    }
                }
                CLS_LPAREN => {
                    ensure_record_and_movetext!(pos);
                    rav_depth += 1;
                    if rav_depth > max_rav {
                        report.error_records += 1;
                        fatal_stop = true;
                        break;
                    }
                    pos += 1;
                    if wants_movetext && wants_vars && visitor.begin_variation().is_break() {
                        report.observer_stopped = true;
                        fatal_stop = true;
                        break;
                    }
                }
                CLS_RPAREN => {
                    ensure_record_and_movetext!(pos);
                    if rav_depth == 0 {
                        rec_had_error = true;
                        if strict {
                            report.error_records += 1;
                            fatal_stop = true;
                            break;
                        }
                    } else {
                        rav_depth -= 1;
                    }
                    pos += 1;
                    if wants_movetext && wants_vars && visitor.end_variation().is_break() {
                        report.observer_stopped = true;
                        fatal_stop = true;
                        break;
                    }
                }
                CLS_DOLLAR => {
                    let start = pos;
                    let digits_start = pos + 1;
                    let mut end = digits_start;
                    while end < total && input[end].is_ascii_digit() {
                        end += 1;
                    }
                    if !IS_EOF && end >= total {
                        pos = start;
                        break;
                    }
                    ensure_record_and_movetext!(start);
                    pos = end;
                    if let Some(code) =
                        parse_numeric_nag_digits(&input[digits_start..pos], options.nag_policy)
                    {
                        if (rav_depth == 0 || wants_vars) && visitor.nag(code).is_break() {
                            report.observer_stopped = true;
                            fatal_stop = true;
                            break;
                        }
                    } else {
                        report.diagnostics.push(Diagnostic {
                            record_id: Some(RecordId(next_record_id)),
                            span: ByteSpan::new(
                                stream_offset + start as u64,
                                stream_offset + pos as u64,
                            ),
                            kind: DiagnosticKind::NagOverflow,
                            detail: "invalid or out-of-range numeric NAG".into(),
                        });
                        rec_had_error = true;
                        if strict {
                            report.error_records += 1;
                            fatal_stop = true;
                            break;
                        }
                    }
                }
                CLS_PERCENT => {
                    let at_line_start = if pos > 0 {
                        input[pos - 1] == b'\n'
                            || (stream_offset == 0 && pos == 3 && input[..3] == UTF8_BOM)
                    } else {
                        prev_byte == b'\n'
                    };
                    if at_line_start {
                        let start = pos;
                        let (rel, _) = find_nl_or_nul(&input[pos..]);
                        let end = pos + rel;
                        if !IS_EOF && end >= total {
                            pos = start;
                            break;
                        }
                        pos = end;
                        if pos < total && input[pos] == 0 {
                            if in_record {
                                report.error_records += 1;
                            }
                            fatal_stop = true;
                            break;
                        }
                        if pos < total && input[pos] == b'\n' {
                            pos += 1;
                        }
                        continue;
                    }
                    let start = pos;
                    let (rel, _) = scan_token(&input[pos + 1..]);
                    let end = pos + 1 + rel;
                    if !IS_EOF && end >= total {
                        pos = start;
                        break;
                    }
                    ensure_record_and_movetext!(start);
                    pos = end;
                    if (rav_depth == 0 || wants_vars)
                        && visitor.san(&input[start..pos], None).is_break()
                    {
                        report.observer_stopped = true;
                        fatal_stop = true;
                        break;
                    }
                }
                CLS_SYM_NAG => {
                    let start = pos;
                    let (rel, non_ascii) = scan_token(&input[pos + 1..]);
                    let end = pos + 1 + rel;
                    if !IS_EOF && end >= total {
                        pos = start;
                        break;
                    }
                    ensure_record_and_movetext!(start);
                    pos = end;
                    let tok = &input[start..pos];
                    if !non_ascii && let Some(code) = symbolic_to_nag_bytes(tok) {
                        if (rav_depth == 0 || wants_vars) && visitor.nag(u16::from(code)).is_break()
                        {
                            report.observer_stopped = true;
                            fatal_stop = true;
                            break;
                        }
                        continue;
                    }
                    if rav_depth == 0 || wants_vars {
                        let (san_bytes, sym_nag) = split_symbolic_nag_bytes(tok);
                        if visitor.san(san_bytes, sym_nag).is_break() {
                            report.observer_stopped = true;
                            fatal_stop = true;
                            break;
                        }
                    }
                }
                CLS_NUL => {
                    if in_record {
                        report.error_records += 1;
                    }
                    fatal_stop = true;
                    break;
                }
                CLS_NON_ASCII => {
                    if b == 0xEF {
                        if !IS_EOF && pos + 3 > total {
                            break;
                        }
                        if stream_offset + pos as u64 > 0
                            && pos + 3 <= total
                            && input[pos..pos + 3] == UTF8_BOM
                        {
                            if strict {
                                if in_record {
                                    report.error_records += 1;
                                }
                                fatal_stop = true;
                                break;
                            }
                            if in_record {
                                rec_had_error = true;
                            } else {
                                pending_gap_error = true;
                            }
                            pos += 3;
                            continue;
                        }
                    }
                    let start = pos;
                    let (rel, _) = scan_token(&input[pos + 1..]);
                    let end = pos + 1 + rel;
                    if !IS_EOF && end >= total {
                        pos = start;
                        break;
                    }
                    ensure_record_and_movetext!(start);
                    pos = end;
                    if validate_utf8_slow(
                        &input[start..pos],
                        stream_offset + start as u64,
                        Some(RecordId(next_record_id)),
                        options.parse_mode,
                        &mut report.diagnostics,
                    )
                    .is_err()
                    {
                        report.error_records += 1;
                        fatal_stop = true;
                        break;
                    }
                    admit_publisher!(&input[start..pos], start);
                    if DIALECT {
                        move_count += 1;
                        if move_count > max_moves {
                            report.diagnostics.push(Diagnostic {
                                record_id: Some(RecordId(next_record_id)),
                                span: ByteSpan::new(
                                    stream_offset + start as u64,
                                    stream_offset + pos as u64,
                                ),
                                kind: DiagnosticKind::BudgetExceeded(
                                    BudgetDimension::MovesPerRecord,
                                ),
                                detail: "move count exceeds max_moves_per_record".into(),
                            });
                            report.error_records += 1;
                            fatal_stop = true;
                            break;
                        }
                    }
                    if (rav_depth == 0 || wants_vars)
                        && visitor.san(&input[start..pos], None).is_break()
                    {
                        report.observer_stopped = true;
                        fatal_stop = true;
                        break;
                    }
                }
                _ => {
                    if matches!(b, b']' | b'}' | b'"') {
                        ensure_record_and_movetext!(pos);
                        let start = pos;
                        pos += 1;
                        report.diagnostics.push(Diagnostic {
                            record_id: Some(RecordId(next_record_id)),
                            span: ByteSpan::new(
                                stream_offset + start as u64,
                                stream_offset + pos as u64,
                            ),
                            kind: DiagnosticKind::UnexpectedDelimiter,
                            detail: format!("unexpected delimiter '{}'", b as char),
                        });
                        rec_had_error = true;
                        if strict {
                            report.error_records += 1;
                            fatal_stop = true;
                            break;
                        }
                        continue;
                    }
                    let start = pos;
                    let (rel, non_ascii) = scan_token(&input[pos + 1..]);
                    let end = pos + 1 + rel;
                    if !IS_EOF && end >= total {
                        pos = start;
                        break;
                    }
                    ensure_record_and_movetext!(start);
                    pos = end;
                    let tok = &input[start..pos];
                    if non_ascii
                        && validate_utf8_slow(
                            tok,
                            stream_offset + start as u64,
                            Some(RecordId(next_record_id)),
                            options.parse_mode,
                            &mut report.diagnostics,
                        )
                        .is_err()
                    {
                        report.error_records += 1;
                        fatal_stop = true;
                        break;
                    }
                    admit_publisher!(tok, start);
                    if DIALECT {
                        move_count += 1;
                        if move_count > max_moves {
                            report.diagnostics.push(Diagnostic {
                                record_id: Some(RecordId(next_record_id)),
                                span: ByteSpan::new(
                                    stream_offset + start as u64,
                                    stream_offset + pos as u64,
                                ),
                                kind: DiagnosticKind::BudgetExceeded(
                                    BudgetDimension::MovesPerRecord,
                                ),
                                detail: "move count exceeds max_moves_per_record".into(),
                            });
                            report.error_records += 1;
                            fatal_stop = true;
                            break;
                        }
                    }
                    if rav_depth == 0 || wants_vars {
                        let (san_bytes, sym_nag) = split_symbolic_nag_bytes(tok);
                        if visitor.san(san_bytes, sym_nag).is_break() {
                            report.observer_stopped = true;
                            fatal_stop = true;
                            break;
                        }
                    }
                }
            }
        }

        if IS_EOF && in_record && !fatal_stop {
            let id = RecordId(next_record_id);
            let _ = rec_had_unclosed;
            if rav_depth > 0 {
                report.diagnostics.push(Diagnostic {
                    record_id: Some(id),
                    span: ByteSpan::new(stream_offset + pos as u64, stream_offset + pos as u64),
                    kind: DiagnosticKind::UnclosedVariation,
                    detail: format!("{rav_depth} unclosed variation(s) at EOF"),
                });
                rec_had_error = true;
            }
            if rec_had_error {
                report.error_records += 1;
            }
            report.incomplete_records += 1;
            report.committed_records += 1;
            in_record = false;
            in_movetext = false;
            let status = if rec_had_error && !strict {
                RecordStatus::RecoveredWithErrors(None)
            } else {
                RecordStatus::Incomplete
            };
            let _ = visitor.end_game(id, status);
        }

        if pos > 0 {
            if !(stream_offset == 0 && pos == 3 && total >= 3 && input[..3] == UTF8_BOM) {
                self.prev_byte = input[pos - 1];
            }
            self.stream_offset = stream_offset + pos as u64;
        }
        self.next_record_id = next_record_id;
        self.rec_start_offset = rec_start_offset;
        self.in_record = in_record;
        self.in_movetext = in_movetext;
        self.rec_had_error = rec_had_error;
        self.rec_had_unclosed = rec_had_unclosed;
        self.pending_gap_error = pending_gap_error;
        self.rav_depth = rav_depth;
        self.tag_count = tag_count;
        self.move_count = move_count;
        if DIALECT {
            self.publisher_bytes = publisher_bytes;
        }
        self.fatal_stop = fatal_stop;

        pos
    }
}

/// Visit all games in a PGN byte slice in a single zero-allocation pass.
pub fn visit_pgn_bytes<V: PgnVisitor>(
    input: &[u8],
    options: &ParseOptions,
    visitor: &mut V,
) -> CoverageReport {
    visit_pgn_bytes_checked(input, options, visitor).0
}

/// Visit all games in a PGN byte slice, additionally returning `ended_clean` (`true` iff the
/// slice terminated outside any open record, variation, or fatal/pending error).
/// Used by speculative zero-pre-scan parallel workers to verify boundary validity.
pub fn visit_pgn_bytes_checked<V: PgnVisitor>(
    input: &[u8],
    options: &ParseOptions,
    visitor: &mut V,
) -> (CoverageReport, bool) {
    visit_pgn_bytes_impl::<false, V>(input, options, None, visitor)
}
/// Visit decoded bytes with an explicit publisher dialect.
pub fn visit_pgn_bytes_with_dialect<V: PgnVisitor>(
    input: &[u8],
    options: &ParseOptions,
    dialect: &PublisherDialect,
    visitor: &mut V,
) -> CoverageReport {
    visit_pgn_bytes_impl::<true, V>(input, options, Some(dialect), visitor).0
}
fn visit_pgn_bytes_impl<const DIALECT: bool, V: PgnVisitor>(
    input: &[u8],
    options: &ParseOptions,
    dialect: Option<&PublisherDialect>,
    visitor: &mut V,
) -> (CoverageReport, bool) {
    let mut state = StreamState::new();
    let mut report = CoverageReport::default();
    let _ = state.feed::<true, DIALECT, V>(input, options, dialect, visitor, &mut report);
    report.consumed_bytes = state.stream_offset;
    report.decoder_verified = !state.fatal_stop;
    let ended_clean = !state.in_record
        && state.rav_depth == 0
        && !state.fatal_stop
        && !state.pending_gap_error
        && !state.rec_had_error
        && report.incomplete_records == 0
        && report.error_records == 0
        && report.diagnostics.is_empty();
    (report, ended_clean)
}

/// Stream a PGN `io::Read` source in a true single pass using a 128 KiB refillable
/// buffer (~2–3 MiB peak RSS) with zero pre-scanning and zero per-token heap allocations.
pub fn visit_pgn_reader<R: Read, V: PgnVisitor>(
    reader: R,
    options: &ParseOptions,
    visitor: &mut V,
) -> io::Result<CoverageReport> {
    visit_pgn_reader_impl::<false, R, V>(reader, options, None, visitor)
}
/// Bounded rolling-window visitor with explicit publisher annotations.
pub fn visit_pgn_reader_with_dialect<R: Read, V: PgnVisitor>(
    reader: R,
    options: &ParseOptions,
    dialect: &PublisherDialect,
    visitor: &mut V,
) -> io::Result<CoverageReport> {
    visit_pgn_reader_impl::<true, R, V>(reader, options, Some(dialect), visitor)
}
fn visit_pgn_reader_impl<const DIALECT: bool, R: Read, V: PgnVisitor>(
    mut reader: R,
    options: &ParseOptions,
    dialect: Option<&PublisherDialect>,
    visitor: &mut V,
) -> io::Result<CoverageReport> {
    const INITIAL_CAP: usize = 128 * 1024;
    let max_buf = options
        .budget
        .max_working_memory_bytes
        .saturating_add(INITIAL_CAP);
    let mut buf = vec![0u8; INITIAL_CAP];
    let mut valid = 0usize;
    let mut state = StreamState::new();
    let mut report = CoverageReport::default();

    loop {
        if valid == buf.len() {
            if buf.len() >= max_buf {
                report.error_records += 1;
                report.decoder_verified = false;
                break;
            }
            let new_len = (buf.len() * 2).min(max_buf);
            buf.resize(new_len, 0);
        }

        let n = match reader.read(&mut buf[valid..]) {
            Ok(0) => 0,
            Ok(n) => n,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(e),
        };

        if n == 0 {
            let _ = state.feed::<true, DIALECT, V>(
                &buf[..valid],
                options,
                dialect,
                visitor,
                &mut report,
            );
            report.consumed_bytes = state.stream_offset;
            report.decoder_verified = !state.fatal_stop;
            break;
        }

        valid += n;
        let consumed =
            state.feed::<false, DIALECT, V>(&buf[..valid], options, dialect, visitor, &mut report);
        if state.fatal_stop {
            report.consumed_bytes = state.stream_offset;
            report.decoder_verified = false;
            break;
        }
        if consumed > 0 {
            let rem = valid - consumed;
            if rem > 0 {
                buf.copy_within(consumed..valid, 0);
            }
            valid = rem;
        }
    }

    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    struct ChunkReader<'a> {
        data: &'a [u8],
        pos: usize,
        chunk: usize,
    }

    impl<'a> Read for ChunkReader<'a> {
        fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
            if self.pos >= self.data.len() {
                return Ok(0);
            }
            let take = self.chunk.min(buf.len()).min(self.data.len() - self.pos);
            buf[..take].copy_from_slice(&self.data[self.pos..self.pos + take]);
            self.pos += take;
            Ok(take)
        }
    }

    #[derive(Default, Debug, PartialEq, Eq)]
    struct EventLog {
        games: u64,
        tags: Vec<(Vec<u8>, Vec<u8>)>,
        sans: Vec<(Vec<u8>, Option<u8>)>,
        nags: Vec<u16>,
        comments: Vec<(CommentStyle, Vec<u8>)>,
        vars_open: u64,
        vars_close: u64,
        statuses: Vec<RecordStatus>,
    }

    impl PgnVisitor for EventLog {
        fn begin_game(&mut self, _id: RecordId) -> ControlFlow<()> {
            self.games += 1;
            ControlFlow::Continue(())
        }
        fn tag(&mut self, name: &[u8], raw_value: &[u8]) -> ControlFlow<()> {
            self.tags.push((name.to_vec(), raw_value.to_vec()));
            ControlFlow::Continue(())
        }
        fn san(&mut self, san: &[u8], sym: Option<u8>) -> ControlFlow<()> {
            self.sans.push((san.to_vec(), sym));
            ControlFlow::Continue(())
        }
        fn nag(&mut self, code: u16) -> ControlFlow<()> {
            self.nags.push(code);
            ControlFlow::Continue(())
        }
        fn comment(&mut self, style: CommentStyle, body: &[u8]) -> ControlFlow<()> {
            self.comments.push((style, body.to_vec()));
            ControlFlow::Continue(())
        }
        fn begin_variation(&mut self) -> ControlFlow<()> {
            self.vars_open += 1;
            ControlFlow::Continue(())
        }
        fn end_variation(&mut self) -> ControlFlow<()> {
            self.vars_close += 1;
            ControlFlow::Continue(())
        }
        fn end_game(&mut self, _id: RecordId, status: RecordStatus) -> ControlFlow<()> {
            self.statuses.push(status);
            ControlFlow::Continue(())
        }
    }

    #[derive(Default, Debug, PartialEq, Eq)]
    struct SkipLog {
        statuses: Vec<RecordStatus>,
    }
    impl PgnVisitor for SkipLog {
        fn wants_tags(&self) -> bool {
            false
        }
        fn wants_movetext(&self) -> bool {
            false
        }
        fn wants_variations(&self) -> bool {
            false
        }
        fn end_game(&mut self, _id: RecordId, status: RecordStatus) -> ControlFlow<()> {
            self.statuses.push(status);
            ControlFlow::Continue(())
        }
    }

    #[test]
    fn streaming_visitor_is_chunk_size_invariant() {
        let sample = b"\xEF\xBB\xBF% leading escape\n[Event \"A \\\"B\\\"\"]\n[Result \"1/2-1/2\"]\n\n1. e4! e5 (1... c5 2. Nf3 1-0) 2. Nf3 {hello\nworld} Nc6 ; line comment\n3. O-O $15 1/2-1/2\n\n[Event \"G2\"]\n\n1. d4 d5 1-0\n\n[Event \"G3\"]\n\n1. c4 *\n\n1. g3 g6 0-1\n";
        let opts = ParseOptions::default();

        let mut expected_full = EventLog::default();
        let rep_full = visit_pgn_bytes(sample, &opts, &mut expected_full);
        assert!(rep_full.decoder_verified);
        assert_eq!(expected_full.games, 4);
        assert_eq!(
            expected_full.statuses,
            vec![
                RecordStatus::Terminated(GameTermination::Draw),
                RecordStatus::Terminated(GameTermination::WhiteWins),
                RecordStatus::Terminated(GameTermination::Star),
                RecordStatus::Terminated(GameTermination::BlackWins),
            ]
        );

        let mut expected_skip = SkipLog::default();
        let rep_skip = visit_pgn_bytes(sample, &opts, &mut expected_skip);
        assert!(rep_skip.decoder_verified);
        assert_eq!(expected_skip.statuses, expected_full.statuses);

        for chunk in [1usize, 2, 3, 4, 5, 7, 13, 31, 64, 4096] {
            let mut got_full = EventLog::default();
            let r = visit_pgn_reader(
                ChunkReader {
                    data: sample,
                    pos: 0,
                    chunk,
                },
                &opts,
                &mut got_full,
            )
            .unwrap();
            assert!(r.decoder_verified, "full failed at chunk={chunk}");
            assert_eq!(got_full, expected_full, "full mismatch at chunk={chunk}");

            let mut got_skip = SkipLog::default();
            let rs = visit_pgn_reader(
                ChunkReader {
                    data: sample,
                    pos: 0,
                    chunk,
                },
                &opts,
                &mut got_skip,
            )
            .unwrap();
            assert!(rs.decoder_verified, "skip failed at chunk={chunk}");
            assert_eq!(got_skip, expected_skip, "skip mismatch at chunk={chunk}");
        }

        // Verify exact Cursor::new streaming as well
        let mut got_cursor = EventLog::default();
        let rc = visit_pgn_reader(Cursor::new(sample.as_slice()), &opts, &mut got_cursor).unwrap();
        assert!(rc.decoder_verified);
        assert_eq!(got_cursor, expected_full);
    }
}
