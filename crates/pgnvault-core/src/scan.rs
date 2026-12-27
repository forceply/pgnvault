//! Structural boundary scanner and header selector (`N01`, `N02`, profiles `P0`/`P1`).

use std::ops::ControlFlow;

use crate::fastscan::{
    TOKEN_DELIM_LUT, WS_LUT, find_brace_end_or_nul, find_nl_or_nul,
    find_p0_movetext_special_depth0, find_p0_movetext_special_nested, find_tag_outer_special,
    find_tag_quote_special, skip_canonical_tag_block,
};
use crate::policy::{
    BudgetDimension, ByteSpan, CancelToken, CoverageLevel, CoverageReport, Diagnostic,
    DiagnosticKind, DuplicateTagPolicy, GameTermination, NagPolicy, ParseMode, RecordId,
    RecordStatus, ResourceBudget,
};

/// UTF-8 Byte Order Mark bytes (`0xEF 0xBB 0xBF`).
pub const UTF8_BOM: [u8; 3] = [0xEF, 0xBB, 0xBF];

/// Shared configuration for PGN scanning, lexing, and statistics (`N01`–`N09`).
#[derive(Clone, Debug)]
pub struct ParseOptions {
    pub parse_mode: ParseMode,
    pub budget: ResourceBudget,
    pub duplicate_tag_policy: DuplicateTagPolicy,
    pub nag_policy: NagPolicy,
    pub cancel: Option<CancelToken>,
}

impl Default for ParseOptions {
    fn default() -> Self {
        Self {
            parse_mode: ParseMode::Strict,
            budget: ResourceBudget::default(),
            duplicate_tag_policy: DuplicateTagPolicy::LastWins,
            nag_policy: NagPolicy::ExtendedU16,
            cancel: None,
        }
    }
}

/// Structural partition entry for one PGN record (`N01`).
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct RecordSpan {
    pub id: RecordId,
    /// Verbatim trimmed record slice `[start, end)` (equals original source bytes).
    pub trimmed_range: ByteSpan,
    /// Leading gap before record 0 (owns offset-0 UTF-8 BOM + pre-record `%` + trivia) or
    /// inter-record gap immediately preceding this record.
    pub preceding_gap: ByteSpan,
    pub status: RecordStatus,
    pub coverage: CoverageLevel,
}

/// Complete lossless file partition (`leading_gap` + records/gaps + `trailing_gap`) (`N01`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PartitionSummary {
    pub total_bytes: u64,
    pub records: Vec<RecordSpan>,
    pub trailing_gap: ByteSpan,
    /// Full scan-stage coverage report (including diagnostics, incomplete/error counts,
    /// `consumed_bytes`, `decoder_verified`, `cancelled`, and `observer_stopped`) so
    /// `ParallelMode::Preindexed` carries scan-stage diagnostics verbatim (`N10`).
    pub scan_report: CoverageReport,
}

/// Raw borrowed tag slice anchored to source bytes (`N02`).
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct RawTag<'a> {
    pub name: &'a [u8],
    pub raw_value: &'a [u8],
    pub span: ByteSpan,
}

/// Decoded owned tag preserving input order (`N02`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OwnedTag {
    pub name: String,
    pub value: String,
    pub span: ByteSpan,
}

/// Alias for decoded tag projection (`N02`).
pub type DecodedTag = OwnedTag;

/// Selected tag projection (`N02`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SelectedTag {
    pub record_id: RecordId,
    pub name: String,
    pub value: String,
    pub span: ByteSpan,
}

/// Decode bytes as UTF-8, checking NUL (`0x00`) and invalid UTF-8 per Erratum `C4(c)`.
///
/// - NUL (`0x00`) ALWAYS emits `DiagnosticKind::NulByte` and returns `Err(())`.
/// - Invalid UTF-8 in `Strict` emits `DiagnosticKind::InvalidUtf8` and returns `Err(())`.
/// - Invalid UTF-8 in `Tolerant` emits `DiagnosticKind::InvalidUtf8` and replaces each
///   maximal invalid subpart with `U+FFFD` (WHATWG/Unicode substitution).
pub fn decode_utf8_checked(
    bytes: &[u8],
    base_offset: u64,
    record_id: Option<RecordId>,
    mode: ParseMode,
    diagnostics: &mut Vec<Diagnostic>,
) -> Result<(String, bool), DiagnosticKind> {
    if let Some(nul_pos) = bytes.iter().position(|&b| b == 0) {
        diagnostics.push(Diagnostic {
            record_id,
            span: ByteSpan::new(
                base_offset + nul_pos as u64,
                base_offset + nul_pos as u64 + 1,
            ),
            kind: DiagnosticKind::NulByte,
            detail: "NUL byte (0x00) is forbidden in PGN input".into(),
        });
        return Err(DiagnosticKind::NulByte);
    }

    match std::str::from_utf8(bytes) {
        Ok(s) => Ok((s.to_owned(), false)),
        Err(_) => {
            let mut out = String::with_capacity(bytes.len());
            let mut i = 0usize;
            let mut had_error = false;
            while i < bytes.len() {
                match std::str::from_utf8(&bytes[i..]) {
                    Ok(valid) => {
                        out.push_str(valid);
                        break;
                    }
                    Err(e) => {
                        let valid_len = e.valid_up_to();
                        if valid_len > 0 {
                            out.push_str(std::str::from_utf8(&bytes[i..i + valid_len]).unwrap());
                            i += valid_len;
                        }
                        let err_len = e.error_len().unwrap_or(bytes.len() - i).max(1);
                        diagnostics.push(Diagnostic {
                            record_id,
                            span: ByteSpan::new(
                                base_offset + i as u64,
                                base_offset + (i + err_len) as u64,
                            ),
                            kind: DiagnosticKind::InvalidUtf8,
                            detail: "invalid UTF-8 byte sequence".into(),
                        });
                        had_error = true;
                        if mode == ParseMode::Strict {
                            return Err(DiagnosticKind::InvalidUtf8);
                        }
                        out.push('\u{FFFD}');
                        i += err_len;
                    }
                }
            }
            Ok((out, had_error))
        }
    }
}

