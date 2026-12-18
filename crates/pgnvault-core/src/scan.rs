//! Structural boundary scanner and header selector (`N01`, `N02`, profiles `P0`/`P1`).

use std::ops::ControlFlow;

use crate::policy::{
    BudgetDimension, ByteSpan, CancelToken, CoverageLevel, CoverageReport, Diagnostic,
    DiagnosticKind, DuplicateTagPolicy, GameTermination, ParseMode, RecordId, RecordStatus,
    ResourceBudget,
};

/// UTF-8 Byte Order Mark bytes (`0xEF 0xBB 0xBF`).
pub const UTF8_BOM: [u8; 3] = [0xEF, 0xBB, 0xBF];

/// Shared configuration for PGN scanning, lexing, and statistics (`N01`–`N09`).
#[derive(Clone, Debug)]
pub struct ParseOptions {
    pub parse_mode: ParseMode,
    pub budget: ResourceBudget,
    pub duplicate_tag_policy: DuplicateTagPolicy,
    pub cancel: Option<CancelToken>,
}

impl Default for ParseOptions {
    fn default() -> Self {
        Self {
            parse_mode: ParseMode::Strict,
            budget: ResourceBudget::default(),
            duplicate_tag_policy: DuplicateTagPolicy::LastWins,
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

#[inline]
pub(crate) fn is_pgn_ws(b: u8) -> bool {
    matches!(b, b' ' | b'\t' | b'\r' | b'\n' | 0x0B | 0x0C)
}

#[inline]
pub(crate) fn is_token_delim(b: u8) -> bool {
    is_pgn_ws(b)
        || matches!(
            b,
            b'[' | b']' | b'{' | b'}' | b'(' | b')' | b';' | b'"' | b'.' | b'*'
        )
}

pub(crate) fn match_termination_at(input: &[u8], pos: usize) -> Option<(GameTermination, usize)> {
    let rest = &input[pos..];
    if rest.starts_with(b"*") {
        return Some((GameTermination::Star, 1));
    }
    if rest.starts_with(b"1-0") && (rest.len() == 3 || is_token_delim(rest[3])) {
        return Some((GameTermination::WhiteWins, 3));
    }
    if rest.starts_with(b"0-1") && (rest.len() == 3 || is_token_delim(rest[3])) {
        return Some((GameTermination::BlackWins, 3));
    }
    if rest.starts_with(b"1/2-1/2") && (rest.len() == 7 || is_token_delim(rest[7])) {
        return Some((GameTermination::Draw, 7));
    }
    None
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
    };
    (summary, report)
}

/// Scan PGN input emitting each [`RecordSpan`] to `observer` with cooperative cancellation (`N01`, `N09`).
pub fn scan_partition_with_observer<F>(
    input: &[u8],
    options: &ParseOptions,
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
    if input.len() >= 3 && input[..3] == UTF8_BOM {
        pos = 3;
    }

    let mut at_line_start = true;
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
        if let Some(cancel) = &options.cancel
            && cancel.is_cancelled()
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

        let b = input[pos];

        // NUL byte ALWAYS fails in both Strict and Tolerant modes (`Erratum C4(c)`).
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

        // Non-offset-0 UTF-8 BOM outside comments/quotes (`Erratum C4(a)`).
        if pos > 0 && pos + 3 <= total && input[pos..pos + 3] == UTF8_BOM {
            report.diagnostics.push(Diagnostic {
                record_id: in_record.then_some(RecordId(next_record_id)),
                span: ByteSpan::new(pos as u64, (pos + 3) as u64),
                kind: DiagnosticKind::NonLeadingBom,
                detail: "UTF-8 BOM at non-zero byte offset outside comment/quote".into(),
            });
            if options.parse_mode == ParseMode::Strict {
                if in_record {
                    report.error_records += 1;
                }
                fatal_stop = true;
                break;
            } else {
                if in_record {
                    rec_had_error = true;
                    rec_last_non_ws_end = pos + 3;
                } else {
                    pending_gap_error = true;
                }
                pos += 3;
                continue;
            }
        }

        // Whitespace
        if is_pgn_ws(b) {
            if b == b'\n' {
                at_line_start = true;
            }
            pos += 1;
            continue;
        }

        // Column-1 `%` escape line:
        // Before record 0 or between records -> owned by gap (`Erratum C4(a)`).
        // Inside a record -> part of record, ignored lexically, never terminates.
        if b == b'%' && at_line_start {
            let line_start = pos;
            while pos < total && input[pos] != b'\n' {
                if input[pos] == 0 {
                    report.diagnostics.push(Diagnostic {
                        record_id: in_record.then_some(RecordId(next_record_id)),
                        span: ByteSpan::new(pos as u64, (pos + 1) as u64),
                        kind: DiagnosticKind::NulByte,
                        detail: "NUL byte inside % escape line".into(),
                    });
                    fatal_stop = true;
                    break;
                }
                pos += 1;
            }
            if fatal_stop {
                break;
            }
            if in_record {
                rec_last_non_ws_end = pos;
            }
            if pos < total && input[pos] == b'\n' {
                pos += 1;
                at_line_start = true;
            } else {
                at_line_start = false;
            }
            let _ = line_start;
            continue;
        }

        at_line_start = false;

        // Tag pair `[Name "Value"]`
        if b == b'[' {
            // If we are already in movetext at depth 0, a new `[` starts the next record!
            if in_record && in_movetext && rav_depth == 0 {
                let rec_end = rec_last_non_ws_end;
                let id = RecordId(next_record_id);
                report.diagnostics.push(Diagnostic {
                    record_id: Some(id),
                    span: ByteSpan::new(rec_end as u64, rec_end as u64),
                    kind: DiagnosticKind::IncompleteRecord,
                    detail: "record ended before next tag without game termination marker".into(),
                });
                report.incomplete_records += 1;
                let span = RecordSpan {
                    id,
                    preceding_gap: ByteSpan::new(gap_start as u64, rec_start as u64),
                    trimmed_range: ByteSpan::new(rec_start as u64, rec_end as u64),
                    status: if rec_had_error && options.parse_mode == ParseMode::Tolerant {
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
            }

            tag_count += 1;
            if tag_count > options.budget.max_tags_per_record {
                report.diagnostics.push(Diagnostic {
                    record_id: Some(RecordId(next_record_id)),
                    span: ByteSpan::new(pos as u64, (pos + 1) as u64),
                    kind: DiagnosticKind::BudgetExceeded(BudgetDimension::TagsPerRecord),
                    detail: format!(
                        "tag count {} exceeds max_tags_per_record {}",
                        tag_count, options.budget.max_tags_per_record
                    ),
                });
                report.error_records += 1;
                fatal_stop = true;
                break;
            }

            let tag_open = pos;
            pos += 1;
            let mut in_quote = false;
            let mut escaped = false;
            let mut closed = false;
            while pos < total {
                let c = input[pos];
                if c == 0 {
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
                if in_quote {
                    if escaped {
                        escaped = false;
                    } else if c == b'\\' {
                        escaped = true;
                    } else if c == b'"' {
                        in_quote = false;
                    } else if c == b'\n' {
                        // Unclosed quote inside tag
                        report.diagnostics.push(Diagnostic {
                            record_id: Some(RecordId(next_record_id)),
                            span: ByteSpan::new(tag_open as u64, pos as u64),
                            kind: DiagnosticKind::UnclosedTag,
                            detail: "newline inside quoted tag value".into(),
                        });
                        rec_had_error = true;
                        rec_had_unclosed = true;
                        at_line_start = true;
                        pos += 1;
                        break;
                    }
                    pos += 1;
                } else {
                    if c == b'"' {
                        in_quote = true;
                        pos += 1;
                    } else if c == b']' {
                        pos += 1;
                        closed = true;
                        break;
                    } else if c == b'\n' {
                        report.diagnostics.push(Diagnostic {
                            record_id: Some(RecordId(next_record_id)),
                            span: ByteSpan::new(tag_open as u64, pos as u64),
                            kind: DiagnosticKind::UnclosedTag,
                            detail: "unclosed tag header before newline".into(),
                        });
                        rec_had_error = true;
                        rec_had_unclosed = true;
                        at_line_start = true;
                        pos += 1;
                        break;
                    } else {
                        pos += 1;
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
            if rec_had_unclosed && options.parse_mode == ParseMode::Strict {
                // Record becomes Incomplete; stop scanning further records in Strict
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

        // Entering movetext (or tagless record)
        if !in_record {
            in_record = true;
            rec_start = pos;
            rec_had_error = pending_gap_error;
            pending_gap_error = false;
            rec_had_unclosed = false;
            rav_depth = 0;
            tag_count = 0;
        }
        in_movetext = true;

        // Brace comment `{...}`
        if b == b'{' {
            let start = pos;
            pos += 1;
            let mut closed = false;
            while pos < total {
                let c = input[pos];
                if c == 0 {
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
                at_line_start = c == b'\n';
                if c == b'}' {
                    pos += 1;
                    closed = true;
                    break;
                }
                pos += 1;
            }
            if fatal_stop {
                break;
            }
            let inner_len = if closed {
                pos - start - 2
            } else {
                pos - start - 1
            };
            if inner_len > options.budget.max_comment_bytes {
                report.diagnostics.push(Diagnostic {
                    record_id: Some(RecordId(next_record_id)),
                    span: ByteSpan::new(start as u64, pos as u64),
                    kind: DiagnosticKind::BudgetExceeded(BudgetDimension::CommentBytes),
                    detail: format!(
                        "comment length {} exceeds max_comment_bytes {}",
                        inner_len, options.budget.max_comment_bytes
                    ),
                });
                report.error_records += 1;
                fatal_stop = true;
                break;
            }
            if inner_len > options.budget.max_working_memory_bytes {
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

        // Semicolon comment `;...`
        if b == b';' {
            let start = pos;
            pos += 1;
            while pos < total && input[pos] != b'\n' {
                if input[pos] == 0 {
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
                pos += 1;
            }
            if fatal_stop {
                break;
            }
            let content_end = if pos > start + 1 && input[pos - 1] == b'\r' {
                pos - 1
            } else {
                pos
            };
            let inner_len = content_end - (start + 1);
            if inner_len > options.budget.max_comment_bytes {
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
            rec_last_non_ws_end = pos;
            if pos < total && input[pos] == b'\n' {
                pos += 1;
                at_line_start = true;
            }
            continue;
        }

        // RAV open `(`
        if b == b'(' {
            rav_depth += 1;
            if rav_depth > options.budget.max_rav_depth {
                report.diagnostics.push(Diagnostic {
                    record_id: Some(RecordId(next_record_id)),
                    span: ByteSpan::new(pos as u64, (pos + 1) as u64),
                    kind: DiagnosticKind::BudgetExceeded(BudgetDimension::RavDepth),
                    detail: format!(
                        "RAV depth {} exceeds max_rav_depth {}",
                        rav_depth, options.budget.max_rav_depth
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

        // RAV close `)`
        if b == b')' {
            if rav_depth == 0 {
                report.diagnostics.push(Diagnostic {
                    record_id: Some(RecordId(next_record_id)),
                    span: ByteSpan::new(pos as u64, (pos + 1) as u64),
                    kind: DiagnosticKind::UnexpectedVariationClose,
                    detail: "unexpected ')' outside variation".into(),
                });
                rec_had_error = true;
                if options.parse_mode == ParseMode::Strict {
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

        // Game termination marker at depth 0
        if rav_depth == 0
            && let Some((marker, len)) = match_termination_at(input, pos)
        {
            pos += len;
            rec_last_non_ws_end = pos;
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

        // Ordinary movetext token (SAN, move number, NAG, punctuation, or marker inside RAV)
        pos += 1;
        while pos < total && !is_token_delim(input[pos]) {
            if input[pos] == 0 {
                report.diagnostics.push(Diagnostic {
                    record_id: Some(RecordId(next_record_id)),
                    span: ByteSpan::new(pos as u64, (pos + 1) as u64),
                    kind: DiagnosticKind::NulByte,
                    detail: "NUL byte inside movetext token".into(),
                });
                report.error_records += 1;
                fatal_stop = true;
                break;
            }
            pos += 1;
        }
        if fatal_stop {
            break;
        }
        rec_last_non_ws_end = pos;
    }

    // Finalize trailing incomplete record if any (and not stopped by fatal error)
    if in_record && !fatal_stop {
        let id = RecordId(next_record_id);
        if rav_depth > 0 {
            report.diagnostics.push(Diagnostic {
                record_id: Some(id),
                span: ByteSpan::new(rec_last_non_ws_end as u64, rec_last_non_ws_end as u64),
                kind: DiagnosticKind::UnclosedVariation,
                detail: format!("{rav_depth} unclosed variation(s) at EOF"),
            });
            rec_had_unclosed = true;
        }
        if !rec_had_unclosed {
            report.diagnostics.push(Diagnostic {
                record_id: Some(id),
                span: ByteSpan::new(rec_last_non_ws_end as u64, rec_last_non_ws_end as u64),
                kind: DiagnosticKind::IncompleteRecord,
                detail: "record ended at EOF without game termination marker".into(),
            });
        }
        report.incomplete_records += 1;
        let span = RecordSpan {
            id,
            preceding_gap: ByteSpan::new(gap_start as u64, rec_start as u64),
            trimmed_range: ByteSpan::new(rec_start as u64, rec_last_non_ws_end as u64),
            status: RecordStatus::Incomplete,
            coverage: CoverageLevel::StructuralOnly,
        };
        report.committed_records += 1;
        gap_start = rec_last_non_ws_end;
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
