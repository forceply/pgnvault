//! Zero-allocation fused seven-counter statistical engine (`N03`, profile `P2`, `O01`/`O02`).

use crate::lex::split_symbolic_nag;
use crate::nag::symbolic_to_nag;
use crate::policy::{
    BudgetDimension, ByteSpan, CoverageReport, Diagnostic, DiagnosticKind, ParseMode, RecordId,
    RecordStatus,
};
use crate::scan::{
    ParseOptions, is_pgn_ws, is_token_delim, match_termination_at, scan_partition_with_observer,
};
use std::ops::ControlFlow;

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

/// Zero-allocation UTF-8 validation helper for the fused P2 counter path.
#[inline]
fn check_utf8_no_alloc(
    bytes: &[u8],
    base_offset: u64,
    record_id: Option<RecordId>,
    mode: ParseMode,
    diagnostics: &mut Vec<Diagnostic>,
) -> Result<(), DiagnosticKind> {
    if bytes.is_ascii() {
        return Ok(());
    }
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

#[inline]
fn is_move_number_bytes(b: &[u8]) -> bool {
    if b.is_empty() {
        return false;
    }
    if b.iter().all(|&c| c == b'.') {
        return true;
    }
    let digits = b.iter().take_while(|&&c| c.is_ascii_digit()).count();
    digits > 0 && b[digits..].iter().all(|&c| c == b'.')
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
    let mut at_line_start = true;
    let mut tag_count = 0usize;
    let mut rav_depth = 0usize;
    let mut move_count = 0usize;

    while pos < total {
        let b = record_bytes[pos];
        if b == 0 {
            diagnostics.push(Diagnostic {
                record_id,
                span: ByteSpan::new(base_offset + pos as u64, base_offset + pos as u64 + 1),
                kind: DiagnosticKind::NulByte,
                detail: "NUL byte (0x00) is forbidden".into(),
            });
            return Err(DiagnosticKind::NulByte);
        }

        if is_pgn_ws(b) {
            if b == b'\n' {
                at_line_start = true;
            }
            pos += 1;
            continue;
        }

        // Column-1 `%` escape line
        if b == b'%' && at_line_start {
            while pos < total && record_bytes[pos] != b'\n' {
                if record_bytes[pos] == 0 {
                    diagnostics.push(Diagnostic {
                        record_id,
                        span: ByteSpan::new(base_offset + pos as u64, base_offset + pos as u64 + 1),
                        kind: DiagnosticKind::NulByte,
                        detail: "NUL byte in % escape line".into(),
                    });
                    return Err(DiagnosticKind::NulByte);
                }
                pos += 1;
            }
            if pos < total && record_bytes[pos] == b'\n' {
                pos += 1;
                at_line_start = true;
            }
            continue;
        }
        at_line_start = false;

        // Tag pair `[Name "Value"]`
        if b == b'[' {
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
            if name_end - name_start > options.budget.max_tag_name_bytes {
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
            check_utf8_no_alloc(
                &record_bytes[name_start..name_end],
                base_offset + name_start as u64,
                record_id,
                options.parse_mode,
                diagnostics,
            )?;

            while pos < total && is_pgn_ws(record_bytes[pos]) {
                pos += 1;
            }
            if pos >= total || record_bytes[pos] != b'"' {
                diagnostics.push(Diagnostic {
                    record_id,
                    span: ByteSpan::new(base_offset + tag_start as u64, base_offset + pos as u64),
                    kind: DiagnosticKind::MalformedTag,
                    detail: "missing '\"' in tag".into(),
                });
                if options.parse_mode == ParseMode::Strict {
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
            let mut escaped = false;
            let mut closed = false;
            let mut unescaped_len = 0usize;
            while pos < total {
                let c = record_bytes[pos];
                if c == 0 {
                    diagnostics.push(Diagnostic {
                        record_id,
                        span: ByteSpan::new(base_offset + pos as u64, base_offset + pos as u64 + 1),
                        kind: DiagnosticKind::NulByte,
                        detail: "NUL byte in tag value".into(),
                    });
                    return Err(DiagnosticKind::NulByte);
                }
                if escaped {
                    escaped = false;
                    unescaped_len += 1;
                    pos += 1;
                } else if c == b'\\' {
                    escaped = true;
                    pos += 1;
                } else if c == b'"' {
                    closed = true;
                    break;
                } else if c == b'\n' {
                    break;
                } else {
                    unescaped_len += 1;
                    pos += 1;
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
                if options.parse_mode == ParseMode::Strict {
                    return Err(DiagnosticKind::UnclosedTag);
                }
                continue;
            }
            pos += 1; // skip closing '"'
            check_utf8_no_alloc(
                &record_bytes[val_start..val_end],
                base_offset + val_start as u64,
                record_id,
                options.parse_mode,
                diagnostics,
            )?;
            if unescaped_len > options.budget.max_tag_value_bytes {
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
            while pos < total && is_pgn_ws(record_bytes[pos]) {
                pos += 1;
            }
            if pos >= total || record_bytes[pos] != b']' {
                diagnostics.push(Diagnostic {
                    record_id,
                    span: ByteSpan::new(base_offset + tag_start as u64, base_offset + pos as u64),
                    kind: DiagnosticKind::UnclosedTag,
                    detail: "missing ']' closing tag".into(),
                });
                if options.parse_mode == ParseMode::Strict {
                    return Err(DiagnosticKind::UnclosedTag);
                }
                continue;
            }
            pos += 1;
            tag_count += 1;
            if tag_count > options.budget.max_tags_per_record {
                let kind = DiagnosticKind::BudgetExceeded(BudgetDimension::TagsPerRecord);
                diagnostics.push(Diagnostic {
                    record_id,
                    span: ByteSpan::new(base_offset + tag_start as u64, base_offset + pos as u64),
                    kind,
                    detail: "tag count exceeds max_tags_per_record".into(),
                });
                return Err(kind);
            }
            counters.tags += 1;
            continue;
        }

        // Brace comment `{...}`
        if b == b'{' {
            let start = pos;
            pos += 1;
            let body_start = pos;
            let mut closed = false;
            while pos < total {
                let c = record_bytes[pos];
                if c == 0 {
                    diagnostics.push(Diagnostic {
                        record_id,
                        span: ByteSpan::new(base_offset + pos as u64, base_offset + pos as u64 + 1),
                        kind: DiagnosticKind::NulByte,
                        detail: "NUL byte in brace comment".into(),
                    });
                    return Err(DiagnosticKind::NulByte);
                }
                at_line_start = c == b'\n';
                if c == b'}' {
                    closed = true;
                    break;
                }
                pos += 1;
            }
            let body_end = pos;
            if closed {
                pos += 1;
            } else {
                diagnostics.push(Diagnostic {
                    record_id,
                    span: ByteSpan::new(base_offset + start as u64, base_offset + body_end as u64),
                    kind: DiagnosticKind::UnclosedComment,
                    detail: "unclosed brace comment".into(),
                });
                if options.parse_mode == ParseMode::Strict {
                    return Err(DiagnosticKind::UnclosedComment);
                }
            }
            let inner_len = body_end - body_start;
            if inner_len > options.budget.max_comment_bytes {
                let kind = DiagnosticKind::BudgetExceeded(BudgetDimension::CommentBytes);
                diagnostics.push(Diagnostic {
                    record_id,
                    span: ByteSpan::new(base_offset + start as u64, base_offset + pos as u64),
                    kind,
                    detail: "comment exceeds max_comment_bytes".into(),
                });
                return Err(kind);
            }
            if inner_len > options.budget.max_working_memory_bytes {
                let kind = DiagnosticKind::BudgetExceeded(BudgetDimension::WorkingMemoryBytes);
                diagnostics.push(Diagnostic {
                    record_id,
                    span: ByteSpan::new(base_offset + start as u64, base_offset + pos as u64),
                    kind,
                    detail: "comment exceeds max_working_memory_bytes".into(),
                });
                return Err(kind);
            }
            check_utf8_no_alloc(
                &record_bytes[body_start..body_end],
                base_offset + body_start as u64,
                record_id,
                options.parse_mode,
                diagnostics,
            )?;
            counters.comments += 1;
            continue;
        }

        // Semicolon comment `;...`
        if b == b';' {
            let start = pos;
            pos += 1;
            let body_start = pos;
            while pos < total && record_bytes[pos] != b'\n' {
                if record_bytes[pos] == 0 {
                    diagnostics.push(Diagnostic {
                        record_id,
                        span: ByteSpan::new(base_offset + pos as u64, base_offset + pos as u64 + 1),
                        kind: DiagnosticKind::NulByte,
                        detail: "NUL byte in semicolon comment".into(),
                    });
                    return Err(DiagnosticKind::NulByte);
                }
                pos += 1;
            }
            let content_end = if pos > body_start && record_bytes[pos - 1] == b'\r' {
                pos - 1
            } else {
                pos
            };
            if content_end - body_start > options.budget.max_comment_bytes {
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
            check_utf8_no_alloc(
                &record_bytes[body_start..content_end],
                base_offset + body_start as u64,
                record_id,
                options.parse_mode,
                diagnostics,
            )?;
            counters.comments += 1;
            if pos < total && record_bytes[pos] == b'\n' {
                pos += 1;
                at_line_start = true;
            }
            continue;
        }

        // RAV `(` / `)`
        if b == b'(' {
            rav_depth += 1;
            if rav_depth > options.budget.max_rav_depth {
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
            continue;
        }

        if b == b')' {
            if rav_depth == 0 {
                diagnostics.push(Diagnostic {
                    record_id,
                    span: ByteSpan::new(base_offset + pos as u64, base_offset + pos as u64 + 1),
                    kind: DiagnosticKind::UnexpectedVariationClose,
                    detail: "unexpected ')'".into(),
                });
                if options.parse_mode == ParseMode::Strict {
                    return Err(DiagnosticKind::UnexpectedVariationClose);
                }
            } else {
                rav_depth -= 1;
            }
            pos += 1;
            continue;
        }

        // Standalone dots `.` / `...`
        if b == b'.' {
            while pos < total && record_bytes[pos] == b'.' {
                pos += 1;
            }
            continue;
        }

        // Game termination marker (outside RAVs)
        if rav_depth == 0
            && let Some((_marker, len)) = match_termination_at(record_bytes, pos)
        {
            pos += len;
            if !matches!(status, RecordStatus::Incomplete) {
                counters.results += 1;
            }
            continue;
        }

        // Numeric NAG `$N`
        if b == b'$' {
            let start = pos;
            pos += 1;
            let digits_start = pos;
            while pos < total && record_bytes[pos].is_ascii_digit() {
                pos += 1;
            }
            let valid_u8 = std::str::from_utf8(&record_bytes[digits_start..pos])
                .ok()
                .and_then(|s| s.parse::<u8>().ok())
                .is_some();
            if valid_u8 {
                counters.nags += 1;
            } else {
                diagnostics.push(Diagnostic {
                    record_id,
                    span: ByteSpan::new(base_offset + start as u64, base_offset + pos as u64),
                    kind: DiagnosticKind::SanMalformed,
                    detail: "invalid numeric NAG".into(),
                });
                if options.parse_mode == ParseMode::Strict {
                    return Err(DiagnosticKind::SanMalformed);
                }
            }
            continue;
        }

        // General token (move number, standalone symbolic NAG, or SAN with optional symbolic NAG)
        let start = pos;
        while pos < total && !is_token_delim(record_bytes[pos]) {
            if record_bytes[pos] == 0 {
                diagnostics.push(Diagnostic {
                    record_id,
                    span: ByteSpan::new(base_offset + pos as u64, base_offset + pos as u64 + 1),
                    kind: DiagnosticKind::NulByte,
                    detail: "NUL byte in token".into(),
                });
                return Err(DiagnosticKind::NulByte);
            }
            pos += 1;
        }
        if record_bytes[start..pos].iter().all(|c| c.is_ascii_digit()) {
            while pos < total && record_bytes[pos] == b'.' {
                pos += 1;
            }
        }

        let tok_bytes = &record_bytes[start..pos];
        if is_move_number_bytes(tok_bytes) {
            continue;
        }

        check_utf8_no_alloc(
            tok_bytes,
            base_offset + start as u64,
            record_id,
            options.parse_mode,
            diagnostics,
        )?;

        // Result-like token inside a RAV is ignored as game termination and not counted as SAN
        if rav_depth > 0 && matches!(tok_bytes, b"1-0" | b"0-1" | b"1/2-1/2" | b"*") {
            continue;
        }

        if let Ok(tok_str) = std::str::from_utf8(tok_bytes) {
            if symbolic_to_nag(tok_str).is_some() {
                counters.nags += 1;
                continue;
            }
            move_count += 1;
            if move_count > options.budget.max_moves_per_record {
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
            if split_symbolic_nag(tok_str).1.is_some() {
                counters.nags += 1;
            }
        } else {
            // Tolerant mode with invalid UTF-8 in token
            move_count += 1;
            if move_count > options.budget.max_moves_per_record {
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
        }
    }

    Ok(())
}

/// Compute exact seven-counter statistics over a PGN byte slice using the fused
/// zero-allocation P2 counter state machine (`N03`, Erratum `C4(b)`, `O01`/`O02`).
pub fn compute_stats(input: &[u8], options: &ParseOptions) -> (StatsCounters, CoverageReport) {
    let mut counters = StatsCounters::default();
    let mut extra_diags = Vec::new();
    let mut extra_errors = 0u64;

    let (_trailing, mut report) = scan_partition_with_observer(input, options, |rec| {
        let slice = &input[rec.trimmed_range.start as usize..rec.trimmed_range.end as usize];
        if count_record_stats(
            slice,
            rec.trimmed_range.start,
            Some(rec.id),
            rec.status,
            options,
            &mut counters,
            &mut extra_diags,
        )
        .is_err()
        {
            extra_errors += 1;
        }
        ControlFlow::Continue(())
    });

    report.diagnostics.extend(extra_diags);
    report.error_records += extra_errors;
    (counters, report)
}