/// Unescape Edwards 1994 tag string (`\"` -> `"`, `\\` -> `\`).
pub fn unescape_tag_value(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut chars = raw.chars();
    while let Some(c) = chars.next() {
        if c == '\\' {
            if let Some(next) = chars.next() {
                match next {
                    '"' => out.push('"'),
                    '\\' => out.push('\\'),
                    other => {
                        out.push('\\');
                        out.push(other);
                    }
                }
            } else {
                out.push('\\');
            }
        } else {
            out.push(c);
        }
    }
    out
}

/// Resolve a scalar tag value across duplicate occurrences per [`DuplicateTagPolicy`] (`N02`).
pub fn select_tag_value<'a>(
    tags: &'a [OwnedTag],
    name: &str,
    policy: DuplicateTagPolicy,
) -> Result<Option<&'a str>, DiagnosticKind> {
    let mut found: Option<&'a str> = None;
    for tag in tags {
        if tag.name == name {
            match policy {
                DuplicateTagPolicy::LastWins => found = Some(tag.value.as_str()),
                DuplicateTagPolicy::FirstWins => {
                    if found.is_none() {
                        found = Some(tag.value.as_str());
                    }
                }
                DuplicateTagPolicy::ErrorOnDuplicate => {
                    if found.is_some() {
                        return Err(DiagnosticKind::MalformedTag);
                    }
                    found = Some(tag.value.as_str());
                }
            }
        }
    }
    Ok(found)
}

#[inline(always)]
pub(crate) fn is_pgn_ws(b: u8) -> bool {
    WS_LUT[b as usize]
}

#[inline(always)]
pub(crate) fn is_token_delim(b: u8) -> bool {
    TOKEN_DELIM_LUT[b as usize]
}

#[inline]
pub(crate) fn match_termination_at(input: &[u8], pos: usize) -> Option<(GameTermination, usize)> {
    let rest = &input[pos..];
    if rest.is_empty() {
        return None;
    }
    match rest[0] {
        b'*' => Some((GameTermination::Star, 1)),
        b'1' => {
            if rest.len() >= 3
                && rest[1] == b'-'
                && rest[2] == b'0'
                && (rest.len() == 3 || TOKEN_DELIM_LUT[rest[3] as usize])
            {
                Some((GameTermination::WhiteWins, 3))
            } else if rest.len() >= 7
                && rest[1..7] == *b"/2-1/2"
                && (rest.len() == 7 || TOKEN_DELIM_LUT[rest[7] as usize])
            {
                Some((GameTermination::Draw, 7))
            } else {
                None
            }
        }
        b'0' => {
            if rest.len() >= 3
                && rest[1] == b'-'
                && rest[2] == b'1'
                && (rest.len() == 3 || TOKEN_DELIM_LUT[rest[3] as usize])
            {
                Some((GameTermination::BlackWins, 3))
            } else {
                None
            }
        }
        _ => None,
    }
}

#[inline(always)]
fn match_termination_at_dash(
    input: &[u8],
    dash_pos: usize,
    rec_start: usize,
) -> Option<(GameTermination, usize)> {
    let total = input.len();
    if dash_pos >= 1 && dash_pos + 1 < total {
        let prev = input[dash_pos - 1];
        let next = input[dash_pos + 1];
        if prev == b'1'
            && next == b'0'
            && (dash_pos - 1 == rec_start || TOKEN_DELIM_LUT[input[dash_pos - 2] as usize])
            && (dash_pos + 2 == total || TOKEN_DELIM_LUT[input[dash_pos + 2] as usize])
        {
            return Some((GameTermination::WhiteWins, dash_pos + 2));
        }
        if prev == b'0'
            && next == b'1'
            && (dash_pos - 1 == rec_start || TOKEN_DELIM_LUT[input[dash_pos - 2] as usize])
            && (dash_pos + 2 == total || TOKEN_DELIM_LUT[input[dash_pos + 2] as usize])
        {
            return Some((GameTermination::BlackWins, dash_pos + 2));
        }
        if prev == b'2'
            && next == b'1'
            && dash_pos >= 3
            && dash_pos + 4 <= total
            && input[dash_pos - 3] == b'1'
            && input[dash_pos - 2] == b'/'
            && input[dash_pos + 2] == b'/'
            && input[dash_pos + 3] == b'2'
            && (dash_pos - 3 == rec_start || TOKEN_DELIM_LUT[input[dash_pos - 4] as usize])
            && (dash_pos + 4 == total || TOKEN_DELIM_LUT[input[dash_pos + 4] as usize])
        {
            return Some((GameTermination::Draw, dash_pos + 4));
        }
    }
    None
}

#[inline(always)]
fn trim_ws_back(input: &[u8], floor: usize, mut end: usize) -> usize {
    while end > floor && WS_LUT[input[end - 1] as usize] {
        end -= 1;
    }
    end
}

/// Scan PGN input into a contiguous lossless [`PartitionSummary`] (`N01`, profile `P0`).
pub fn scan_partition(input: &[u8], options: &ParseOptions) -> (PartitionSummary, CoverageReport) {
    let mut records = Vec::new();
    let (trailing_gap, report) = scan_partition_with_observer(input, options, |span| {
        records.push(span);
        ControlFlow::Continue(())
    });
    let summary = PartitionSummary {
        total_bytes: input.len() as u64,
        records,
        trailing_gap,
        scan_report: report.clone(),
    };
    (summary, report)
}

/// Scan PGN input emitting each [`RecordSpan`] to `observer` with cooperative cancellation (`N01`, `N09`).
pub fn scan_partition_with_observer<F>(
    input: &[u8],
    options: &ParseOptions,
    observer: F,
) -> (ByteSpan, CoverageReport)
where
    F: FnMut(RecordSpan) -> ControlFlow<()>,
{
    scan_partition_with_observer_inner(input, options, true, observer)
}

