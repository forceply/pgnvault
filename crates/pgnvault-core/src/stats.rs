//! Zero-allocation single-pass seven-counter statistical engine (`N03`, profile `P2`, `O01`/`O02`).

use crate::fastscan::{
    CLS_ALPHA, CLS_DIGIT, CLS_DOLLAR, CLS_DOT, CLS_LBRACE, CLS_LBRACK, CLS_LPAREN, CLS_NON_ASCII,
    CLS_NUL, CLS_PERCENT, CLS_RPAREN, CLS_SEMI, CLS_STAR, CLS_SYM_NAG, CLS_WS, FAST_SAN_CONT_LUT,
    MOVETEXT_CLASS, TOKEN_DELIM_LUT, WS_LUT, find_brace_end_or_nul, find_nl_or_nul,
    find_tag_quote_special, scan_tag_name, scan_token, split_symbolic_nag_bytes,
    symbolic_to_nag_bytes,
};
use crate::policy::{
    BudgetDimension, ByteSpan, CoverageReport, Diagnostic, DiagnosticKind, ParseMode, RecordId,
    RecordStatus,
};
use crate::scan::{ParseOptions, UTF8_BOM, match_termination_at};

/// Seven separately defined P2 counters (`N03`).
/// Incomplete and error record counts are reported separately in [`crate::CoverageReport`].
#[derive(Copy, Clone, Debug, PartialEq, Eq, Default)]
pub struct StatsCounters {
    pub records: u64,
    pub tags: u64,
    pub san: u64,
    pub nags: u64,
    pub comments: u64,
    pub variations: u64,
    pub results: u64,
}

impl StatsCounters {
    /// Accumulate another [`StatsCounters`] into `self`.
    #[inline]
    pub fn add_assign(&mut self, other: StatsCounters) {
        self.records += other.records;
        self.tags += other.tags;
        self.san += other.san;
        self.nags += other.nags;
        self.comments += other.comments;
        self.variations += other.variations;
        self.results += other.results;
    }
}

/// Zero-allocation UTF-8 validation helper for non-ASCII slices.
#[inline(never)]
fn check_utf8_slow(
    bytes: &[u8],
    base_offset: u64,
    record_id: Option<RecordId>,
    mode: ParseMode,
    diagnostics: &mut Vec<Diagnostic>,
) -> Result<(), DiagnosticKind> {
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
                    return Err(DiagnosticKind::InvalidUtf8);
                }
                i += err_len;
            }
        }
    }
    Ok(())
}

#[inline(always)]
fn check_utf8_if_non_ascii(
    bytes: &[u8],
    non_ascii: bool,
    base_offset: u64,
    record_id: Option<RecordId>,
    mode: ParseMode,
    diagnostics: &mut Vec<Diagnostic>,
) -> Result<(), DiagnosticKind> {
    if !non_ascii {
        return Ok(());
    }
    check_utf8_slow(bytes, base_offset, record_id, mode, diagnostics)
}

#[inline(always)]
fn parse_u8_ascii_digits(bytes: &[u8]) -> bool {
    if bytes.is_empty() || bytes.len() > 3 {
        return false;
    }
    let mut val = 0u16;
    for &b in bytes {
        val = val * 10 + (b - b'0') as u16;
    }
    val <= 255
}

