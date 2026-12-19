//! Zero-allocation single-pass byte-level PGN visitor (`P0`/`P2`/`P3`/`P4`).
//!
//! Provides both [`visit_pgn_bytes`] (resident `&[u8]`) and [`visit_pgn_reader`]
//! (64 KiB buffered streaming `io::Read` with ~2 MiB peak RSS) without an
//! intermediate `PartitionSummary` or `Vec<LexEvent>` pass.

use std::io::{self, Read};
use std::ops::ControlFlow;

use crate::fastscan::{
    CLS_ALPHA, CLS_DIGIT, CLS_DOLLAR, CLS_DOT, CLS_LBRACE, CLS_LBRACK, CLS_LPAREN, CLS_NON_ASCII,
    CLS_NUL, CLS_PERCENT, CLS_RPAREN, CLS_SEMI, CLS_STAR, CLS_SYM_NAG, CLS_WS, MOVETEXT_CLASS,
    TOKEN_DELIM_LUT, WS_LUT, find_brace_end_or_nul, find_nl_or_nul,
    find_p0_movetext_special_depth0, find_tag_outer_special, find_tag_quote_special, scan_tag_name,
    scan_token, split_symbolic_nag_bytes, symbolic_to_nag_bytes,
};
use crate::lex::CommentStyle;
use crate::policy::{
    BudgetDimension, ByteSpan, CoverageReport, Diagnostic, DiagnosticKind, GameTermination,
    ParseMode, RecordId, RecordStatus,
};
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

    /// Called for numeric (`$N`) or standalone symbolic NAGs.
    #[inline(always)]
    fn nag(&mut self, _code: u8) -> ControlFlow<()> {
        ControlFlow::Continue(())
    }

    /// Called for brace `{...}` or semicolon `;...` comments with raw body bytes.
    #[inline(always)]
    fn comment(&mut self, _style: CommentStyle, _body: &[u8]) -> ControlFlow<()> {
        ControlFlow::Continue(())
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

#[inline(always)]
fn parse_u8_digits(bytes: &[u8]) -> Option<u8> {
    if bytes.is_empty() || bytes.len() > 3 {
        return None;
    }
    let mut v = 0u16;
    for &b in bytes {
        v = v * 10 + (b - b'0') as u16;
    }
    if v <= 255 { Some(v as u8) } else { None }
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

/// Visit all games in a PGN byte slice in a single zero-allocation pass.
pub fn visit_pgn_bytes<V: PgnVisitor>(
    input: &[u8],
    options: &ParseOptions,
    visitor: &mut V,
) -> CoverageReport {
    let mut report = CoverageReport::default();
    let total = input.len();
    let mut pos = 0usize;
    let bom_end = if input.len() >= 3 && input[..3] == UTF8_BOM {
        pos = 3;
        3
    } else {
        0
    };

    let cancel = options.cancel.as_ref();
    let strict = options.parse_mode == ParseMode::Strict;
    let wants_tags = visitor.wants_tags();
    let wants_movetext = visitor.wants_movetext();
    let wants_vars = visitor.wants_variations();
    let max_tag_name = options.budget.max_tag_name_bytes;
    let max_tag_val = options.budget.max_tag_value_bytes;
    let max_tags = options.budget.max_tags_per_record;
    let max_comment = options.budget.max_comment_bytes;
    let max_work_mem = options.budget.max_working_memory_bytes;
    let max_rav = options.budget.max_rav_depth;
    let max_moves = options.budget.max_moves_per_record;

    let mut next_record_id = 0u64;
    let mut in_record = false;
    let mut in_movetext = false;
    let mut rec_start = 0usize;
    let mut rec_had_error = false;
    let mut rec_had_unclosed = false;
    let mut pending_gap_error = false;
    let mut rav_depth = 0usize;
    let mut tag_count = 0usize;
    let mut move_count = 0usize;
    let mut fatal_stop = false;

    macro_rules! ensure_record_and_movetext {
        () => {
            if !in_record {
                in_record = true;
                in_movetext = true;
                rec_start = pos;
                rec_had_error = pending_gap_error;
                pending_gap_error = false;
                rec_had_unclosed = false;
                rav_depth = 0;
                tag_count = 0;
                move_count = 0;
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
                span: ByteSpan::new(pos as u64, pos as u64),
                kind: DiagnosticKind::Cancelled,
                detail: "cancelled via CancelToken".into(),
            });
            fatal_stop = true;
            break;
        }

        // Fast SWAR skip when visitor does not want movetext
        if !wants_movetext && in_record && in_movetext && rav_depth == 0 {
            pos += find_p0_movetext_special_depth0(&input[pos..]);
            if pos >= total {
                break;
            }
            let b = input[pos];
            if b == b'-' {
                if pos >= 1 && pos + 1 < total {
                    let prev = input[pos - 1];
                    let next = input[pos + 1];
                    let term = if prev == b'1'
                        && next == b'0'
                        && (pos - 1 == rec_start || TOKEN_DELIM_LUT[input[pos - 2] as usize])
                        && (pos + 2 == total || TOKEN_DELIM_LUT[input[pos + 2] as usize])
                    {
                        Some((GameTermination::WhiteWins, pos + 2))
                    } else if prev == b'0'
                        && next == b'1'
                        && (pos - 1 == rec_start || TOKEN_DELIM_LUT[input[pos - 2] as usize])
                        && (pos + 2 == total || TOKEN_DELIM_LUT[input[pos + 2] as usize])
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
                        && (pos - 3 == rec_start || TOKEN_DELIM_LUT[input[pos - 4] as usize])
                        && (pos + 4 == total || TOKEN_DELIM_LUT[input[pos + 4] as usize])
                    {
                        Some((GameTermination::Draw, pos + 4))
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
                        if visitor.end_game(id, status).is_break() {
                            report.observer_stopped = true;
                            fatal_stop = true;
                            break;
                        }
                        continue;
                    }
                }
                pos += 1;
                continue;
            }
        }

        let b = input[pos];
        match MOVETEXT_CLASS[b as usize] {
            CLS_WS => {
                pos += 1;
            }
            CLS_ALPHA => {
                ensure_record_and_movetext!();
                let start = pos;
                pos += 1;
                let (rel, non_ascii) = scan_token(&input[pos..]);
                pos += rel;
                if pos < total && input[pos] == 0 {
                    report.diagnostics.push(Diagnostic {
                        record_id: Some(RecordId(next_record_id)),
                        span: ByteSpan::new(pos as u64, (pos + 1) as u64),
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
                        start as u64,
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
                move_count += 1;
                if move_count > max_moves {
                    report.diagnostics.push(Diagnostic {
                        record_id: Some(RecordId(next_record_id)),
                        span: ByteSpan::new(start as u64, pos as u64),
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
            CLS_DIGIT => {
                ensure_record_and_movetext!();
                if rav_depth == 0
                    && let Some((marker, len)) = match_termination_at(input, pos)
                {
                    pos += len;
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
                    if visitor.end_game(id, status).is_break() {
                        report.observer_stopped = true;
                        fatal_stop = true;
                        break;
                    }
                    continue;
                }
                let start = pos;
                pos += 1;
                while pos < total && input[pos].is_ascii_digit() {
                    pos += 1;
                }
                if pos >= total || input[pos] == b'.' || TOKEN_DELIM_LUT[input[pos] as usize] {
                    while pos < total && input[pos] == b'.' {
                        pos += 1;
                    }
                    continue;
                }
                let (rel, non_ascii) = scan_token(&input[pos..]);
                pos += rel;
                if pos < total && input[pos] == 0 {
                    report.diagnostics.push(Diagnostic {
                        record_id: Some(RecordId(next_record_id)),
                        span: ByteSpan::new(pos as u64, (pos + 1) as u64),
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
                        start as u64,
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
                        span: ByteSpan::new(start as u64, pos as u64),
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
                ensure_record_and_movetext!();
                pos += 1;
                while pos < total && input[pos] == b'.' {
                    pos += 1;
                }
            }
            CLS_STAR => {
                ensure_record_and_movetext!();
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
                        span: ByteSpan::new(pos as u64, pos as u64),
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
                    if visitor.end_game(id, status).is_break() {
                        report.observer_stopped = true;
                        fatal_stop = true;
                        break;
                    }
                }
                if !in_record {
                    in_record = true;
                    in_movetext = false;
                    rec_start = pos;
                    rec_had_error = pending_gap_error;
                    pending_gap_error = false;
                    rec_had_unclosed = false;
                    rav_depth = 0;
                    tag_count = 0;
                    move_count = 0;
                    if visitor.begin_game(RecordId(next_record_id)).is_break() {
                        report.observer_stopped = true;
                        fatal_stop = true;
                        break;
                    }
                }

                let tag_start = pos;
                pos += 1;
                if !wants_tags {
                    // Fast SWAR skip over tag header
                    let mut in_quote = false;
                    let mut closed = false;
                    while pos < total {
                        if in_quote {
                            let (rel, _) = find_tag_quote_special(&input[pos..]);
                            pos += rel;
                            if pos >= total {
                                break;
                            }
                            match input[pos] {
                                0 => {
                                    report.error_records += 1;
                                    fatal_stop = true;
                                    break;
                                }
                                b'\\' => pos = (pos + 2).min(total),
                                b'"' => {
                                    in_quote = false;
                                    pos += 1;
                                }
                                b'\n' => {
                                    rec_had_error = true;
                                    rec_had_unclosed = true;
                                    pos += 1;
                                    break;
                                }
                                _ => unreachable!(),
                            }
                        } else {
                            let rel = find_tag_outer_special(&input[pos..]);
                            pos += rel;
                            if pos >= total {
                                break;
                            }
                            match input[pos] {
                                0 => {
                                    report.error_records += 1;
                                    fatal_stop = true;
                                    break;
                                }
                                b'"' => {
                                    in_quote = true;
                                    pos += 1;
                                }
                                b']' => {
                                    pos += 1;
                                    closed = true;
                                    break;
                                }
                                b'\n' => {
                                    rec_had_error = true;
                                    rec_had_unclosed = true;
                                    pos += 1;
                                    break;
                                }
                                _ => unreachable!(),
                            }
                        }
                    }
                    if fatal_stop {
                        break;
                    }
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
                    continue;
                }

                while pos < total && WS_LUT[input[pos] as usize] {
                    pos += 1;
                }
                let name_start = pos;
                let (nrel, n_non_ascii) = scan_tag_name(&input[pos..]);
                pos += nrel;
                let name_end = pos;
                if name_end - name_start > max_tag_name {
                    report.diagnostics.push(Diagnostic {
                        record_id: Some(RecordId(next_record_id)),
                        span: ByteSpan::new(name_start as u64, name_end as u64),
                        kind: DiagnosticKind::BudgetExceeded(BudgetDimension::TagNameBytes),
                        detail: "tag name exceeds max_tag_name_bytes".into(),
                    });
                    report.error_records += 1;
                    fatal_stop = true;
                    break;
                }
                if n_non_ascii
                    && validate_utf8_slow(
                        &input[name_start..name_end],
                        name_start as u64,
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
                while pos < total && WS_LUT[input[pos] as usize] {
                    pos += 1;
                }
                if pos >= total || input[pos] != b'"' {
                    report.diagnostics.push(Diagnostic {
                        record_id: Some(RecordId(next_record_id)),
                        span: ByteSpan::new(tag_start as u64, pos as u64),
                        kind: DiagnosticKind::MalformedTag,
                        detail: "missing '\"' in tag".into(),
                    });
                    rec_had_error = true;
                    if strict {
                        report.error_records += 1;
                        fatal_stop = true;
                        break;
                    }
                    while pos < total && input[pos] != b']' && input[pos] != b'\n' {
                        pos += 1;
                    }
                    if pos < total && input[pos] == b']' {
                        pos += 1;
                    }
                    continue;
                }
                pos += 1;
                let val_start = pos;
                let mut closed = false;
                let mut unescaped_len = 0usize;
                let mut val_non_ascii = false;
                while pos < total {
                    let (rel, na) = find_tag_quote_special(&input[pos..]);
                    val_non_ascii |= na;
                    unescaped_len += rel;
                    pos += rel;
                    if pos >= total {
                        break;
                    }
                    match input[pos] {
                        0 => {
                            report.diagnostics.push(Diagnostic {
                                record_id: Some(RecordId(next_record_id)),
                                span: ByteSpan::new(pos as u64, (pos + 1) as u64),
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
                            pos += 1;
                            if pos < total {
                                if input[pos] == 0 {
                                    report.error_records += 1;
                                    fatal_stop = true;
                                    break;
                                }
                                val_non_ascii |= input[pos] >= 0x80;
                                unescaped_len += 1;
                                pos += 1;
                            }
                        }
                        b'\n' => break,
                        _ => unreachable!(),
                    }
                }
                if fatal_stop {
                    break;
                }
                let val_end = pos;
                if !closed {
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
                    if pos < total && input[pos] == b'\n' {
                        pos += 1;
                    }
                    continue;
                }
                pos += 1;
                if val_non_ascii
                    && validate_utf8_slow(
                        &input[val_start..val_end],
                        val_start as u64,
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
                while pos < total && WS_LUT[input[pos] as usize] {
                    pos += 1;
                }
                if pos >= total || input[pos] != b']' {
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
                    continue;
                }
                pos += 1;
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
                ensure_record_and_movetext!();
                let start = pos;
                pos += 1;
                let body_start = pos;
                let (rel, non_ascii) = find_brace_end_or_nul(&input[pos..]);
                pos += rel;
                if pos < total && input[pos] == 0 {
                    report.error_records += 1;
                    fatal_stop = true;
                    break;
                }
                let body_end = pos;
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
                if inner_len > max_comment || inner_len > max_work_mem {
                    report.error_records += 1;
                    fatal_stop = true;
                    break;
                }
                if non_ascii
                    && validate_utf8_slow(
                        &input[body_start..body_end],
                        body_start as u64,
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
                let _ = start;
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
                ensure_record_and_movetext!();
                pos += 1;
                let body_start = pos;
                let (rel, non_ascii) = find_nl_or_nul(&input[pos..]);
                pos += rel;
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
                if content_end - body_start > max_comment {
                    report.error_records += 1;
                    fatal_stop = true;
                    break;
                }
                if non_ascii
                    && validate_utf8_slow(
                        &input[body_start..content_end],
                        body_start as u64,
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
                ensure_record_and_movetext!();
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
                ensure_record_and_movetext!();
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
                ensure_record_and_movetext!();
                pos += 1;
                let digits_start = pos;
                while pos < total && input[pos].is_ascii_digit() {
                    pos += 1;
                }
                if let Some(code) = parse_u8_digits(&input[digits_start..pos]) {
                    if (rav_depth == 0 || wants_vars) && visitor.nag(code).is_break() {
                        report.observer_stopped = true;
                        fatal_stop = true;
                        break;
                    }
                } else {
                    rec_had_error = true;
                    if strict {
                        report.error_records += 1;
                        fatal_stop = true;
                        break;
                    }
                }
            }
            CLS_PERCENT => {
                if pos == bom_end || input[pos - 1] == b'\n' {
                    let (rel, _) = find_nl_or_nul(&input[pos..]);
                    pos += rel;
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
                ensure_record_and_movetext!();
                let start = pos;
                pos += 1;
                let (rel, _) = scan_token(&input[pos..]);
                pos += rel;
                if (rav_depth == 0 || wants_vars)
                    && visitor.san(&input[start..pos], None).is_break()
                {
                    report.observer_stopped = true;
                    fatal_stop = true;
                    break;
                }
            }
            CLS_SYM_NAG => {
                ensure_record_and_movetext!();
                let start = pos;
                pos += 1;
                let (rel, non_ascii) = scan_token(&input[pos..]);
                pos += rel;
                let tok = &input[start..pos];
                if !non_ascii && let Some(code) = symbolic_to_nag_bytes(tok) {
                    if (rav_depth == 0 || wants_vars) && visitor.nag(code).is_break() {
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
                if b == 0xEF && pos > 0 && pos + 3 <= total && input[pos..pos + 3] == UTF8_BOM {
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
                ensure_record_and_movetext!();
                let start = pos;
                pos += 1;
                let (rel, _) = scan_token(&input[pos..]);
                pos += rel;
                if validate_utf8_slow(
                    &input[start..pos],
                    start as u64,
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
                if (rav_depth == 0 || wants_vars)
                    && visitor.san(&input[start..pos], None).is_break()
                {
                    report.observer_stopped = true;
                    fatal_stop = true;
                    break;
                }
            }
            _ => {
                ensure_record_and_movetext!();
                let start = pos;
                pos += 1;
                let (rel, non_ascii) = scan_token(&input[pos..]);
                pos += rel;
                let tok = &input[start..pos];
                if non_ascii
                    && validate_utf8_slow(
                        tok,
                        start as u64,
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

    if in_record && !fatal_stop {
        let id = RecordId(next_record_id);
        let _ = rec_had_unclosed;
        report.incomplete_records += 1;
        report.committed_records += 1;
        let _ = visitor.end_game(id, RecordStatus::Incomplete);
    }

    report.consumed_bytes = pos as u64;
    report.decoder_verified = !fatal_stop;
    report
}

/// Stream a PGN `io::Read` source in bounded 64 KiB chunks into [`PgnVisitor`],
/// maintaining ~2 MiB peak RSS by processing complete game batches in-place.
pub fn visit_pgn_reader<R: Read, V: PgnVisitor>(
    mut reader: R,
    options: &ParseOptions,
    visitor: &mut V,
) -> io::Result<CoverageReport> {
    const CHUNK_SIZE: usize = 64 * 1024;
    let mut buf = Vec::with_capacity(CHUNK_SIZE * 2);
    let mut tmp = vec![0u8; CHUNK_SIZE];
    let mut report = CoverageReport::default();
    let mut is_first_chunk = true;

    loop {
        let n = match reader.read(&mut tmp) {
            Ok(0) => 0,
            Ok(n) => n,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(e),
        };
        if n > 0 {
            buf.extend_from_slice(&tmp[..n]);
        }

        if n == 0 {
            if !buf.is_empty() {
                let sub = visit_pgn_bytes(&buf, options, visitor);
                report.consumed_bytes += sub.consumed_bytes;
                report.committed_records += sub.committed_records;
                report.incomplete_records += sub.incomplete_records;
                report.error_records += sub.error_records;
                report.cancelled |= sub.cancelled;
                report.observer_stopped |= sub.observer_stopped;
                report.diagnostics.extend(sub.diagnostics);
                report.decoder_verified = sub.decoder_verified;
            } else {
                report.decoder_verified = true;
            }
            break;
        }

        // Find the last safe game boundary `\n\n[` (outside any open `{...}` or `(...)`)
        // or fall back to keeping the buffer if no boundary has arrived yet.
        let mut split_at = None;
        if buf.len() >= 4 {
            // Quick backward search for "\n\n[" or "\r\n\r\n[" — verified by counting
            // unbalanced `{` / `(` from the start of the buffer only when needed.
            // Even safer: locate the last occurrence of b"\n\n[" and verify brace/paren
            // balance on the prefix via SWAR only if `{` or `(` exists.
            let mut i = buf.len() - 1;
            while i >= 2 {
                if buf[i] == b'[' && buf[i - 1] == b'\n' && buf[i - 2] == b'\n' {
                    // Verify no unclosed `{` or `(` right before i (check from previous "\n\n[" or 0)
                    let prev_start = if is_first_chunk && buf.len() >= 3 && buf[..3] == UTF8_BOM {
                        3
                    } else {
                        0
                    };
                    if is_balanced_prefix(&buf[prev_start..i]) {
                        split_at = Some(i);
                        break;
                    }
                }
                i -= 1;
            }
        }

        if let Some(cut) = split_at {
            is_first_chunk = false;
            let sub = visit_pgn_bytes(&buf[..cut], options, visitor);
            report.consumed_bytes += sub.consumed_bytes;
            report.committed_records += sub.committed_records;
            report.incomplete_records += sub.incomplete_records;
            report.error_records += sub.error_records;
            report.cancelled |= sub.cancelled;
            report.observer_stopped |= sub.observer_stopped;
            report.diagnostics.extend(sub.diagnostics);
            if sub.cancelled || sub.observer_stopped || !sub.decoder_verified {
                report.decoder_verified = sub.decoder_verified;
                break;
            }
            buf.drain(..cut);
        } else if buf.len() > options.budget.max_working_memory_bytes {
            report.error_records += 1;
            report.decoder_verified = false;
            break;
        }
    }

    Ok(report)
}

/// Fast check that `{...}` and `(...)` are closed (depth 0) at a candidate `\n\n[` boundary.
#[inline]
fn is_balanced_prefix(bytes: &[u8]) -> bool {
    let mut in_brace = false;
    let mut in_quote = false;
    let mut depth = 0i32;
    let mut i = 0usize;
    while i < bytes.len() {
        let b = bytes[i];
        if in_brace {
            let (rel, _) = find_brace_end_or_nul(&bytes[i..]);
            i += rel;
            if i < bytes.len() && bytes[i] == b'}' {
                in_brace = false;
                i += 1;
            } else {
                return false;
            }
        } else if in_quote {
            let (rel, _) = find_tag_quote_special(&bytes[i..]);
            i += rel;
            if i >= bytes.len() {
                return false;
            }
            match bytes[i] {
                b'\\' => i += 2,
                b'"' => {
                    in_quote = false;
                    i += 1;
                }
                b'\n' => {
                    in_quote = false;
                    i += 1;
                }
                _ => return false,
            }
        } else {
            match b {
                b'{' => {
                    in_brace = true;
                    i += 1;
                }
                b'"' => {
                    in_quote = true;
                    i += 1;
                }
                b'(' => {
                    depth += 1;
                    i += 1;
                }
                b')' => {
                    depth -= 1;
                    i += 1;
                }
                b';' => {
                    let (rel, _) = find_nl_or_nul(&bytes[i..]);
                    i += rel + 1;
                }
                _ => i += 1,
            }
        }
    }
    !in_brace && !in_quote && depth == 0
}