pub(crate) fn scan_partition_with_observer_inner<F>(
    input: &[u8],
    options: &ParseOptions,
    allow_leading_bom: bool,
    mut observer: F,
) -> (ByteSpan, CoverageReport)
where
    F: FnMut(RecordSpan) -> ControlFlow<()>,
{
    let mut report = CoverageReport::default();
    let total = input.len();
    let mut pos = 0usize;
    let mut gap_start = 0usize;
    let mut next_record_id = 0u64;

    // Offset-0 UTF-8 BOM is owned exclusively by leading_gap (`Erratum C4(a)`).
    let bom_end = if allow_leading_bom && input.len() >= 3 && input[..3] == UTF8_BOM {
        pos = 3;
        3
    } else {
        0
    };

    let cancel = options.cancel.as_ref();
    let strict = options.parse_mode == ParseMode::Strict;
    let max_tags = options.budget.max_tags_per_record;
    let max_comment = options.budget.max_comment_bytes;
    let max_work_mem = options.budget.max_working_memory_bytes;
    let max_rav = options.budget.max_rav_depth;

    let mut pending_gap_error = false;
    let mut in_record = false;
    let mut in_movetext = false;
    let mut rec_start = 0usize;
    let mut rec_last_non_ws_end = 0usize;
    let mut rec_had_error = false;
    let mut rec_had_unclosed = false;
    let mut rav_depth = 0usize;
    let mut tag_count = 0usize;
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

        // Fast P0 entry: skip canonical tag block and transition straight into movetext skip
        if !in_record && cancel.is_none() && input[pos] == b'[' {
            let (consumed, last_end, skipped) = skip_canonical_tag_block(&input[pos..], max_tags);
            if skipped > 0 {
                in_record = true;
                in_movetext = false;
                rec_start = pos;
                rec_last_non_ws_end = pos + last_end;
                rec_had_error = pending_gap_error;
                pending_gap_error = false;
                rec_had_unclosed = false;
                rav_depth = 0;
                tag_count = skipped;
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
                } else {
                    continue;
                }
            }
        }

        // Fast SWAR movetext loop when inside movetext (with inline O-O castling dash skip)
        if in_record && in_movetext {
            if rav_depth == 0 {
                loop {
                    pos += find_p0_movetext_special_depth0(&input[pos..]);
                    if pos >= total {
                        break;
                    }
                    if input[pos] == b'-' {
                        // Fast reject castling (`O-O`, `O-O-O`) and non-result dashes (~65% of dashes)
                        if pos == 0 || !matches!(input[pos - 1], b'1' | b'0' | b'2') {
                            pos += 1;
                            continue;
                        }
                        if let Some((marker, end_pos)) =
                            match_termination_at_dash(input, pos, rec_start)
                        {
                            pos = end_pos;
                            rec_last_non_ws_end = end_pos;
                            let id = RecordId(next_record_id);
                            let status = if rec_had_error {
                                report.error_records += 1;
                                RecordStatus::RecoveredWithErrors(Some(marker))
                            } else {
                                RecordStatus::Terminated(marker)
                            };
                            let span = RecordSpan {
                                id,
                                preceding_gap: ByteSpan::new(gap_start as u64, rec_start as u64),
                                trimmed_range: ByteSpan::new(
                                    rec_start as u64,
                                    rec_last_non_ws_end as u64,
                                ),
                                status,
                                coverage: CoverageLevel::StructuralOnly,
                            };
                            report.committed_records += 1;
                            next_record_id += 1;
                            gap_start = rec_last_non_ws_end;
                            in_record = false;
                            in_movetext = false;
                            rec_had_error = false;
                            rec_had_unclosed = false;
                            tag_count = 0;

                            if observer(span).is_break() {
                                report.observer_stopped = true;
                                report.consumed_bytes = rec_last_non_ws_end as u64;
                                return (
                                    ByteSpan::new(rec_last_non_ws_end as u64, total as u64),
                                    report,
                                );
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
                if !in_record || pos >= total {
                    continue;
                }
            } else {
                pos += find_p0_movetext_special_nested(&input[pos..]);
                if pos >= total {
                    break;
                }
            }
            let b = input[pos];
            match b {
                0 => {
                    report.diagnostics.push(Diagnostic {
                        record_id: Some(RecordId(next_record_id)),
                        span: ByteSpan::new(pos as u64, (pos + 1) as u64),
                        kind: DiagnosticKind::NulByte,
                        detail: "NUL byte (0x00) is forbidden".into(),
                    });
                    report.error_records += 1;
                    fatal_stop = true;
                    break;
                }
                b'-' => {
                    pos += 1;
                    continue;
                }
                b'*' => {
                    // Only reachable at rav_depth == 0
                    pos += 1;
                    rec_last_non_ws_end = pos;
                    let id = RecordId(next_record_id);
                    let status = if rec_had_error {
                        report.error_records += 1;
                        RecordStatus::RecoveredWithErrors(Some(GameTermination::Star))
                    } else {
                        RecordStatus::Terminated(GameTermination::Star)
                    };
                    let span = RecordSpan {
                        id,
                        preceding_gap: ByteSpan::new(gap_start as u64, rec_start as u64),
                        trimmed_range: ByteSpan::new(rec_start as u64, rec_last_non_ws_end as u64),
                        status,
                        coverage: CoverageLevel::StructuralOnly,
                    };
                    report.committed_records += 1;
                    next_record_id += 1;
                    gap_start = rec_last_non_ws_end;
                    in_record = false;
                    in_movetext = false;
                    rec_had_error = false;
                    rec_had_unclosed = false;
                    tag_count = 0;

                    if observer(span).is_break() {
                        report.observer_stopped = true;
                        report.consumed_bytes = rec_last_non_ws_end as u64;
                        return (
                            ByteSpan::new(rec_last_non_ws_end as u64, total as u64),
                            report,
                        );
                    }
                    continue;
                }
                b'[' => {
                    // Only reachable at rav_depth == 0: ends incomplete previous record!
                    let rec_end = trim_ws_back(input, rec_last_non_ws_end.max(rec_start), pos);
                    let id = RecordId(next_record_id);
                    report.diagnostics.push(Diagnostic {
                        record_id: Some(id),
                        span: ByteSpan::new(rec_end as u64, rec_end as u64),
                        kind: DiagnosticKind::IncompleteRecord,
                        detail: "record ended before next tag without game termination marker"
                            .into(),
                    });
                    report.incomplete_records += 1;
                    let span = RecordSpan {
                        id,
                        preceding_gap: ByteSpan::new(gap_start as u64, rec_start as u64),
                        trimmed_range: ByteSpan::new(rec_start as u64, rec_end as u64),
                        status: if rec_had_error && !strict {
                            RecordStatus::RecoveredWithErrors(None)
                        } else {
                            RecordStatus::Incomplete
                        },
                        coverage: CoverageLevel::StructuralOnly,
                    };
                    report.committed_records += 1;
                    next_record_id += 1;
                    gap_start = rec_end;
                    in_record = false;
                    in_movetext = false;
                    rec_had_error = false;
                    rec_had_unclosed = false;
                    tag_count = 0;

                    if observer(span).is_break() {
                        report.observer_stopped = true;
                        report.consumed_bytes = rec_end as u64;
                        return (ByteSpan::new(rec_end as u64, total as u64), report);
                    }
                    // Fall through on next iteration to parse `[` tag of new record
                    continue;
                }
                b'{' => {
                    let start = pos;
                    pos += 1;
                    let (rel, _) = find_brace_end_or_nul(&input[pos..]);
                    pos += rel;
                    if pos < total && input[pos] == 0 {
                        report.diagnostics.push(Diagnostic {
                            record_id: Some(RecordId(next_record_id)),
                            span: ByteSpan::new(pos as u64, (pos + 1) as u64),
                            kind: DiagnosticKind::NulByte,
                            detail: "NUL byte inside brace comment".into(),
                        });
                        report.error_records += 1;
                        fatal_stop = true;
                        break;
                    }
                    let closed = pos < total && input[pos] == b'}';
                    if closed {
                        pos += 1;
                    }
                    let inner_len = if closed {
                        pos - start - 2
                    } else {
                        pos - start - 1
                    };
                    if inner_len > max_comment {
                        report.diagnostics.push(Diagnostic {
                            record_id: Some(RecordId(next_record_id)),
                            span: ByteSpan::new(start as u64, pos as u64),
                            kind: DiagnosticKind::BudgetExceeded(BudgetDimension::CommentBytes),
                            detail: format!(
                                "comment length {inner_len} exceeds max_comment_bytes {max_comment}"
                            ),
                        });
                        report.error_records += 1;
                        fatal_stop = true;
                        break;
                    }
                    if inner_len > max_work_mem {
                        report.diagnostics.push(Diagnostic {
                            record_id: Some(RecordId(next_record_id)),
                            span: ByteSpan::new(start as u64, pos as u64),
                            kind: DiagnosticKind::BudgetExceeded(
                                BudgetDimension::WorkingMemoryBytes,
                            ),
                            detail: "comment exceeds max_working_memory_bytes".into(),
                        });
                        report.error_records += 1;
                        fatal_stop = true;
                        break;
                    }
                    if !closed {
                        report.diagnostics.push(Diagnostic {
                            record_id: Some(RecordId(next_record_id)),
                            span: ByteSpan::new(start as u64, pos as u64),
                            kind: DiagnosticKind::UnclosedComment,
                            detail: "unclosed brace comment at EOF".into(),
                        });
                        rec_had_error = true;
                        rec_had_unclosed = true;
                    }
                    rec_last_non_ws_end = pos;
                    continue;
                }
                b';' => {
                    let start = pos;
                    pos += 1;
                    let (rel, _) = find_nl_or_nul(&input[pos..]);
                    pos += rel;
                    if pos < total && input[pos] == 0 {
                        report.diagnostics.push(Diagnostic {
                            record_id: Some(RecordId(next_record_id)),
                            span: ByteSpan::new(pos as u64, (pos + 1) as u64),
                            kind: DiagnosticKind::NulByte,
                            detail: "NUL byte inside semicolon comment".into(),
                        });
                        report.error_records += 1;
                        fatal_stop = true;
                        break;
                    }
                    let content_end = if pos > start + 1 && input[pos - 1] == b'\r' {
                        pos - 1
                    } else {
                        pos
                    };
                    let inner_len = content_end - (start + 1);
                    if inner_len > max_comment {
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
                    if inner_len > max_work_mem {
                        report.diagnostics.push(Diagnostic {
                            record_id: Some(RecordId(next_record_id)),
                            span: ByteSpan::new(start as u64, content_end as u64),
                            kind: DiagnosticKind::BudgetExceeded(
                                BudgetDimension::WorkingMemoryBytes,
                            ),
                            detail: "semicolon comment exceeds max_working_memory_bytes".into(),
                        });
                        report.error_records += 1;
                        fatal_stop = true;
                        break;
                    }
                    rec_last_non_ws_end = pos;
                    if pos < total && input[pos] == b'\n' {
                        pos += 1;
                    }
                    continue;
                }
                b'(' => {
                    rav_depth += 1;
                    if rav_depth > max_rav {
                        report.diagnostics.push(Diagnostic {
                            record_id: Some(RecordId(next_record_id)),
                            span: ByteSpan::new(pos as u64, (pos + 1) as u64),
                            kind: DiagnosticKind::BudgetExceeded(BudgetDimension::RavDepth),
                            detail: format!(
                                "RAV depth {rav_depth} exceeds max_rav_depth {max_rav}"
                            ),
                        });
                        report.error_records += 1;
                        fatal_stop = true;
                        break;
                    }
                    pos += 1;
                    rec_last_non_ws_end = pos;
                    continue;
                }
                b')' => {
                    if rav_depth == 0 {
                        report.diagnostics.push(Diagnostic {
                            record_id: Some(RecordId(next_record_id)),
                            span: ByteSpan::new(pos as u64, (pos + 1) as u64),
                            kind: DiagnosticKind::UnexpectedVariationClose,
                            detail: "unexpected ')' outside variation".into(),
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
                    rec_last_non_ws_end = pos;
                    continue;
                }
                b'%' => {
                    if pos == bom_end || input[pos - 1] == b'\n' {
                        let (rel, _) = find_nl_or_nul(&input[pos..]);
                        pos += rel;
                        if pos < total && input[pos] == 0 {
                            report.diagnostics.push(Diagnostic {
                                record_id: Some(RecordId(next_record_id)),
                                span: ByteSpan::new(pos as u64, (pos + 1) as u64),
                                kind: DiagnosticKind::NulByte,
                                detail: "NUL byte inside % escape line".into(),
                            });
                            fatal_stop = true;
                            break;
                        }
                        rec_last_non_ws_end = pos;
                        if pos < total && input[pos] == b'\n' {
                            pos += 1;
                        }
                    } else {
                        pos += 1;
                    }
                    continue;
                }
                0xEF => {
                    if pos > 0 && pos + 3 <= total && input[pos..pos + 3] == UTF8_BOM {
                        report.diagnostics.push(Diagnostic {
                            record_id: Some(RecordId(next_record_id)),
                            span: ByteSpan::new(pos as u64, (pos + 3) as u64),
                            kind: DiagnosticKind::NonLeadingBom,
                            detail: "UTF-8 BOM at non-zero byte offset outside comment/quote"
                                .into(),
                        });
                        if strict {
                            report.error_records += 1;
                            fatal_stop = true;
                            break;
                        }
                        rec_had_error = true;
                        pos += 3;
                        rec_last_non_ws_end = pos;
                    } else {
                        pos += 1;
                    }
                    continue;
                }
                _ => {
                    // Other non-ASCII byte in movetext
                    pos += 1;
                    continue;
                }
            }
        }

        // Gap or Tag-header section (`!in_record || !in_movetext`)
        let b = input[pos];

        if WS_LUT[b as usize] {
            pos += 1;
            continue;
        }

        if b == 0 {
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
                rec_last_non_ws_end = pos + 3;
            } else {
                pending_gap_error = true;
            }
            pos += 3;
            continue;
        }

        if b == b'%' && (pos == bom_end || input[pos - 1] == b'\n') {
            let (rel, _) = find_nl_or_nul(&input[pos..]);
            pos += rel;
            if pos < total && input[pos] == 0 {
                report.diagnostics.push(Diagnostic {
                    record_id: in_record.then_some(RecordId(next_record_id)),
                    span: ByteSpan::new(pos as u64, (pos + 1) as u64),
                    kind: DiagnosticKind::NulByte,
                    detail: "NUL byte inside % escape line".into(),
                });
                fatal_stop = true;
                break;
            }
            if in_record {
                rec_last_non_ws_end = pos;
            }
            if pos < total && input[pos] == b'\n' {
                pos += 1;
            }
            continue;
        }

        // Tag pair `[Name "Value"]` — tight fast-skip loop across consecutive canonical tag lines
        if b == b'[' {
            if !in_record {
                in_record = true;
                in_movetext = false;
                rec_start = pos;
                rec_had_error = pending_gap_error;
                pending_gap_error = false;
                rec_had_unclosed = false;
                rav_depth = 0;
                tag_count = 0;
            }

            // Fast-skip an entire consecutive block of canonical tag lines in one 8-byte SWAR pass
            if cancel.is_none() && tag_count < max_tags {
                let (consumed, last_end, skipped) =
                    skip_canonical_tag_block(&input[pos..], max_tags - tag_count);
                if skipped > 0 {
                    tag_count += skipped;
                    rec_last_non_ws_end = pos + last_end;
                    pos += consumed;
                    while pos < total && (input[pos] == b'\n' || input[pos] == b'\r') {
                        pos += 1;
                    }
                    if pos >= total || input[pos] != b'[' {
                        continue;
                    }
                }
            }

            tag_count += 1;
            if tag_count > max_tags {
                report.diagnostics.push(Diagnostic {
                    record_id: Some(RecordId(next_record_id)),
                    span: ByteSpan::new(pos as u64, (pos + 1) as u64),
                    kind: DiagnosticKind::BudgetExceeded(BudgetDimension::TagsPerRecord),
                    detail: format!("tag count {tag_count} exceeds max_tags_per_record {max_tags}"),
                });
                report.error_records += 1;
                fatal_stop = true;
                break;
            }

            let tag_open = pos;
            pos += 1;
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
                            report.diagnostics.push(Diagnostic {
                                record_id: Some(RecordId(next_record_id)),
                                span: ByteSpan::new(pos as u64, (pos + 1) as u64),
                                kind: DiagnosticKind::NulByte,
                                detail: "NUL byte inside tag".into(),
                            });
                            report.error_records += 1;
                            fatal_stop = true;
                            break;
                        }
                        b'\\' => {
                            pos += 1;
                            if pos < total {
                                if input[pos] == 0 {
                                    report.diagnostics.push(Diagnostic {
                                        record_id: Some(RecordId(next_record_id)),
                                        span: ByteSpan::new(pos as u64, (pos + 1) as u64),
                                        kind: DiagnosticKind::NulByte,
                                        detail: "NUL byte inside tag".into(),
                                    });
                                    report.error_records += 1;
                                    fatal_stop = true;
                                    break;
                                }
                                pos += 1;
                            }
                        }
                        b'"' => {
                            in_quote = false;
                            pos += 1;
                        }
                        b'\n' => {
                            report.diagnostics.push(Diagnostic {
                                record_id: Some(RecordId(next_record_id)),
                                span: ByteSpan::new(tag_open as u64, pos as u64),
                                kind: DiagnosticKind::UnclosedTag,
                                detail: "newline inside quoted tag value".into(),
                            });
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
                            report.diagnostics.push(Diagnostic {
                                record_id: Some(RecordId(next_record_id)),
                                span: ByteSpan::new(pos as u64, (pos + 1) as u64),
                                kind: DiagnosticKind::NulByte,
                                detail: "NUL byte inside tag".into(),
                            });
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
                            report.diagnostics.push(Diagnostic {
                                record_id: Some(RecordId(next_record_id)),
                                span: ByteSpan::new(tag_open as u64, pos as u64),
                                kind: DiagnosticKind::UnclosedTag,
                                detail: "unclosed tag header before newline".into(),
                            });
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
            if !closed && !rec_had_unclosed {
                report.diagnostics.push(Diagnostic {
                    record_id: Some(RecordId(next_record_id)),
                    span: ByteSpan::new(tag_open as u64, pos as u64),
                    kind: DiagnosticKind::UnclosedTag,
                    detail: "unclosed tag header at EOF".into(),
                });
                rec_had_error = true;
                rec_had_unclosed = true;
            }
            rec_last_non_ws_end = pos;
            if rec_had_unclosed && strict {
                let id = RecordId(next_record_id);
                report.incomplete_records += 1;
                report.error_records += 1;
                let span = RecordSpan {
                    id,
                    preceding_gap: ByteSpan::new(gap_start as u64, rec_start as u64),
                    trimmed_range: ByteSpan::new(rec_start as u64, rec_last_non_ws_end as u64),
                    status: RecordStatus::Incomplete,
                    coverage: CoverageLevel::StructuralOnly,
                };
                report.committed_records += 1;
                gap_start = rec_last_non_ws_end;
                in_record = false;
                let _ = observer(span);
                fatal_stop = true;
                break;
            }
            continue;
        }

        // Inter-tag or pre-movetext brace comment `{...}`: starts a record if outside one,
        // validates NUL/budgets/closure, and stays outside movetext so subsequent tags belong
        // to the same record (`Fix 2.2`).
        if b == b'{' {
            if !in_record {
                in_record = true;
                in_movetext = false;
                rec_start = pos;
                rec_had_error = pending_gap_error;
                pending_gap_error = false;
                rec_had_unclosed = false;
                rav_depth = 0;
                tag_count = 0;
            }
            let start = pos;
            pos += 1;
            let (rel, _) = find_brace_end_or_nul(&input[pos..]);
            pos += rel;
            if pos < total && input[pos] == 0 {
                report.diagnostics.push(Diagnostic {
                    record_id: Some(RecordId(next_record_id)),
                    span: ByteSpan::new(pos as u64, (pos + 1) as u64),
                    kind: DiagnosticKind::NulByte,
                    detail: "NUL byte inside brace comment".into(),
                });
                report.error_records += 1;
                fatal_stop = true;
                break;
            }
            let closed = pos < total && input[pos] == b'}';
            if closed {
                pos += 1;
            }
            let inner_len = if closed {
                pos - start - 2
            } else {
                pos - start - 1
            };
            if inner_len > max_comment {
                report.diagnostics.push(Diagnostic {
                    record_id: Some(RecordId(next_record_id)),
                    span: ByteSpan::new(start as u64, pos as u64),
                    kind: DiagnosticKind::BudgetExceeded(BudgetDimension::CommentBytes),
                    detail: format!(
                        "comment length {inner_len} exceeds max_comment_bytes {max_comment}"
                    ),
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
            if !closed {
                report.diagnostics.push(Diagnostic {
                    record_id: Some(RecordId(next_record_id)),
                    span: ByteSpan::new(start as u64, pos as u64),
                    kind: DiagnosticKind::UnclosedComment,
                    detail: "unclosed brace comment at EOF".into(),
                });
                rec_had_error = true;
                rec_had_unclosed = true;
            }
            rec_last_non_ws_end = pos;
            continue;
        }

        // Inter-tag or pre-movetext semicolon comment `;...\n`: does NOT transition into movetext.
        if b == b';' {
            if !in_record {
                in_record = true;
                in_movetext = false;
                rec_start = pos;
                rec_had_error = pending_gap_error;
                pending_gap_error = false;
                rec_had_unclosed = false;
                rav_depth = 0;
                tag_count = 0;
            }
            let start = pos;
            pos += 1;
            let (rel, _) = find_nl_or_nul(&input[pos..]);
            pos += rel;
            if pos < total && input[pos] == 0 {
                report.diagnostics.push(Diagnostic {
                    record_id: Some(RecordId(next_record_id)),
                    span: ByteSpan::new(pos as u64, (pos + 1) as u64),
                    kind: DiagnosticKind::NulByte,
                    detail: "NUL byte inside semicolon comment".into(),
                });
                report.error_records += 1;
                fatal_stop = true;
                break;
            }
            let content_end = if pos > start + 1 && input[pos - 1] == b'\r' {
                pos - 1
            } else {
                pos
            };
            let inner_len = content_end - (start + 1);
            if inner_len > max_comment {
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
            if inner_len > max_work_mem {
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
            rec_last_non_ws_end = pos;
            if pos < total && input[pos] == b'\n' {
                pos += 1;
            }
            continue;
        }

        // Entering movetext (or tagless record) — hand off directly to SWAR movetext loop
        if !in_record {
            in_record = true;
            rec_start = pos;
            rec_last_non_ws_end = pos;
            rec_had_error = pending_gap_error;
            pending_gap_error = false;
            rec_had_unclosed = false;
            rav_depth = 0;
            tag_count = 0;
        }
        in_movetext = true;
    }

    // Finalize trailing incomplete record if any (and not stopped by fatal error)
    if in_record && !fatal_stop {
        let final_end = trim_ws_back(input, rec_last_non_ws_end.max(rec_start), pos);
        let id = RecordId(next_record_id);
        if rav_depth > 0 {
            report.diagnostics.push(Diagnostic {
                record_id: Some(id),
                span: ByteSpan::new(final_end as u64, final_end as u64),
                kind: DiagnosticKind::UnclosedVariation,
                detail: format!("{rav_depth} unclosed variation(s) at EOF"),
            });
            rec_had_unclosed = true;
        }
        if !rec_had_unclosed {
            report.diagnostics.push(Diagnostic {
                record_id: Some(id),
                span: ByteSpan::new(final_end as u64, final_end as u64),
                kind: DiagnosticKind::IncompleteRecord,
                detail: "record ended at EOF without game termination marker".into(),
            });
        }
        report.incomplete_records += 1;
        let span = RecordSpan {
            id,
            preceding_gap: ByteSpan::new(gap_start as u64, rec_start as u64),
            trimmed_range: ByteSpan::new(rec_start as u64, final_end as u64),
            status: RecordStatus::Incomplete,
            coverage: CoverageLevel::StructuralOnly,
        };
        report.committed_records += 1;
        gap_start = final_end;
        let _ = observer(span);
    }

    report.consumed_bytes = pos as u64;
    report.decoder_verified = !fatal_stop;
    (ByteSpan::new(gap_start as u64, total as u64), report)
}

/// Extract all tags from a single record slice in input order (`N02`, profile `P1`).
pub fn extract_record_tags(
    record_bytes: &[u8],
    base_offset: u64,
    record_id: Option<RecordId>,
    options: &ParseOptions,
) -> Result<(Vec<OwnedTag>, Vec<Diagnostic>, bool), Vec<Diagnostic>> {
    let mut tags = Vec::new();
    let mut diagnostics = Vec::new();
    let mut had_error = false;
    let mut pos = 0usize;
    let total = record_bytes.len();
    let mut at_line_start = true;

    while pos < total {
        let b = record_bytes[pos];
        if b == 0 {
            diagnostics.push(Diagnostic {
                record_id,
                span: ByteSpan::new(base_offset + pos as u64, base_offset + pos as u64 + 1),
                kind: DiagnosticKind::NulByte,
                detail: "NUL byte in tag section".into(),
            });
            return Err(diagnostics);
        }
        if is_pgn_ws(b) {
            if b == b'\n' {
                at_line_start = true;
            }
            pos += 1;
            continue;
        }
        if b == b'%' && at_line_start {
            while pos < total && record_bytes[pos] != b'\n' {
                pos += 1;
            }
            if pos < total {
                pos += 1;
                at_line_start = true;
            }
            continue;
        }
        at_line_start = false;
        if b != b'[' {
            // Reached movetext
            break;
        }

        let tag_start = pos;
        pos += 1;
        while pos < total && is_pgn_ws(record_bytes[pos]) {
            pos += 1;
        }
        let name_start = pos;
        while pos < total
            && !is_pgn_ws(record_bytes[pos])
            && record_bytes[pos] != b'"'
            && record_bytes[pos] != b']'
        {
            pos += 1;
        }
        let name_end = pos;
        if name_end == name_start {
            diagnostics.push(Diagnostic {
                record_id,
                span: ByteSpan::new(base_offset + tag_start as u64, base_offset + pos as u64),
                kind: DiagnosticKind::MalformedTag,
                detail: "empty tag name".into(),
            });
            if options.parse_mode == ParseMode::Strict {
                return Err(diagnostics);
            }
            had_error = true;
        }
        let name_len = name_end - name_start;
        if name_len > options.budget.max_tag_name_bytes {
            diagnostics.push(Diagnostic {
                record_id,
                span: ByteSpan::new(
                    base_offset + name_start as u64,
                    base_offset + name_end as u64,
                ),
                kind: DiagnosticKind::BudgetExceeded(BudgetDimension::TagNameBytes),
                detail: "tag name exceeds max_tag_name_bytes".into(),
            });
            return Err(diagnostics);
        }

        let Ok((name, name_err)) = decode_utf8_checked(
            &record_bytes[name_start..name_end],
            base_offset + name_start as u64,
            record_id,
            options.parse_mode,
            &mut diagnostics,
        ) else {
            return Err(diagnostics);
        };
        had_error |= name_err;

        while pos < total && is_pgn_ws(record_bytes[pos]) {
            pos += 1;
        }
        if pos >= total || record_bytes[pos] != b'"' {
            diagnostics.push(Diagnostic {
                record_id,
                span: ByteSpan::new(base_offset + tag_start as u64, base_offset + pos as u64),
                kind: DiagnosticKind::MalformedTag,
                detail: "expected '\"' starting tag value".into(),
            });
            if options.parse_mode == ParseMode::Strict {
                return Err(diagnostics);
            }
            had_error = true;
            while pos < total && record_bytes[pos] != b']' && record_bytes[pos] != b'\n' {
                pos += 1;
            }
            if pos < total && record_bytes[pos] == b']' {
                pos += 1;
            }
            continue;
        }

        pos += 1; // skip opening '"'
        let val_start = pos;
        let mut escaped = false;
        let mut val_closed = false;
        while pos < total {
            let c = record_bytes[pos];
            if c == 0 {
                diagnostics.push(Diagnostic {
                    record_id,
                    span: ByteSpan::new(base_offset + pos as u64, base_offset + pos as u64 + 1),
                    kind: DiagnosticKind::NulByte,
                    detail: "NUL byte inside tag value".into(),
                });
                return Err(diagnostics);
            }
            if escaped {
                escaped = false;
                pos += 1;
            } else if c == b'\\' {
                escaped = true;
                pos += 1;
            } else if c == b'"' {
                val_closed = true;
                break;
            } else if c == b'\n' {
                break;
            } else {
                pos += 1;
            }
        }
        let val_end = pos;
        if !val_closed {
            diagnostics.push(Diagnostic {
                record_id,
                span: ByteSpan::new(base_offset + tag_start as u64, base_offset + val_end as u64),
                kind: DiagnosticKind::UnclosedTag,
                detail: "unclosed tag value".into(),
            });
            if options.parse_mode == ParseMode::Strict {
                return Err(diagnostics);
            }
            had_error = true;
            continue;
        }
        pos += 1; // skip closing '"'

        let Ok((raw_val, val_err)) = decode_utf8_checked(
            &record_bytes[val_start..val_end],
            base_offset + val_start as u64,
            record_id,
            options.parse_mode,
            &mut diagnostics,
        ) else {
            return Err(diagnostics);
        };
        had_error |= val_err;
        let decoded_val = unescape_tag_value(&raw_val);
        if decoded_val.len() > options.budget.max_tag_value_bytes {
            diagnostics.push(Diagnostic {
                record_id,
                span: ByteSpan::new(base_offset + val_start as u64, base_offset + val_end as u64),
                kind: DiagnosticKind::BudgetExceeded(BudgetDimension::TagValueBytes),
                detail: "tag value exceeds max_tag_value_bytes".into(),
            });
            return Err(diagnostics);
        }

        while pos < total && is_pgn_ws(record_bytes[pos]) {
            pos += 1;
        }
        if pos >= total || record_bytes[pos] != b']' {
            diagnostics.push(Diagnostic {
                record_id,
                span: ByteSpan::new(base_offset + tag_start as u64, base_offset + pos as u64),
                kind: DiagnosticKind::UnclosedTag,
                detail: "missing closing ']' on tag".into(),
            });
            if options.parse_mode == ParseMode::Strict {
                return Err(diagnostics);
            }
            had_error = true;
            continue;
        }
        pos += 1; // skip ']'

        tags.push(OwnedTag {
            name,
            value: decoded_val,
            span: ByteSpan::new(base_offset + tag_start as u64, base_offset + pos as u64),
        });
        if tags.len() > options.budget.max_tags_per_record {
            diagnostics.push(Diagnostic {
                record_id,
                span: ByteSpan::new(base_offset + tag_start as u64, base_offset + pos as u64),
                kind: DiagnosticKind::BudgetExceeded(BudgetDimension::TagsPerRecord),
                detail: "tag count exceeds max_tags_per_record".into(),
            });
            return Err(diagnostics);
        }
    }

    Ok((tags, diagnostics, had_error))
}

/// Split multi-game PGN bytes into exact per-game byte ranges using PgnVault's
/// native Edwards 1994 lexical scanner.
///
/// Uses `scan_partition` in `ParseMode::Tolerant` with unbounded per-record
/// budgets on admitted NUL-free inputs (handling UTF-8 BOM, column-0 `%` escapes,
/// quoted strings inside tags, inter-tag `{...}` / `;...` comments across blank
/// lines, RAV-nested termination markers, and adjacent/incomplete games).
/// If malformed input contains NUL bytes that stop `scan_partition`, falls back
/// to a token-aware range splitter so callers do not silently lose trailing records.
pub fn split_game_ranges(bytes: &[u8]) -> Vec<std::ops::Range<usize>> {
    if bytes.is_empty() {
        return Vec::new();
    }
    let options = ParseOptions {
        parse_mode: ParseMode::Tolerant,
        duplicate_tag_policy: DuplicateTagPolicy::LastWins,
        nag_policy: NagPolicy::ExtendedU16,
        budget: crate::policy::ResourceBudget {
            max_tags_per_record: usize::MAX,
            max_tag_name_bytes: usize::MAX,
            max_tag_value_bytes: usize::MAX,
            max_comment_bytes: usize::MAX,
            max_rav_depth: usize::MAX,
            max_moves_per_record: usize::MAX,
            max_working_memory_bytes: usize::MAX,
            stream_buffer_capacity: 64 * 1024,
        },
        cancel: None,
    };
    let (partition, report) = scan_partition(bytes, &options);
    if report.consumed_bytes as usize == bytes.len() {
        return partition
            .records
            .into_iter()
            .filter_map(|r| {
                let s = r.trimmed_range.start as usize;
                let e = r.trimmed_range.end as usize;
                (s < e).then_some(s..e)
            })
            .collect();
    }
    split_game_ranges_fallback(bytes)
}

/// Split multi-game PGN bytes into owned UTF-8 strings (`\r\n` normalized to `\n`).
pub fn split_games(bytes: &[u8]) -> Vec<String> {
    split_game_ranges(bytes)
        .into_iter()
        .map(|range| String::from_utf8_lossy(&bytes[range]).replace("\r\n", "\n"))
        .collect()
}

#[cold]
fn split_game_ranges_fallback(bytes: &[u8]) -> Vec<std::ops::Range<usize>> {
    let len = bytes.len();
    let mut ranges = Vec::new();
    let mut pos = if bytes.starts_with(&UTF8_BOM) { 3 } else { 0 };
    let mut at_line_start = true;
    let mut in_record = false;
    let mut in_movetext = false;
    let mut rec_start = 0usize;
    let mut rec_last_non_ws_end = 0usize;
    let mut rav_depth = 0usize;

    #[inline]
    fn is_ws(b: u8) -> bool {
        matches!(b, b' ' | b'\t' | b'\r' | b'\n' | 0x0B | 0x0C)
    }

    #[inline]
    fn is_delim(b: u8) -> bool {
        is_ws(b) || matches!(b, b'[' | b']' | b'{' | b'}' | b';' | b'(' | b')' | b'*')
    }

    #[inline]
    fn match_term(bytes: &[u8], pos: usize) -> Option<usize> {
        let rem = &bytes[pos..];
        let l = if rem.starts_with(b"*") {
            1
        } else if rem.starts_with(b"1-0") || rem.starts_with(b"0-1") {
            3
        } else if rem.starts_with(b"1/2-1/2") {
            7
        } else {
            return None;
        };
        if pos + l == bytes.len() || is_delim(bytes[pos + l]) {
            Some(l)
        } else {
            None
        }
    }

    while pos < len {
        let b = bytes[pos];
        if is_ws(b) {
            at_line_start = b == b'\n';
            pos += 1;
            continue;
        }
        if b == b'%' && at_line_start {
            while pos < len && bytes[pos] != b'\n' {
                pos += 1;
            }
            if pos < len {
                pos += 1;
            }
            at_line_start = true;
            continue;
        }
        at_line_start = false;
        if b == b'{' {
            if !in_record {
                in_record = true;
                in_movetext = true;
                rec_start = pos;
                rav_depth = 0;
            }
            pos += 1;
            while pos < len && bytes[pos] != b'}' {
                pos += 1;
            }
            if pos < len {
                pos += 1;
            }
            rec_last_non_ws_end = pos;
            continue;
        }
        if b == b';' {
            if !in_record {
                in_record = true;
                in_movetext = true;
                rec_start = pos;
                rav_depth = 0;
            }
            while pos < len && bytes[pos] != b'\n' {
                pos += 1;
            }
            rec_last_non_ws_end = pos;
            if pos < len {
                pos += 1;
                at_line_start = true;
            }
            continue;
        }
        if b == b'[' && rav_depth == 0 {
            if in_record && in_movetext && rec_start < rec_last_non_ws_end {
                ranges.push(rec_start..rec_last_non_ws_end);
                in_record = false;
                in_movetext = false;
            }
            if !in_record {
                in_record = true;
                in_movetext = false;
                rec_start = pos;
                rav_depth = 0;
            }
            pos += 1;
            let mut in_quote = false;
            let mut escaped = false;
            while pos < len {
                let c = bytes[pos];
                pos += 1;
                if in_quote {
                    if escaped {
                        escaped = false;
                    } else if c == b'\\' {
                        escaped = true;
                    } else if c == b'"' {
                        in_quote = false;
                    } else if c == b'\n' {
                        at_line_start = true;
                        break;
                    }
                } else if c == b'"' {
                    in_quote = true;
                } else if c == b']' {
                    break;
                } else if c == b'\n' {
                    at_line_start = true;
                    break;
                }
            }
            rec_last_non_ws_end = pos;
            continue;
        }
        if !in_record {
            in_record = true;
            in_movetext = true;
            rec_start = pos;
            rav_depth = 0;
        } else if !in_movetext {
            in_movetext = true;
        }
        if b == b'(' {
            rav_depth += 1;
            pos += 1;
            rec_last_non_ws_end = pos;
            continue;
        }
        if b == b')' {
            rav_depth = rav_depth.saturating_sub(1);
            pos += 1;
            rec_last_non_ws_end = pos;
            continue;
        }
        if rav_depth == 0
            && let Some(tlen) = match_term(bytes, pos)
        {
            pos += tlen;
            rec_last_non_ws_end = pos;
            if rec_start < rec_last_non_ws_end {
                ranges.push(rec_start..rec_last_non_ws_end);
            }
            in_record = false;
            in_movetext = false;
            rav_depth = 0;
            continue;
        }
        while pos < len && !is_delim(bytes[pos]) {
            pos += 1;
        }
        rec_last_non_ws_end = pos;
    }
    if in_record && rec_start < rec_last_non_ws_end {
        ranges.push(rec_start..rec_last_non_ws_end);
    }
    ranges
}