/// Count all seven P2 statistics directly over one record slice with zero heap allocations
/// on the valid fast path (`N03`, Erratum `C4(b)`).
pub fn count_record_stats(
    record_bytes: &[u8],
    base_offset: u64,
    record_id: Option<RecordId>,
    status: RecordStatus,
    options: &ParseOptions,
    counters: &mut StatsCounters,
    diagnostics: &mut Vec<Diagnostic>,
) -> Result<(), DiagnosticKind> {
    counters.records += 1;

    let total = record_bytes.len();
    let mut pos = 0usize;
    let mut tag_count = 0usize;
    let mut rav_depth = 0usize;
    let mut move_count = 0usize;

    let strict = options.parse_mode == ParseMode::Strict;
    let max_tag_name = options.budget.max_tag_name_bytes;
    let max_tag_val = options.budget.max_tag_value_bytes;
    let max_tags = options.budget.max_tags_per_record;
    let max_comment = options.budget.max_comment_bytes;
    let max_work_mem = options.budget.max_working_memory_bytes;
    let max_rav = options.budget.max_rav_depth;
    let max_moves = options.budget.max_moves_per_record;
    let count_results = !matches!(status, RecordStatus::Incomplete);

    while pos < total {
        let b = record_bytes[pos];
        match MOVETEXT_CLASS[b as usize] {
            CLS_WS => {
                pos += 1;
            }
            CLS_ALPHA => {
                // Fast path: SAN token starting with an ASCII letter (~65% of movetext tokens)
                let start = pos;
                pos += 1;
                let (rel, non_ascii) = scan_token(&record_bytes[pos..]);
                pos += rel;
                if pos < total && record_bytes[pos] == 0 {
                    diagnostics.push(Diagnostic {
                        record_id,
                        span: ByteSpan::new(base_offset + pos as u64, base_offset + pos as u64 + 1),
                        kind: DiagnosticKind::NulByte,
                        detail: "NUL byte in token".into(),
                    });
                    return Err(DiagnosticKind::NulByte);
                }
                let tok = &record_bytes[start..pos];
                if non_ascii {
                    check_utf8_slow(
                        tok,
                        base_offset + start as u64,
                        record_id,
                        options.parse_mode,
                        diagnostics,
                    )?;
                }
                move_count += 1;
                if move_count > max_moves {
                    let kind = DiagnosticKind::BudgetExceeded(BudgetDimension::MovesPerRecord);
                    diagnostics.push(Diagnostic {
                        record_id,
                        span: ByteSpan::new(base_offset + start as u64, base_offset + pos as u64),
                        kind,
                        detail: "move count exceeds max_moves_per_record".into(),
                    });
                    return Err(kind);
                }
                counters.san += 1;
                if split_symbolic_nag_bytes(tok).1.is_some() {
                    counters.nags += 1;
                }
            }
            CLS_DIGIT => {
                // Fast path: move number (`1.`, `12...`) or result (`1-0`, `0-1`, `1/2-1/2`)
                if rav_depth == 0
                    && let Some((_marker, len)) = match_termination_at(record_bytes, pos)
                {
                    pos += len;
                    if count_results {
                        counters.results += 1;
                    }
                    continue;
                }
                let start = pos;
                pos += 1;
                while pos < total && record_bytes[pos].is_ascii_digit() {
                    pos += 1;
                }
                if pos >= total
                    || record_bytes[pos] == b'.'
                    || TOKEN_DELIM_LUT[record_bytes[pos] as usize]
                {
                    while pos < total && record_bytes[pos] == b'.' {
                        pos += 1;
                    }
                    continue;
                }
                // Non-move-number token starting with digit (e.g. `1-0` inside RAV or `0-0`)
                let (rel, non_ascii) = scan_token(&record_bytes[pos..]);
                pos += rel;
                if pos < total && record_bytes[pos] == 0 {
                    diagnostics.push(Diagnostic {
                        record_id,
                        span: ByteSpan::new(base_offset + pos as u64, base_offset + pos as u64 + 1),
                        kind: DiagnosticKind::NulByte,
                        detail: "NUL byte in token".into(),
                    });
                    return Err(DiagnosticKind::NulByte);
                }
                let tok = &record_bytes[start..pos];
                if non_ascii {
                    check_utf8_slow(
                        tok,
                        base_offset + start as u64,
                        record_id,
                        options.parse_mode,
                        diagnostics,
                    )?;
                }
                if rav_depth > 0 && matches!(tok, b"1-0" | b"0-1" | b"1/2-1/2") {
                    continue;
                }
                move_count += 1;
                if move_count > max_moves {
                    let kind = DiagnosticKind::BudgetExceeded(BudgetDimension::MovesPerRecord);
                    diagnostics.push(Diagnostic {
                        record_id,
                        span: ByteSpan::new(base_offset + start as u64, base_offset + pos as u64),
                        kind,
                        detail: "move count exceeds max_moves_per_record".into(),
                    });
                    return Err(kind);
                }
                counters.san += 1;
                if split_symbolic_nag_bytes(tok).1.is_some() {
                    counters.nags += 1;
                }
            }
            CLS_DOT => {
                pos += 1;
                while pos < total && record_bytes[pos] == b'.' {
                    pos += 1;
                }
            }
            CLS_LBRACK => {
                let tag_start = pos;
                pos += 1;
                while pos < total && WS_LUT[record_bytes[pos] as usize] {
                    pos += 1;
                }
                let name_start = pos;
                let (nrel, n_non_ascii) = scan_tag_name(&record_bytes[pos..]);
                pos += nrel;
                let name_end = pos;
                if name_end - name_start > max_tag_name {
                    let kind = DiagnosticKind::BudgetExceeded(BudgetDimension::TagNameBytes);
                    diagnostics.push(Diagnostic {
                        record_id,
                        span: ByteSpan::new(
                            base_offset + name_start as u64,
                            base_offset + name_end as u64,
                        ),
                        kind,
                        detail: "tag name exceeds max_tag_name_bytes".into(),
                    });
                    return Err(kind);
                }
                check_utf8_if_non_ascii(
                    &record_bytes[name_start..name_end],
                    n_non_ascii,
                    base_offset + name_start as u64,
                    record_id,
                    options.parse_mode,
                    diagnostics,
                )?;
                while pos < total && WS_LUT[record_bytes[pos] as usize] {
                    pos += 1;
                }
                if pos >= total || record_bytes[pos] != b'"' {
                    diagnostics.push(Diagnostic {
                        record_id,
                        span: ByteSpan::new(
                            base_offset + tag_start as u64,
                            base_offset + pos as u64,
                        ),
                        kind: DiagnosticKind::MalformedTag,
                        detail: "missing '\"' in tag".into(),
                    });
                    if strict {
                        return Err(DiagnosticKind::MalformedTag);
                    }
                    while pos < total && record_bytes[pos] != b']' && record_bytes[pos] != b'\n' {
                        pos += 1;
                    }
                    if pos < total && record_bytes[pos] == b']' {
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
                    let (rel, na) = find_tag_quote_special(&record_bytes[pos..]);
                    val_non_ascii |= na;
                    unescaped_len += rel;
                    pos += rel;
                    if pos >= total {
                        break;
                    }
                    match record_bytes[pos] {
                        0 => {
                            diagnostics.push(Diagnostic {
                                record_id,
                                span: ByteSpan::new(
                                    base_offset + pos as u64,
                                    base_offset + pos as u64 + 1,
                                ),
                                kind: DiagnosticKind::NulByte,
                                detail: "NUL byte in tag value".into(),
                            });
                            return Err(DiagnosticKind::NulByte);
                        }
                        b'"' => {
                            closed = true;
                            break;
                        }
                        b'\\' => {
                            pos += 1;
                            if pos < total {
                                let esc_c = record_bytes[pos];
                                if esc_c == 0 {
                                    diagnostics.push(Diagnostic {
                                        record_id,
                                        span: ByteSpan::new(
                                            base_offset + pos as u64,
                                            base_offset + pos as u64 + 1,
                                        ),
                                        kind: DiagnosticKind::NulByte,
                                        detail: "NUL byte in tag value".into(),
                                    });
                                    return Err(DiagnosticKind::NulByte);
                                }
                                val_non_ascii |= esc_c >= 0x80;
                                unescaped_len += 1;
                                pos += 1;
                            }
                        }
                        b'\n' => break,
                        _ => unreachable!(),
                    }
                }
                let val_end = pos;
                if !closed {
                    diagnostics.push(Diagnostic {
                        record_id,
                        span: ByteSpan::new(
                            base_offset + tag_start as u64,
                            base_offset + val_end as u64,
                        ),
                        kind: DiagnosticKind::UnclosedTag,
                        detail: "unclosed tag value".into(),
                    });
                    if strict {
                        return Err(DiagnosticKind::UnclosedTag);
                    }
                    continue;
                }
                pos += 1;
                check_utf8_if_non_ascii(
                    &record_bytes[val_start..val_end],
                    val_non_ascii,
                    base_offset + val_start as u64,
                    record_id,
                    options.parse_mode,
                    diagnostics,
                )?;
                if unescaped_len > max_tag_val {
                    let kind = DiagnosticKind::BudgetExceeded(BudgetDimension::TagValueBytes);
                    diagnostics.push(Diagnostic {
                        record_id,
                        span: ByteSpan::new(
                            base_offset + val_start as u64,
                            base_offset + val_end as u64,
                        ),
                        kind,
                        detail: "tag value exceeds max_tag_value_bytes".into(),
                    });
                    return Err(kind);
                }
                while pos < total && WS_LUT[record_bytes[pos] as usize] {
                    pos += 1;
                }
                if pos >= total || record_bytes[pos] != b']' {
                    diagnostics.push(Diagnostic {
                        record_id,
                        span: ByteSpan::new(
                            base_offset + tag_start as u64,
                            base_offset + pos as u64,
                        ),
                        kind: DiagnosticKind::UnclosedTag,
                        detail: "missing ']' closing tag".into(),
                    });
                    if strict {
                        return Err(DiagnosticKind::UnclosedTag);
                    }
                    continue;
                }
                pos += 1;
                tag_count += 1;
                if tag_count > max_tags {
                    let kind = DiagnosticKind::BudgetExceeded(BudgetDimension::TagsPerRecord);
                    diagnostics.push(Diagnostic {
                        record_id,
                        span: ByteSpan::new(
                            base_offset + tag_start as u64,
                            base_offset + pos as u64,
                        ),
                        kind,
                        detail: "tag count exceeds max_tags_per_record".into(),
                    });
                    return Err(kind);
                }
                counters.tags += 1;
            }
            CLS_LBRACE => {
                let start = pos;
                pos += 1;
                let body_start = pos;
                let (rel, non_ascii) = find_brace_end_or_nul(&record_bytes[pos..]);
                pos += rel;
                if pos < total && record_bytes[pos] == 0 {
                    diagnostics.push(Diagnostic {
                        record_id,
                        span: ByteSpan::new(base_offset + pos as u64, base_offset + pos as u64 + 1),
                        kind: DiagnosticKind::NulByte,
                        detail: "NUL byte in brace comment".into(),
                    });
                    return Err(DiagnosticKind::NulByte);
                }
                let body_end = pos;
                let closed = pos < total && record_bytes[pos] == b'}';
                if closed {
                    pos += 1;
                } else {
                    diagnostics.push(Diagnostic {
                        record_id,
                        span: ByteSpan::new(
                            base_offset + start as u64,
                            base_offset + body_end as u64,
                        ),
                        kind: DiagnosticKind::UnclosedComment,
                        detail: "unclosed brace comment".into(),
                    });
                    if strict {
                        return Err(DiagnosticKind::UnclosedComment);
                    }
                }
                let inner_len = body_end - body_start;
                if inner_len > max_comment {
                    let kind = DiagnosticKind::BudgetExceeded(BudgetDimension::CommentBytes);
                    diagnostics.push(Diagnostic {
                        record_id,
                        span: ByteSpan::new(base_offset + start as u64, base_offset + pos as u64),
                        kind,
                        detail: "comment exceeds max_comment_bytes".into(),
                    });
                    return Err(kind);
                }
                if inner_len > max_work_mem {
                    let kind = DiagnosticKind::BudgetExceeded(BudgetDimension::WorkingMemoryBytes);
                    diagnostics.push(Diagnostic {
                        record_id,
                        span: ByteSpan::new(base_offset + start as u64, base_offset + pos as u64),
                        kind,
                        detail: "comment exceeds max_working_memory_bytes".into(),
                    });
                    return Err(kind);
                }
                check_utf8_if_non_ascii(
                    &record_bytes[body_start..body_end],
                    non_ascii,
                    base_offset + body_start as u64,
                    record_id,
                    options.parse_mode,
                    diagnostics,
                )?;
                counters.comments += 1;
            }
            CLS_SEMI => {
                let start = pos;
                pos += 1;
                let body_start = pos;
                let (rel, non_ascii) = find_nl_or_nul(&record_bytes[pos..]);
                pos += rel;
                if pos < total && record_bytes[pos] == 0 {
                    diagnostics.push(Diagnostic {
                        record_id,
                        span: ByteSpan::new(base_offset + pos as u64, base_offset + pos as u64 + 1),
                        kind: DiagnosticKind::NulByte,
                        detail: "NUL byte in semicolon comment".into(),
                    });
                    return Err(DiagnosticKind::NulByte);
                }
                let content_end = if pos > body_start && record_bytes[pos - 1] == b'\r' {
                    pos - 1
                } else {
                    pos
                };
                if content_end - body_start > max_comment {
                    let kind = DiagnosticKind::BudgetExceeded(BudgetDimension::CommentBytes);
                    diagnostics.push(Diagnostic {
                        record_id,
                        span: ByteSpan::new(
                            base_offset + start as u64,
                            base_offset + content_end as u64,
                        ),
                        kind,
                        detail: "semicolon comment exceeds max_comment_bytes".into(),
                    });
                    return Err(kind);
                }
                if content_end - body_start > max_work_mem {
                    let kind = DiagnosticKind::BudgetExceeded(BudgetDimension::WorkingMemoryBytes);
                    diagnostics.push(Diagnostic {
                        record_id,
                        span: ByteSpan::new(
                            base_offset + start as u64,
                            base_offset + content_end as u64,
                        ),
                        kind,
                        detail: "semicolon comment exceeds max_working_memory_bytes".into(),
                    });
                    return Err(kind);
                }
                check_utf8_if_non_ascii(
                    &record_bytes[body_start..content_end],
                    non_ascii,
                    base_offset + body_start as u64,
                    record_id,
                    options.parse_mode,
                    diagnostics,
                )?;
                counters.comments += 1;
                if pos < total && record_bytes[pos] == b'\n' {
                    pos += 1;
                }
            }
            CLS_LPAREN => {
                rav_depth += 1;
                if rav_depth > max_rav {
                    let kind = DiagnosticKind::BudgetExceeded(BudgetDimension::RavDepth);
                    diagnostics.push(Diagnostic {
                        record_id,
                        span: ByteSpan::new(base_offset + pos as u64, base_offset + pos as u64 + 1),
                        kind,
                        detail: "RAV depth exceeds max_rav_depth".into(),
                    });
                    return Err(kind);
                }
                counters.variations += 1;
                pos += 1;
            }
            CLS_RPAREN => {
                if rav_depth == 0 {
                    diagnostics.push(Diagnostic {
                        record_id,
                        span: ByteSpan::new(base_offset + pos as u64, base_offset + pos as u64 + 1),
                        kind: DiagnosticKind::UnexpectedVariationClose,
                        detail: "unexpected ')'".into(),
                    });
                    if strict {
                        return Err(DiagnosticKind::UnexpectedVariationClose);
                    }
                } else {
                    rav_depth -= 1;
                }
                pos += 1;
            }
            CLS_STAR => {
                pos += 1;
                if rav_depth == 0 && count_results {
                    counters.results += 1;
                }
            }
            CLS_DOLLAR => {
                let start = pos;
                pos += 1;
                let digits_start = pos;
                while pos < total && record_bytes[pos].is_ascii_digit() {
                    pos += 1;
                }
                if parse_u8_ascii_digits(&record_bytes[digits_start..pos]) {
                    counters.nags += 1;
                } else {
                    diagnostics.push(Diagnostic {
                        record_id,
                        span: ByteSpan::new(base_offset + start as u64, base_offset + pos as u64),
                        kind: DiagnosticKind::SanMalformed,
                        detail: "invalid numeric NAG".into(),
                    });
                    if strict {
                        return Err(DiagnosticKind::SanMalformed);
                    }
                }
            }
            CLS_PERCENT => {
                if pos == 0 || record_bytes[pos - 1] == b'\n' {
                    let (rel, _) = find_nl_or_nul(&record_bytes[pos..]);
                    pos += rel;
                    if pos < total && record_bytes[pos] == 0 {
                        diagnostics.push(Diagnostic {
                            record_id,
                            span: ByteSpan::new(
                                base_offset + pos as u64,
                                base_offset + pos as u64 + 1,
                            ),
                            kind: DiagnosticKind::NulByte,
                            detail: "NUL byte in % escape line".into(),
                        });
                        return Err(DiagnosticKind::NulByte);
                    }
                    if pos < total && record_bytes[pos] == b'\n' {
                        pos += 1;
                    }
                    continue;
                }
                // Non-column-1 `%` treated as token
                let start = pos;
                pos += 1;
                let (rel, non_ascii) = scan_token(&record_bytes[pos..]);
                pos += rel;
                if pos < total && record_bytes[pos] == 0 {
                    return Err(DiagnosticKind::NulByte);
                }
                check_utf8_if_non_ascii(
                    &record_bytes[start..pos],
                    non_ascii,
                    base_offset + start as u64,
                    record_id,
                    options.parse_mode,
                    diagnostics,
                )?;
                move_count += 1;
                if move_count > max_moves {
                    return Err(DiagnosticKind::BudgetExceeded(
                        BudgetDimension::MovesPerRecord,
                    ));
                }
                counters.san += 1;
            }
            CLS_SYM_NAG => {
                let start = pos;
                pos += 1;
                let (rel, non_ascii) = scan_token(&record_bytes[pos..]);
                pos += rel;
                if pos < total && record_bytes[pos] == 0 {
                    diagnostics.push(Diagnostic {
                        record_id,
                        span: ByteSpan::new(base_offset + pos as u64, base_offset + pos as u64 + 1),
                        kind: DiagnosticKind::NulByte,
                        detail: "NUL byte in token".into(),
                    });
                    return Err(DiagnosticKind::NulByte);
                }
                let tok = &record_bytes[start..pos];
                if !non_ascii && symbolic_to_nag_bytes(tok).is_some() {
                    counters.nags += 1;
                    continue;
                }
                check_utf8_if_non_ascii(
                    tok,
                    non_ascii,
                    base_offset + start as u64,
                    record_id,
                    options.parse_mode,
                    diagnostics,
                )?;
                move_count += 1;
                if move_count > max_moves {
                    let kind = DiagnosticKind::BudgetExceeded(BudgetDimension::MovesPerRecord);
                    diagnostics.push(Diagnostic {
                        record_id,
                        span: ByteSpan::new(base_offset + start as u64, base_offset + pos as u64),
                        kind,
                        detail: "move count exceeds max_moves_per_record".into(),
                    });
                    return Err(kind);
                }
                counters.san += 1;
                if split_symbolic_nag_bytes(tok).1.is_some() {
                    counters.nags += 1;
                }
            }
            CLS_NUL => {
                diagnostics.push(Diagnostic {
                    record_id,
                    span: ByteSpan::new(base_offset + pos as u64, base_offset + pos as u64 + 1),
                    kind: DiagnosticKind::NulByte,
                    detail: "NUL byte (0x00) is forbidden".into(),
                });
                return Err(DiagnosticKind::NulByte);
            }
            _ => {
                let start = pos;
                pos += 1;
                let (rel, mut non_ascii) = scan_token(&record_bytes[pos..]);
                non_ascii |= b >= 0x80;
                pos += rel;
                if pos < total && record_bytes[pos] == 0 {
                    diagnostics.push(Diagnostic {
                        record_id,
                        span: ByteSpan::new(base_offset + pos as u64, base_offset + pos as u64 + 1),
                        kind: DiagnosticKind::NulByte,
                        detail: "NUL byte in token".into(),
                    });
                    return Err(DiagnosticKind::NulByte);
                }
                let tok = &record_bytes[start..pos];
                check_utf8_if_non_ascii(
                    tok,
                    non_ascii,
                    base_offset + start as u64,
                    record_id,
                    options.parse_mode,
                    diagnostics,
                )?;
                move_count += 1;
                if move_count > max_moves {
                    let kind = DiagnosticKind::BudgetExceeded(BudgetDimension::MovesPerRecord);
                    diagnostics.push(Diagnostic {
                        record_id,
                        span: ByteSpan::new(base_offset + start as u64, base_offset + pos as u64),
                        kind,
                        detail: "move count exceeds max_moves_per_record".into(),
                    });
                    return Err(kind);
                }
                counters.san += 1;
                if split_symbolic_nag_bytes(tok).1.is_some() {
                    counters.nags += 1;
                }
            }
        }
    }

    Ok(())
}

/// Compute exact seven-counter statistics over a PGN byte slice in a **single pass**
/// with zero intermediate `PartitionSummary` or per-token heap allocations (`N03`, Erratum `C4(b)`).
pub fn compute_stats(input: &[u8], options: &ParseOptions) -> (StatsCounters, CoverageReport) {
    let (counters, report, _) = compute_stats_checked(input, options);
    (counters, report)
}

/// Internal single-pass stats engine that also reports `ended_clean` (`true` iff the slice
/// ended outside any open record, variation, error, or diagnostic).
pub(crate) fn compute_stats_checked(
    input: &[u8],
    options: &ParseOptions,
) -> (StatsCounters, CoverageReport, bool) {
    let mut counters = StatsCounters::default();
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
    let mut rec_had_error = false;
    let mut rec_had_unclosed = false;
    let mut pending_gap_error = false;
    let mut rav_depth = 0usize;
    let mut tag_count = 0usize;
    let mut move_count = 0usize;
    let mut fatal_stop = false;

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

        // Tight inner ASCII movetext loop at rav_depth == 0: avoids per-token outer-loop dispatch,
        // cancel checks, and cold diagnostic code (~99% of movetext bytes in real corpora).
        if in_record && in_movetext && rav_depth == 0 && cancel.is_none() {
            let mut san_add = 0u64;
            let mut nag_add = 0u64;
            let mut rem_moves = max_moves.saturating_sub(move_count);
            while pos < total {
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
                    if p < total && (input[p] == 0 || input[p] >= 0x80) {
                        break;
                    }
                    let last = input[p - 1];
                    if (last == b'!' || last == b'?')
                        && split_symbolic_nag_bytes(&input[start..p]).1.is_some()
                    {
                        nag_add += 1;
                    }
                    san_add += 1;
                    rem_moves -= 1;
                    pos = p;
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
                        pos = p;
                        if pos < total && input[pos] == b' ' {
                            pos += 1;
                        }
                        continue;
                    }
                    break;
                }
                break;
            }
            if san_add > 0 {
                counters.san += san_add;
                counters.nags += nag_add;
                move_count += san_add as usize;
            }
            if pos >= total {
                break;
            }
        }

        let b = input[pos];
        match MOVETEXT_CLASS[b as usize] {
            CLS_WS => {
                pos += 1;
            }
            CLS_ALPHA => {
                if !in_record {
                    in_record = true;
                    counters.records += 1;
                    rec_had_error = pending_gap_error;
                    pending_gap_error = false;
                    rec_had_unclosed = false;
                    rav_depth = 0;
                    tag_count = 0;
                    move_count = 0;
                }
                in_movetext = true;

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
                    && check_utf8_slow(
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
                counters.san += 1;
                if split_symbolic_nag_bytes(tok).1.is_some() {
                    counters.nags += 1;
                }
                if pos < total && input[pos] == b' ' {
                    pos += 1;
                }
            }
            CLS_DIGIT => {
                if !in_record {
                    in_record = true;
                    counters.records += 1;
                    rec_had_error = pending_gap_error;
                    pending_gap_error = false;
                    rec_had_unclosed = false;
                    rav_depth = 0;
                    tag_count = 0;
                    move_count = 0;
                }
                in_movetext = true;

                let start = pos;
                pos += 1;
                while pos < total && input[pos].is_ascii_digit() {
                    pos += 1;
                }
                if pos >= total || input[pos] == b'.' || TOKEN_DELIM_LUT[input[pos] as usize] {
                    while pos < total && input[pos] == b'.' {
                        pos += 1;
                    }
                    if pos < total && input[pos] == b' ' {
                        pos += 1;
                    }
                    continue;
                }

                if rav_depth == 0
                    && (input[pos] == b'-' || input[pos] == b'/')
                    && let Some((_marker, len)) = match_termination_at(input, start)
                {
                    pos = start + len;
                    counters.results += 1;
                    if rec_had_error {
                        report.error_records += 1;
                    }
                    report.committed_records += 1;
                    next_record_id += 1;
                    in_record = false;
                    in_movetext = false;
                    rec_had_error = false;
                    rec_had_unclosed = false;
                    tag_count = 0;
                    move_count = 0;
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
                    && check_utf8_slow(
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
                counters.san += 1;
                if split_symbolic_nag_bytes(tok).1.is_some() {
                    counters.nags += 1;
                }
            }
            CLS_DOT => {
                if !in_record {
                    in_record = true;
                    counters.records += 1;
                    rec_had_error = pending_gap_error;
                    pending_gap_error = false;
                    rec_had_unclosed = false;
                    rav_depth = 0;
                    tag_count = 0;
                    move_count = 0;
                }
                in_movetext = true;
                pos += 1;
                while pos < total && input[pos] == b'.' {
                    pos += 1;
                }
            }
            CLS_STAR => {
                if !in_record {
                    in_record = true;
                    counters.records += 1;
                    rec_had_error = pending_gap_error;
                    pending_gap_error = false;
                    rec_had_unclosed = false;
                    rav_depth = 0;
                    tag_count = 0;
                    move_count = 0;
                }
                in_movetext = true;
                pos += 1;
                if rav_depth == 0 {
                    counters.results += 1;
                    if rec_had_error {
                        report.error_records += 1;
                    }
                    report.committed_records += 1;
                    next_record_id += 1;
                    in_record = false;
                    in_movetext = false;
                    rec_had_error = false;
                    rec_had_unclosed = false;
                    tag_count = 0;
                    move_count = 0;
                }
            }
            CLS_LBRACK => {
                // If already in movetext at depth 0, previous record ended Incomplete
                if in_record && in_movetext && rav_depth == 0 {
                    let mut rec_end = pos;
                    while rec_end > 0 && WS_LUT[input[rec_end - 1] as usize] {
                        rec_end -= 1;
                    }
                    let id = RecordId(next_record_id);
                    report.diagnostics.push(Diagnostic {
                        record_id: Some(id),
                        span: ByteSpan::new(rec_end as u64, rec_end as u64),
                        kind: DiagnosticKind::IncompleteRecord,
                        detail: "record ended before next tag without game termination marker"
                            .into(),
                    });
                    report.incomplete_records += 1;
                    report.committed_records += 1;
                    next_record_id += 1;
                    in_record = false;
                    in_movetext = false;
                    rec_had_error = false;
                    rec_had_unclosed = false;
                    tag_count = 0;
                    move_count = 0;
                }
                if !in_record {
                    in_record = true;
                    in_movetext = false;
                    counters.records += 1;
                    rec_had_error = pending_gap_error;
                    pending_gap_error = false;
                    rec_had_unclosed = false;
                    rav_depth = 0;
                    tag_count = 0;
                    move_count = 0;
                }

                // Tight 8-byte SWAR canonical loop for consecutive `[Name "Value"]\n` lines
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
                        tag_count += 1;
                        counters.tags += 1;
                        pos = ve + 2;
                        if pos < total && input[pos] == b'\r' {
                            pos += 1;
                        }
                        if pos < total && input[pos] == b'\n' {
                            pos += 1;
                        }
                    }
                    while pos < total && (input[pos] == b'\n' || input[pos] == b'\r') {
                        pos += 1;
                    }
                    if pos >= total || input[pos] != b'[' {
                        continue;
                    }
                }

                let tag_start = pos;
                pos += 1;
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
                    && check_utf8_slow(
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
                                let esc_c = input[pos];
                                if esc_c == 0 {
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
                                val_non_ascii |= esc_c >= 0x80;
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
                    report.diagnostics.push(Diagnostic {
                        record_id: Some(RecordId(next_record_id)),
                        span: ByteSpan::new(tag_start as u64, val_end as u64),
                        kind: DiagnosticKind::UnclosedTag,
                        detail: "unclosed tag value".into(),
                    });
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
                    && check_utf8_slow(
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
                    report.diagnostics.push(Diagnostic {
                        record_id: Some(RecordId(next_record_id)),
                        span: ByteSpan::new(val_start as u64, val_end as u64),
                        kind: DiagnosticKind::BudgetExceeded(BudgetDimension::TagValueBytes),
                        detail: "tag value exceeds max_tag_value_bytes".into(),
                    });
                    report.error_records += 1;
                    fatal_stop = true;
                    break;
                }
                while pos < total && WS_LUT[input[pos] as usize] {
                    pos += 1;
                }
                if pos >= total || input[pos] != b']' {
                    report.diagnostics.push(Diagnostic {
                        record_id: Some(RecordId(next_record_id)),
                        span: ByteSpan::new(tag_start as u64, pos as u64),
                        kind: DiagnosticKind::UnclosedTag,
                        detail: "missing ']' closing tag".into(),
                    });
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
                    report.diagnostics.push(Diagnostic {
                        record_id: Some(RecordId(next_record_id)),
                        span: ByteSpan::new(tag_start as u64, pos as u64),
                        kind: DiagnosticKind::BudgetExceeded(BudgetDimension::TagsPerRecord),
                        detail: "tag count exceeds max_tags_per_record".into(),
                    });
                    report.error_records += 1;
                    fatal_stop = true;
                    break;
                }
                counters.tags += 1;
            }
            CLS_LBRACE => {
                if !in_record {
                    in_record = true;
                    in_movetext = false;
                    counters.records += 1;
                    rec_had_error = pending_gap_error;
                    pending_gap_error = false;
                    rec_had_unclosed = false;
                    rav_depth = 0;
                    tag_count = 0;
                    move_count = 0;
                }

                let start = pos;
                pos += 1;
                let body_start = pos;
                let (rel, non_ascii) = find_brace_end_or_nul(&input[pos..]);
                pos += rel;
                if pos < total && input[pos] == 0 {
                    report.diagnostics.push(Diagnostic {
                        record_id: Some(RecordId(next_record_id)),
                        span: ByteSpan::new(pos as u64, (pos + 1) as u64),
                        kind: DiagnosticKind::NulByte,
                        detail: "NUL byte in brace comment".into(),
                    });
                    report.error_records += 1;
                    fatal_stop = true;
                    break;
                }
                let body_end = pos;
                let closed = pos < total && input[pos] == b'}';
                if closed {
                    pos += 1;
                } else {
                    report.diagnostics.push(Diagnostic {
                        record_id: Some(RecordId(next_record_id)),
                        span: ByteSpan::new(start as u64, body_end as u64),
                        kind: DiagnosticKind::UnclosedComment,
                        detail: "unclosed brace comment".into(),
                    });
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
                        span: ByteSpan::new(start as u64, pos as u64),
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
                        span: ByteSpan::new(start as u64, pos as u64),
                        kind: DiagnosticKind::BudgetExceeded(BudgetDimension::WorkingMemoryBytes),
                        detail: "comment exceeds max_working_memory_bytes".into(),
                    });
                    report.error_records += 1;
                    fatal_stop = true;
                    break;
                }
                if non_ascii
                    && check_utf8_slow(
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
                counters.comments += 1;
            }
            CLS_SEMI => {
                if !in_record {
                    in_record = true;
                    in_movetext = false;
                    counters.records += 1;
                    rec_had_error = pending_gap_error;
                    pending_gap_error = false;
                    rec_had_unclosed = false;
                    rav_depth = 0;
                    tag_count = 0;
                    move_count = 0;
                }

                let start = pos;
                pos += 1;
                let body_start = pos;
                let (rel, non_ascii) = find_nl_or_nul(&input[pos..]);
                pos += rel;
                if pos < total && input[pos] == 0 {
                    report.diagnostics.push(Diagnostic {
                        record_id: Some(RecordId(next_record_id)),
                        span: ByteSpan::new(pos as u64, (pos + 1) as u64),
                        kind: DiagnosticKind::NulByte,
                        detail: "NUL byte in semicolon comment".into(),
                    });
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
                    report.diagnostics.push(Diagnostic {
                        record_id: Some(RecordId(next_record_id)),
                        span: ByteSpan::new(start as u64, content_end as u64),
                        kind: DiagnosticKind::BudgetExceeded(BudgetDimension::CommentBytes),
                        detail: "semicolon comment exceeds max_comment_bytes".into(),
                    });
                    report.error_records += 1;
                    fatal_stop = true;
                    break;
                }
                if content_end - body_start > max_work_mem {
                    report.diagnostics.push(Diagnostic {
                        record_id: Some(RecordId(next_record_id)),
                        span: ByteSpan::new(start as u64, content_end as u64),
                        kind: DiagnosticKind::BudgetExceeded(BudgetDimension::WorkingMemoryBytes),
                        detail: "semicolon comment exceeds max_working_memory_bytes".into(),
                    });
                    report.error_records += 1;
                    fatal_stop = true;
                    break;
                }
                if non_ascii
                    && check_utf8_slow(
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
                counters.comments += 1;
                if pos < total && input[pos] == b'\n' {
                    pos += 1;
                }
            }
            CLS_LPAREN => {
                if !in_record {
                    in_record = true;
                    counters.records += 1;
                    rec_had_error = pending_gap_error;
                    pending_gap_error = false;
                    rec_had_unclosed = false;
                    rav_depth = 0;
                    tag_count = 0;
                    move_count = 0;
                }
                in_movetext = true;

                rav_depth += 1;
                if rav_depth > max_rav {
                    report.diagnostics.push(Diagnostic {
                        record_id: Some(RecordId(next_record_id)),
                        span: ByteSpan::new(pos as u64, (pos + 1) as u64),
                        kind: DiagnosticKind::BudgetExceeded(BudgetDimension::RavDepth),
                        detail: "RAV depth exceeds max_rav_depth".into(),
                    });
                    report.error_records += 1;
                    fatal_stop = true;
                    break;
                }
                counters.variations += 1;
                pos += 1;
            }
            CLS_RPAREN => {
                if !in_record {
                    in_record = true;
                    counters.records += 1;
                    rec_had_error = pending_gap_error;
                    pending_gap_error = false;
                    rec_had_unclosed = false;
                    rav_depth = 0;
                    tag_count = 0;
                    move_count = 0;
                }
                in_movetext = true;

                if rav_depth == 0 {
                    report.diagnostics.push(Diagnostic {
                        record_id: Some(RecordId(next_record_id)),
                        span: ByteSpan::new(pos as u64, (pos + 1) as u64),
                        kind: DiagnosticKind::UnexpectedVariationClose,
                        detail: "unexpected ')'".into(),
                    });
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
            }
            CLS_DOLLAR => {
                if !in_record {
                    in_record = true;
                    counters.records += 1;
                    rec_had_error = pending_gap_error;
                    pending_gap_error = false;
                    rec_had_unclosed = false;
                    rav_depth = 0;
                    tag_count = 0;
                    move_count = 0;
                }
                in_movetext = true;

                let start = pos;
                pos += 1;
                let digits_start = pos;
                while pos < total && input[pos].is_ascii_digit() {
                    pos += 1;
                }
                if parse_u8_ascii_digits(&input[digits_start..pos]) {
                    counters.nags += 1;
                } else {
                    report.diagnostics.push(Diagnostic {
                        record_id: Some(RecordId(next_record_id)),
                        span: ByteSpan::new(start as u64, pos as u64),
                        kind: DiagnosticKind::SanMalformed,
                        detail: "invalid numeric NAG".into(),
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
                if pos == bom_end || input[pos - 1] == b'\n' {
                    let (rel, _) = find_nl_or_nul(&input[pos..]);
                    pos += rel;
                    if pos < total && input[pos] == 0 {
                        report.diagnostics.push(Diagnostic {
                            record_id: in_record.then_some(RecordId(next_record_id)),
                            span: ByteSpan::new(pos as u64, (pos + 1) as u64),
                            kind: DiagnosticKind::NulByte,
                            detail: "NUL byte inside % escape line".into(),
                        });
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
                if !in_record {
                    in_record = true;
                    counters.records += 1;
                    rec_had_error = pending_gap_error;
                    pending_gap_error = false;
                    rec_had_unclosed = false;
                    rav_depth = 0;
                    tag_count = 0;
                    move_count = 0;
                }
                in_movetext = true;
                pos += 1;
                let (rel, _) = scan_token(&input[pos..]);
                pos += rel;
                counters.san += 1;
            }
            CLS_SYM_NAG => {
                if !in_record {
                    in_record = true;
                    counters.records += 1;
                    rec_had_error = pending_gap_error;
                    pending_gap_error = false;
                    rec_had_unclosed = false;
                    rav_depth = 0;
                    tag_count = 0;
                    move_count = 0;
                }
                in_movetext = true;

                let start = pos;
                pos += 1;
                let (rel, non_ascii) = scan_token(&input[pos..]);
                pos += rel;
                let tok = &input[start..pos];
                if !non_ascii && symbolic_to_nag_bytes(tok).is_some() {
                    counters.nags += 1;
                    continue;
                }
                if non_ascii
                    && check_utf8_slow(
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
                counters.san += 1;
                if split_symbolic_nag_bytes(tok).1.is_some() {
                    counters.nags += 1;
                }
            }
            CLS_NUL => {
                report.diagnostics.push(Diagnostic {
                    record_id: in_record.then_some(RecordId(next_record_id)),
                    span: ByteSpan::new(pos as u64, (pos + 1) as u64),
                    kind: DiagnosticKind::NulByte,
                    detail: "NUL byte (0x00) is forbidden".into(),
                });
                if in_record {
                    report.error_records += 1;
                }
                fatal_stop = true;
                break;
            }
            CLS_NON_ASCII => {
                if b == 0xEF && pos > 0 && pos + 3 <= total && input[pos..pos + 3] == UTF8_BOM {
                    report.diagnostics.push(Diagnostic {
                        record_id: in_record.then_some(RecordId(next_record_id)),
                        span: ByteSpan::new(pos as u64, (pos + 3) as u64),
                        kind: DiagnosticKind::NonLeadingBom,
                        detail: "UTF-8 BOM at non-zero byte offset outside comment/quote".into(),
                    });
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
                if !in_record {
                    in_record = true;
                    counters.records += 1;
                    rec_had_error = pending_gap_error;
                    pending_gap_error = false;
                    rec_had_unclosed = false;
                    rav_depth = 0;
                    tag_count = 0;
                    move_count = 0;
                }
                in_movetext = true;

                let start = pos;
                pos += 1;
                let (rel, _) = scan_token(&input[pos..]);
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
                if check_utf8_slow(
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
                counters.san += 1;
            }
            _ => {
                if !in_record {
                    in_record = true;
                    counters.records += 1;
                    rec_had_error = pending_gap_error;
                    pending_gap_error = false;
                    rec_had_unclosed = false;
                    rav_depth = 0;
                    tag_count = 0;
                    move_count = 0;
                }
                in_movetext = true;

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
                    && check_utf8_slow(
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
                counters.san += 1;
                if split_symbolic_nag_bytes(tok).1.is_some() {
                    counters.nags += 1;
                }
            }
        }
    }

    if in_record && !fatal_stop {
        let id = RecordId(next_record_id);
        let mut rec_end = pos;
        while rec_end > 0 && WS_LUT[input[rec_end - 1] as usize] {
            rec_end -= 1;
        }
        if rav_depth > 0 {
            report.diagnostics.push(Diagnostic {
                record_id: Some(id),
                span: ByteSpan::new(rec_end as u64, rec_end as u64),
                kind: DiagnosticKind::UnclosedVariation,
                detail: format!("{rav_depth} unclosed variation(s) at EOF"),
            });
            rec_had_unclosed = true;
        }
        if !rec_had_unclosed {
            report.diagnostics.push(Diagnostic {
                record_id: Some(id),
                span: ByteSpan::new(rec_end as u64, rec_end as u64),
                kind: DiagnosticKind::IncompleteRecord,
                detail: "record ended at EOF without game termination marker".into(),
            });
        }
        report.incomplete_records += 1;
        report.committed_records += 1;
    }

    report.consumed_bytes = pos as u64;
    report.decoder_verified = !fatal_stop;
    let ended_clean = !in_record
        && rav_depth == 0
        && !fatal_stop
        && !pending_gap_error
        && !rec_had_error
        && report.incomplete_records == 0
        && report.error_records == 0
        && report.diagnostics.is_empty();
    (counters, report, ended_clean)
}
