//! Lexical event engine for opt-in `LexMode::Raw` and `LexMode::Normalized` (`N04`, profile `P3`).

use crate::nag::symbolic_to_nag;
use crate::policy::{
    BudgetDimension, ByteSpan, Diagnostic, DiagnosticKind, GameTermination, LexMode, NagPolicy,
    ParseMode, RecordId,
};
use crate::publisher::{PublisherAnnotation, PublisherDialect, charge_annotation};
use crate::scan::{
    ParseOptions, decode_utf8_checked, is_pgn_ws, is_token_delim, match_termination_at,
    unescape_tag_value,
};

/// Comment delimiter style (`N04`).
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub enum CommentStyle {
    Brace,
    Semicolon,
    /// Exact standalone publisher mark, canonicalized as a brace comment.
    Publisher,
}

/// Ordered lexical events emitted when lexical projection is requested (`N04`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LexEvent {
    Tag {
        name: String,
        value: String,
        span: ByteSpan,
    },
    MoveNumber {
        text: String,
        span: ByteSpan,
    },
    San {
        text: String,
        span: ByteSpan,
    },
    Nag {
        code: u16,
        raw: String,
        span: ByteSpan,
    },
    Comment {
        style: CommentStyle,
        text: String,
        span: ByteSpan,
    },
    RavStart {
        span: ByteSpan,
    },
    RavEnd {
        span: ByteSpan,
    },
    Result {
        marker: GameTermination,
        span: ByteSpan,
    },
}

/// Output of lexing a single PGN record slice.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LexedRecord {
    pub events: Vec<LexEvent>,
    pub diagnostics: Vec<Diagnostic>,
    pub had_error: bool,
}

/// Split trailing Edwards 1994 symbolic NAG (`!`, `?`, `!!`, `??`, `!?`, `?!`) from a SAN token.
pub fn split_symbolic_nag(token: &str) -> (&str, Option<(&str, u8)>) {
    let bytes = token.as_bytes();
    let len = bytes.len();
    // Only slice at ASCII '!' / '?' boundaries so multi-byte UTF-8 tokens can never panic.
    if len >= 3 && matches!(bytes[len - 2], b'!' | b'?') && matches!(bytes[len - 1], b'!' | b'?') {
        let tail2 = &token[len - 2..];
        if let Some(code) = symbolic_to_nag(tail2) {
            return (&token[..len - 2], Some((tail2, code)));
        }
    }
    if len >= 2 && matches!(bytes[len - 1], b'!' | b'?') {
        let tail1 = &token[len - 1..];
        if let Some(code) = symbolic_to_nag(tail1) {
            return (&token[..len - 1], Some((tail1, code)));
        }
    }
    (token, None)
}

#[inline]
pub(crate) fn parse_numeric_nag_digits(bytes: &[u8], policy: NagPolicy) -> Option<u16> {
    if bytes.is_empty() || bytes.len() > 5 {
        return None;
    }
    let mut v = 0u32;
    for &b in bytes {
        if !b.is_ascii_digit() {
            return None;
        }
        v = v * 10 + u32::from(b - b'0');
    }
    let max = match policy {
        NagPolicy::StandardU8 => 255,
        NagPolicy::ExtendedU16 => u32::from(u16::MAX),
    };
    if v <= max { Some(v as u16) } else { None }
}

fn is_move_number_token(tok: &str) -> bool {
    let b = tok.as_bytes();
    if b.is_empty() {
        return false;
    }
    // Pure dots "..." or digits followed by zero or more dots ("1.", "12...", "1")
    if b.iter().all(|&c| c == b'.') {
        return true;
    }
    let digits = b.iter().take_while(|&&c| c.is_ascii_digit()).count();
    if digits == 0 {
        return false;
    }
    b[digits..].iter().all(|&c| c == b'.')
}

/// Normalize `\r\n` -> `\n` inside `{...}` comments while preserving inner whitespace (`PreserveInner`).
fn normalize_crlf(s: &str) -> String {
    if !s.contains('\r') {
        return s.to_owned();
    }
    s.replace("\r\n", "\n")
}

/// Lex a single PGN record slice into ordered [`LexEvent`]s (`N04`, Erratum `C4(c)`).
pub fn lex_record(
    record_bytes: &[u8],
    base_offset: u64,
    record_id: Option<RecordId>,
    mode: LexMode,
    options: &ParseOptions,
) -> Result<LexedRecord, Vec<Diagnostic>> {
    lex_record_impl::<false, false>(record_bytes, base_offset, record_id, mode, options, None)
}

/// Lex using an explicit publisher annotation policy, without changing original spans.
pub fn lex_record_with_dialect(
    record_bytes: &[u8],
    base_offset: u64,
    record_id: Option<RecordId>,
    mode: LexMode,
    options: &ParseOptions,
    dialect: &PublisherDialect,
) -> Result<LexedRecord, Vec<Diagnostic>> {
    lex_record_impl::<true, false>(
        record_bytes,
        base_offset,
        record_id,
        mode,
        options,
        Some(dialect),
    )
}
// Canonical source export needs move indicators to preserve before-move
// attachment. Keep this internal mode separate from public Normalized/Raw
// event contracts. Indicator spelling is not needed by canonical formatting.
pub(crate) fn lex_record_for_canonical(
    record_bytes: &[u8],
    base_offset: u64,
    record_id: Option<RecordId>,
    options: &ParseOptions,
    dialect: Option<&PublisherDialect>,
) -> Result<LexedRecord, Vec<Diagnostic>> {
    if dialect.is_some() {
        lex_record_impl::<true, true>(
            record_bytes,
            base_offset,
            record_id,
            LexMode::Normalized,
            options,
            dialect,
        )
    } else {
        lex_record_impl::<false, true>(
            record_bytes,
            base_offset,
            record_id,
            LexMode::Normalized,
            options,
            None,
        )
    }
}
fn lex_record_impl<const DIALECT: bool, const KEEP_INDICATORS: bool>(
    record_bytes: &[u8],
    base_offset: u64,
    record_id: Option<RecordId>,
    mode: LexMode,
    options: &ParseOptions,
    dialect: Option<&PublisherDialect>,
) -> Result<LexedRecord, Vec<Diagnostic>> {
    let mut events = Vec::new();
    let mut diagnostics = Vec::new();
    let mut had_error = false;
    let total = record_bytes.len();
    let mut pos = 0usize;
    let mut at_line_start = true;
    let mut tag_count = 0usize;
    let mut rav_depth = 0usize;
    let mut move_count = 0usize;
    let mut publisher_bytes = 0usize;
    let mut pending_canonical_indicator = None;

    while pos < total {
        if let Some(ref cancel) = options.cancel
            && cancel.is_cancelled()
        {
            diagnostics.push(Diagnostic {
                record_id,
                span: ByteSpan::new(base_offset + pos as u64, base_offset + pos as u64),
                kind: DiagnosticKind::Cancelled,
                detail: "cancelled via CancelToken".into(),
            });
            return Err(diagnostics);
        }

        let b = record_bytes[pos];
        if b == 0 {
            diagnostics.push(Diagnostic {
                record_id,
                span: ByteSpan::new(base_offset + pos as u64, base_offset + pos as u64 + 1),
                kind: DiagnosticKind::NulByte,
                detail: "NUL byte (0x00) is forbidden".into(),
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

        // Column-1 `%` escape lines are ignored lexically (preserved in raw record spans)
        if b == b'%' && at_line_start {
            while pos < total && record_bytes[pos] != b'\n' {
                if record_bytes[pos] == 0 {
                    diagnostics.push(Diagnostic {
                        record_id,
                        span: ByteSpan::new(base_offset + pos as u64, base_offset + pos as u64 + 1),
                        kind: DiagnosticKind::NulByte,
                        detail: "NUL byte in % escape line".into(),
                    });
                    return Err(diagnostics);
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

        // Tag pair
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
            let Ok((name, n_err)) = decode_utf8_checked(
                &record_bytes[name_start..name_end],
                base_offset + name_start as u64,
                record_id,
                options.parse_mode,
                &mut diagnostics,
            ) else {
                return Err(diagnostics);
            };
            had_error |= n_err;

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
            pos += 1; // skip '"'
            let val_start = pos;
            let mut escaped = false;
            let mut closed = false;
            while pos < total {
                let c = record_bytes[pos];
                if c == 0 {
                    diagnostics.push(Diagnostic {
                        record_id,
                        span: ByteSpan::new(base_offset + pos as u64, base_offset + pos as u64 + 1),
                        kind: DiagnosticKind::NulByte,
                        detail: "NUL byte in tag value".into(),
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
                    closed = true;
                    break;
                } else if c == b'\n' {
                    break;
                } else {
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
                    return Err(diagnostics);
                }
                had_error = true;
                continue;
            }
            pos += 1; // skip closing '"'
            let Ok((raw_val, v_err)) = decode_utf8_checked(
                &record_bytes[val_start..val_end],
                base_offset + val_start as u64,
                record_id,
                options.parse_mode,
                &mut diagnostics,
            ) else {
                return Err(diagnostics);
            };
            had_error |= v_err;

            let unescaped = unescape_tag_value(&raw_val);
            if unescaped.len() > options.budget.max_tag_value_bytes {
                diagnostics.push(Diagnostic {
                    record_id,
                    span: ByteSpan::new(
                        base_offset + val_start as u64,
                        base_offset + val_end as u64,
                    ),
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
                    detail: "missing ']' closing tag".into(),
                });
                if options.parse_mode == ParseMode::Strict {
                    return Err(diagnostics);
                }
                had_error = true;
                continue;
            }
            pos += 1;
            tag_count += 1;
            if tag_count > options.budget.max_tags_per_record {
                diagnostics.push(Diagnostic {
                    record_id,
                    span: ByteSpan::new(base_offset + tag_start as u64, base_offset + pos as u64),
                    kind: DiagnosticKind::BudgetExceeded(BudgetDimension::TagsPerRecord),
                    detail: "tag count exceeds max_tags_per_record".into(),
                });
                return Err(diagnostics);
            }

            let emitted_val = match mode {
                LexMode::Raw => raw_val,
                LexMode::Normalized => unescaped,
            };
            events.push(LexEvent::Tag {
                name,
                value: emitted_val,
                span: ByteSpan::new(base_offset + tag_start as u64, base_offset + pos as u64),
            });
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
                    return Err(diagnostics);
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
                    return Err(diagnostics);
                }
                had_error = true;
            }

            let inner_len = body_end - body_start;
            if inner_len > options.budget.max_comment_bytes {
                diagnostics.push(Diagnostic {
                    record_id,
                    span: ByteSpan::new(base_offset + start as u64, base_offset + pos as u64),
                    kind: DiagnosticKind::BudgetExceeded(BudgetDimension::CommentBytes),
                    detail: "comment exceeds max_comment_bytes".into(),
                });
                return Err(diagnostics);
            }
            if inner_len > options.budget.max_working_memory_bytes {
                diagnostics.push(Diagnostic {
                    record_id,
                    span: ByteSpan::new(base_offset + start as u64, base_offset + pos as u64),
                    kind: DiagnosticKind::BudgetExceeded(BudgetDimension::WorkingMemoryBytes),
                    detail: "comment exceeds max_working_memory_bytes".into(),
                });
                return Err(diagnostics);
            }

            let slice = match mode {
                LexMode::Raw => &record_bytes[start..pos],
                LexMode::Normalized => &record_bytes[body_start..body_end],
            };
            let slice_off = match mode {
                LexMode::Raw => base_offset + start as u64,
                LexMode::Normalized => base_offset + body_start as u64,
            };
            let Ok((decoded, c_err)) = decode_utf8_checked(
                slice,
                slice_off,
                record_id,
                options.parse_mode,
                &mut diagnostics,
            ) else {
                return Err(diagnostics);
            };
            had_error |= c_err;

            let text = match mode {
                LexMode::Raw => decoded,
                LexMode::Normalized => normalize_crlf(&decoded),
            };
            if KEEP_INDICATORS && let Some(span) = pending_canonical_indicator.take() {
                events.push(LexEvent::MoveNumber {
                    text: String::new(),
                    span,
                });
            }
            events.push(LexEvent::Comment {
                style: CommentStyle::Brace,
                text,
                span: ByteSpan::new(base_offset + start as u64, base_offset + pos as u64),
            });
            continue;
        }

        // Semicolon comment `;...` (`Erratum C4(c)`)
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
                    return Err(diagnostics);
                }
                pos += 1;
            }
            // Exclude trailing \r before \n
            let content_end = if pos > body_start && record_bytes[pos - 1] == b'\r' {
                pos - 1
            } else {
                pos
            };
            let inner_len = content_end - body_start;
            if inner_len > options.budget.max_comment_bytes {
                diagnostics.push(Diagnostic {
                    record_id,
                    span: ByteSpan::new(
                        base_offset + start as u64,
                        base_offset + content_end as u64,
                    ),
                    kind: DiagnosticKind::BudgetExceeded(BudgetDimension::CommentBytes),
                    detail: "semicolon comment exceeds max_comment_bytes".into(),
                });
                return Err(diagnostics);
            }
            if inner_len > options.budget.max_working_memory_bytes {
                diagnostics.push(Diagnostic {
                    record_id,
                    span: ByteSpan::new(
                        base_offset + start as u64,
                        base_offset + content_end as u64,
                    ),
                    kind: DiagnosticKind::BudgetExceeded(BudgetDimension::WorkingMemoryBytes),
                    detail: "semicolon comment exceeds max_working_memory_bytes".into(),
                });
                return Err(diagnostics);
            }

            let slice = match mode {
                LexMode::Raw => &record_bytes[start..content_end],
                LexMode::Normalized => &record_bytes[body_start..content_end],
            };
            let slice_off = match mode {
                LexMode::Raw => base_offset + start as u64,
                LexMode::Normalized => base_offset + body_start as u64,
            };
            let Ok((text, c_err)) = decode_utf8_checked(
                slice,
                slice_off,
                record_id,
                options.parse_mode,
                &mut diagnostics,
            ) else {
                return Err(diagnostics);
            };
            had_error |= c_err;

            if KEEP_INDICATORS && let Some(span) = pending_canonical_indicator.take() {
                events.push(LexEvent::MoveNumber {
                    text: String::new(),
                    span,
                });
            }
            events.push(LexEvent::Comment {
                style: CommentStyle::Semicolon,
                text,
                span: ByteSpan::new(base_offset + start as u64, base_offset + content_end as u64),
            });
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
                diagnostics.push(Diagnostic {
                    record_id,
                    span: ByteSpan::new(base_offset + pos as u64, base_offset + pos as u64 + 1),
                    kind: DiagnosticKind::BudgetExceeded(BudgetDimension::RavDepth),
                    detail: "RAV depth exceeds max_rav_depth".into(),
                });
                return Err(diagnostics);
            }
            if KEEP_INDICATORS {
                pending_canonical_indicator = None;
            }
            events.push(LexEvent::RavStart {
                span: ByteSpan::new(base_offset + pos as u64, base_offset + pos as u64 + 1),
            });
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
                    return Err(diagnostics);
                }
                had_error = true;
            } else {
                rav_depth -= 1;
            }
            if KEEP_INDICATORS {
                pending_canonical_indicator = None;
            }
            events.push(LexEvent::RavEnd {
                span: ByteSpan::new(base_offset + pos as u64, base_offset + pos as u64 + 1),
            });
            pos += 1;
            continue;
        }

        // Dots (standalone `.` or `...`)
        if b == b'.' {
            let start = pos;
            while pos < total && record_bytes[pos] == b'.' {
                pos += 1;
            }
            if mode == LexMode::Raw {
                let text = std::str::from_utf8(&record_bytes[start..pos])
                    .unwrap_or(".")
                    .to_owned();
                events.push(LexEvent::MoveNumber {
                    text,
                    span: ByteSpan::new(base_offset + start as u64, base_offset + pos as u64),
                });
            } else if KEEP_INDICATORS {
                pending_canonical_indicator = Some(ByteSpan::new(
                    base_offset + start as u64,
                    base_offset + pos as u64,
                ));
            }
            continue;
        }

        // Game termination marker (outside RAVs emits Result; inside RAVs advances cleanly
        // without emitting Result/SAN or consuming move budget).
        if let Some((marker, len)) = match_termination_at(record_bytes, pos) {
            let start = pos;
            pos += len;
            if rav_depth == 0 {
                events.push(LexEvent::Result {
                    marker,
                    span: ByteSpan::new(base_offset + start as u64, base_offset + pos as u64),
                });
            }
            continue;
        }

        // Stray closing/quote delimiters outside their enclosing constructs (`]`, `}`, `"`)
        if matches!(b, b']' | b'}' | b'"') {
            let start = pos;
            pos += 1;
            diagnostics.push(Diagnostic {
                record_id,
                span: ByteSpan::new(base_offset + start as u64, base_offset + pos as u64),
                kind: DiagnosticKind::UnexpectedDelimiter,
                detail: format!("unexpected delimiter '{}'", b as char),
            });
            if options.parse_mode == ParseMode::Strict {
                return Err(diagnostics);
            }
            had_error = true;
            continue;
        }

        // Numeric NAG `$N`
        if b == b'$' {
            let start = pos;
            pos += 1;
            while pos < total && record_bytes[pos].is_ascii_digit() {
                pos += 1;
            }
            let raw = std::str::from_utf8(&record_bytes[start..pos])
                .unwrap_or("$")
                .to_owned();
            if let Some(code) =
                parse_numeric_nag_digits(&record_bytes[start + 1..pos], options.nag_policy)
            {
                events.push(LexEvent::Nag {
                    code,
                    raw,
                    span: ByteSpan::new(base_offset + start as u64, base_offset + pos as u64),
                });
            } else {
                diagnostics.push(Diagnostic {
                    record_id,
                    span: ByteSpan::new(base_offset + start as u64, base_offset + pos as u64),
                    kind: DiagnosticKind::NagOverflow,
                    detail: format!("invalid or out-of-range numeric NAG `{raw}`"),
                });
                if options.parse_mode == ParseMode::Strict {
                    return Err(diagnostics);
                }
                had_error = true;
            }
            continue;
        }

        // General token (move number like `1.`/`1...`, SAN, or symbolic NAG)
        let start = pos;
        while pos < total && !is_token_delim(record_bytes[pos]) {
            if record_bytes[pos] == 0 {
                diagnostics.push(Diagnostic {
                    record_id,
                    span: ByteSpan::new(base_offset + pos as u64, base_offset + pos as u64 + 1),
                    kind: DiagnosticKind::NulByte,
                    detail: "NUL byte in token".into(),
                });
                return Err(diagnostics);
            }
            pos += 1;
        }
        if pos == start {
            let c = record_bytes[pos];
            pos += 1;
            diagnostics.push(Diagnostic {
                record_id,
                span: ByteSpan::new(base_offset + start as u64, base_offset + pos as u64),
                kind: DiagnosticKind::UnexpectedDelimiter,
                detail: format!("unexpected delimiter byte 0x{c:02x}"),
            });
            if options.parse_mode == ParseMode::Strict {
                return Err(diagnostics);
            }
            had_error = true;
            continue;
        }
        // Absorb trailing dots if the token is purely digits (e.g., `1.` or `1...`)
        if record_bytes[start..pos].iter().all(|c| c.is_ascii_digit()) {
            while pos < total && record_bytes[pos] == b'.' {
                pos += 1;
            }
        }

        let Ok((tok, t_err)) = decode_utf8_checked(
            &record_bytes[start..pos],
            base_offset + start as u64,
            record_id,
            options.parse_mode,
            &mut diagnostics,
        ) else {
            return Err(diagnostics);
        };
        had_error |= t_err;

        if is_move_number_token(&tok) {
            if mode == LexMode::Raw {
                events.push(LexEvent::MoveNumber {
                    text: tok,
                    span: ByteSpan::new(base_offset + start as u64, base_offset + pos as u64),
                });
            } else if KEEP_INDICATORS {
                pending_canonical_indicator = Some(ByteSpan::new(
                    base_offset + start as u64,
                    base_offset + pos as u64,
                ));
            }
            continue;
        }

        // Standalone symbolic NAG (`!`, `?`, `!!`, `??`, `!?`, `?!`)
        if let Some(code) = symbolic_to_nag(&tok) {
            events.push(LexEvent::Nag {
                code: u16::from(code),
                raw: tok,
                span: ByteSpan::new(base_offset + start as u64, base_offset + pos as u64),
            });
            continue;
        }

        // Result-like token inside a RAV (ignore as game termination, do not count as SAN)
        if rav_depth > 0 && matches!(tok.as_str(), "1-0" | "0-1" | "1/2-1/2" | "*") {
            continue;
        }

        if DIALECT
            && !t_err
            && let Some(mark) = dialect.and_then(|p| p.classify(tok.as_bytes()))
        {
            let span = ByteSpan::new(base_offset + start as u64, base_offset + pos as u64);
            // A raw unbraced annotation obeys the same byte ceiling as a comment.
            if tok.len() > options.budget.max_comment_bytes {
                diagnostics.push(Diagnostic {
                    record_id,
                    span,
                    kind: DiagnosticKind::BudgetExceeded(BudgetDimension::CommentBytes),
                    detail: "publisher annotation exceeds max_comment_bytes".into(),
                });
                return Err(diagnostics);
            }
            if !charge_annotation(
                &mut publisher_bytes,
                tok.len(),
                options.budget.max_working_memory_bytes,
            ) {
                diagnostics.push(Diagnostic {
                    record_id,
                    span,
                    kind: DiagnosticKind::BudgetExceeded(BudgetDimension::WorkingMemoryBytes),
                    detail: "publisher annotation budget exceeded".into(),
                });
                return Err(diagnostics);
            }
            if KEEP_INDICATORS
                && matches!(mark, PublisherAnnotation::Raw)
                && let Some(span) = pending_canonical_indicator.take()
            {
                events.push(LexEvent::MoveNumber {
                    text: String::new(),
                    span,
                });
            }
            events.push(match mark {
                PublisherAnnotation::Nag(code) => LexEvent::Nag {
                    code,
                    raw: tok,
                    span,
                },
                PublisherAnnotation::Raw => LexEvent::Comment {
                    style: CommentStyle::Publisher,
                    text: tok,
                    span,
                },
            });
            continue;
        }
        if KEEP_INDICATORS {
            pending_canonical_indicator = None;
        }
        move_count += 1;
        if move_count > options.budget.max_moves_per_record {
            diagnostics.push(Diagnostic {
                record_id,
                span: ByteSpan::new(base_offset + start as u64, base_offset + pos as u64),
                kind: DiagnosticKind::BudgetExceeded(BudgetDimension::MovesPerRecord),
                detail: "move count exceeds max_moves_per_record".into(),
            });
            return Err(diagnostics);
        }

        match mode {
            LexMode::Raw => {
                events.push(LexEvent::San {
                    text: tok,
                    span: ByteSpan::new(base_offset + start as u64, base_offset + pos as u64),
                });
            }
            LexMode::Normalized => {
                let (san_part, maybe_nag) = split_symbolic_nag(&tok);
                let san_end = start + san_part.len();
                events.push(LexEvent::San {
                    text: san_part.to_owned(),
                    span: ByteSpan::new(base_offset + start as u64, base_offset + san_end as u64),
                });
                if let Some((nag_raw, code)) = maybe_nag {
                    events.push(LexEvent::Nag {
                        code: u16::from(code),
                        raw: nag_raw.to_owned(),
                        span: ByteSpan::new(base_offset + san_end as u64, base_offset + pos as u64),
                    });
                }
            }
        }
    }

    if rav_depth > 0 {
        diagnostics.push(Diagnostic {
            record_id,
            span: ByteSpan::new(base_offset + pos as u64, base_offset + pos as u64),
            kind: DiagnosticKind::UnclosedVariation,
            detail: format!("{rav_depth} unclosed variation(s) at end of record"),
        });
        if options.parse_mode == ParseMode::Strict {
            return Err(diagnostics);
        }
        had_error = true;
    }

    Ok(LexedRecord {
        events,
        diagnostics,
        had_error,
    })
}

/// Borrowed normalized lexical event emitted by [`visit_record_normalized`] with zero
/// per-SAN / per-NAG / per-event-vec heap allocations on valid UTF-8 input (`O02`/`O05`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BorrowedLexEvent<'a> {
    Tag {
        name: std::borrow::Cow<'a, str>,
        value: std::borrow::Cow<'a, str>,
        span: ByteSpan,
    },
    MoveNumber {
        text: &'a str,
        span: ByteSpan,
    },
    San {
        text: std::borrow::Cow<'a, str>,
        span: ByteSpan,
    },
    Nag {
        code: u16,
        raw: &'a str,
        span: ByteSpan,
    },
    Comment {
        style: CommentStyle,
        text: std::borrow::Cow<'a, str>,
        span: ByteSpan,
    },
    RavStart {
        span: ByteSpan,
    },
    RavEnd {
        span: ByteSpan,
    },
    Result {
        marker: GameTermination,
        span: ByteSpan,
    },
}

#[inline]
fn decode_utf8_cow<'a>(
    bytes: &'a [u8],
    base_offset: u64,
    record_id: Option<RecordId>,
    mode: ParseMode,
    diagnostics: &mut Vec<Diagnostic>,
) -> Result<(std::borrow::Cow<'a, str>, bool), DiagnosticKind> {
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
    if let Ok(s) = std::str::from_utf8(bytes) {
        return Ok((std::borrow::Cow::Borrowed(s), false));
    }
    let (owned, had_err) = decode_utf8_checked(bytes, base_offset, record_id, mode, diagnostics)?;
    Ok((std::borrow::Cow::Owned(owned), had_err))
}

#[inline]
fn unescape_tag_value_cow<'a>(raw: std::borrow::Cow<'a, str>) -> std::borrow::Cow<'a, str> {
    if !raw.contains('\\') {
        return raw;
    }
    std::borrow::Cow::Owned(unescape_tag_value(&raw))
}

#[inline]
fn normalize_crlf_cow<'a>(raw: std::borrow::Cow<'a, str>) -> std::borrow::Cow<'a, str> {
    if !raw.contains('\r') {
        return raw;
    }
    std::borrow::Cow::Owned(raw.replace("\r\n", "\n"))
}

/// Exact source prefix layout for surgical PGN editing. Offsets are absolute
/// decoded byte positions; `body_start` is the first movetext/comment token
/// after the last tag and never a normalized or reserialized byte position.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RecordLayout {
    pub tags: Vec<crate::scan::OwnedTag>,
    pub body_start: u64,
    pub diagnostics: Vec<Diagnostic>,
    pub had_error: bool,
}
/// Scan through the header and first movetext token with the existing lexer.
/// Inter-tag comments are preserved by their original source bytes. Use each
/// tag's span for replacement and `body_start` to preserve the raw suffix.
pub fn record_layout(
    record_bytes: &[u8],
    base_offset: u64,
    record_id: Option<RecordId>,
    options: &ParseOptions,
) -> Result<RecordLayout, Vec<Diagnostic>> {
    let mut tags = Vec::new();
    let mut candidate = None;
    let mut diagnostics = Vec::new();
    let mut stopped = false;
    let r = visit_record_normalized(
        record_bytes,
        base_offset,
        record_id,
        options,
        &mut diagnostics,
        |event, _| -> Result<(), ()> {
            match event {
                BorrowedLexEvent::Tag { name, value, span } => {
                    tags.push(crate::scan::OwnedTag {
                        name: name.into_owned(),
                        value: value.into_owned(),
                        span,
                    });
                    candidate = None;
                }
                BorrowedLexEvent::Comment { span, .. } => {
                    candidate.get_or_insert(span.start);
                }
                BorrowedLexEvent::MoveNumber { span, .. }
                | BorrowedLexEvent::San { span, .. }
                | BorrowedLexEvent::Nag { span, .. }
                | BorrowedLexEvent::RavStart { span }
                | BorrowedLexEvent::RavEnd { span }
                | BorrowedLexEvent::Result { span, .. } => {
                    candidate.get_or_insert(span.start);
                    stopped = true;
                    return Err(());
                }
            }
            Ok(())
        },
    );
    let had_error = match r {
        Ok(v) => v,
        Err(Ok(())) if stopped => !diagnostics.is_empty(),
        _ => return Err(diagnostics),
    };
    Ok(RecordLayout {
        tags,
        body_start: candidate.unwrap_or(base_offset.saturating_add(record_bytes.len() as u64)),
        diagnostics,
        had_error,
    })
}

/// Fused byte-level normalized record scanner that delivers [`BorrowedLexEvent`]s
/// directly to `visit` with zero intermediate `Vec<LexEvent>` or per-SAN `String` allocations.
///
/// Returns `Ok(had_error)` on completion, or `Err(callback_or_lex_error)` on fatal error.
pub fn visit_record_normalized<'a, E, F>(
    record_bytes: &'a [u8],
    base_offset: u64,
    record_id: Option<RecordId>,
    options: &ParseOptions,
    diagnostics: &mut Vec<Diagnostic>,
    visit: F,
) -> Result<bool, Result<E, ()>>
where
    F: FnMut(BorrowedLexEvent<'a>, &mut Vec<Diagnostic>) -> Result<(), E>,
{
    visit_record_impl::<false, E, F>(
        record_bytes,
        base_offset,
        record_id,
        options,
        None,
        diagnostics,
        visit,
    )
}
/// Borrowed lexer with explicit publisher annotations.
pub fn visit_record_normalized_with_dialect<'a, E, F>(
    record_bytes: &'a [u8],
    base_offset: u64,
    record_id: Option<RecordId>,
    options: &ParseOptions,
    dialect: &PublisherDialect,
    diagnostics: &mut Vec<Diagnostic>,
    visit: F,
) -> Result<bool, Result<E, ()>>
where
    F: FnMut(BorrowedLexEvent<'a>, &mut Vec<Diagnostic>) -> Result<(), E>,
{
    visit_record_impl::<true, E, F>(
        record_bytes,
        base_offset,
        record_id,
        options,
        Some(dialect),
        diagnostics,
        visit,
    )
}
/// Shared optional-policy dispatch for driver sessions.
pub fn visit_record_normalized_with_optional_dialect<'a, E, F>(
    record_bytes: &'a [u8],
    base_offset: u64,
    record_id: Option<RecordId>,
    options: &ParseOptions,
    dialect: Option<&PublisherDialect>,
    diagnostics: &mut Vec<Diagnostic>,
    visit: F,
) -> Result<bool, Result<E, ()>>
where
    F: FnMut(BorrowedLexEvent<'a>, &mut Vec<Diagnostic>) -> Result<(), E>,
{
    if let Some(d) = dialect {
        visit_record_normalized_with_dialect(
            record_bytes,
            base_offset,
            record_id,
            options,
            d,
            diagnostics,
            visit,
        )
    } else {
        visit_record_normalized(
            record_bytes,
            base_offset,
            record_id,
            options,
            diagnostics,
            visit,
        )
    }
}
fn visit_record_impl<'a, const DIALECT: bool, E, F>(
    record_bytes: &'a [u8],
    base_offset: u64,
    record_id: Option<RecordId>,
    options: &ParseOptions,
    dialect: Option<&PublisherDialect>,
    diagnostics: &mut Vec<Diagnostic>,
    mut visit: F,
) -> Result<bool, Result<E, ()>>
where
    F: FnMut(BorrowedLexEvent<'a>, &mut Vec<Diagnostic>) -> Result<(), E>,
{
    let mut had_error = false;
    let total = record_bytes.len();
    let mut pos = 0usize;
    let mut at_line_start = true;
    let mut tag_count = 0usize;
    let mut rav_depth = 0usize;
    let mut move_count = 0usize;
    let mut publisher_bytes = 0usize;

    while pos < total {
        if let Some(ref cancel) = options.cancel
            && cancel.is_cancelled()
        {
            diagnostics.push(Diagnostic {
                record_id,
                span: ByteSpan::new(base_offset + pos as u64, base_offset + pos as u64),
                kind: DiagnosticKind::Cancelled,
                detail: "cancelled via CancelToken".into(),
            });
            return Err(Err(()));
        }

        let b = record_bytes[pos];
        if b == 0 {
            diagnostics.push(Diagnostic {
                record_id,
                span: ByteSpan::new(base_offset + pos as u64, base_offset + pos as u64 + 1),
                kind: DiagnosticKind::NulByte,
                detail: "NUL byte (0x00) is forbidden".into(),
            });
            return Err(Err(()));
        }

        if is_pgn_ws(b) {
            if b == b'\n' {
                at_line_start = true;
            }
            pos += 1;
            continue;
        }

        // Column-1 `%` escape lines are ignored lexically
        if b == b'%' && at_line_start {
            while pos < total && record_bytes[pos] != b'\n' {
                if record_bytes[pos] == 0 {
                    diagnostics.push(Diagnostic {
                        record_id,
                        span: ByteSpan::new(base_offset + pos as u64, base_offset + pos as u64 + 1),
                        kind: DiagnosticKind::NulByte,
                        detail: "NUL byte in % escape line".into(),
                    });
                    return Err(Err(()));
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

        // Tag pair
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
                diagnostics.push(Diagnostic {
                    record_id,
                    span: ByteSpan::new(
                        base_offset + name_start as u64,
                        base_offset + name_end as u64,
                    ),
                    kind: DiagnosticKind::BudgetExceeded(BudgetDimension::TagNameBytes),
                    detail: "tag name exceeds max_tag_name_bytes".into(),
                });
                return Err(Err(()));
            }
            let Ok((name, n_err)) = decode_utf8_cow(
                &record_bytes[name_start..name_end],
                base_offset + name_start as u64,
                record_id,
                options.parse_mode,
                diagnostics,
            ) else {
                return Err(Err(()));
            };
            had_error |= n_err;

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
                    return Err(Err(()));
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
            pos += 1;
            let val_start = pos;
            let mut escaped = false;
            let mut closed = false;
            while pos < total {
                let c = record_bytes[pos];
                if c == 0 {
                    diagnostics.push(Diagnostic {
                        record_id,
                        span: ByteSpan::new(base_offset + pos as u64, base_offset + pos as u64 + 1),
                        kind: DiagnosticKind::NulByte,
                        detail: "NUL byte in tag value".into(),
                    });
                    return Err(Err(()));
                }
                if escaped {
                    escaped = false;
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
                    return Err(Err(()));
                }
                had_error = true;
                continue;
            }
            pos += 1;
            let Ok((raw_val, v_err)) = decode_utf8_cow(
                &record_bytes[val_start..val_end],
                base_offset + val_start as u64,
                record_id,
                options.parse_mode,
                diagnostics,
            ) else {
                return Err(Err(()));
            };
            had_error |= v_err;

            let unescaped = unescape_tag_value_cow(raw_val);
            if unescaped.len() > options.budget.max_tag_value_bytes {
                diagnostics.push(Diagnostic {
                    record_id,
                    span: ByteSpan::new(
                        base_offset + val_start as u64,
                        base_offset + val_end as u64,
                    ),
                    kind: DiagnosticKind::BudgetExceeded(BudgetDimension::TagValueBytes),
                    detail: "tag value exceeds max_tag_value_bytes".into(),
                });
                return Err(Err(()));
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
                    return Err(Err(()));
                }
                had_error = true;
                continue;
            }
            pos += 1;
            tag_count += 1;
            if tag_count > options.budget.max_tags_per_record {
                diagnostics.push(Diagnostic {
                    record_id,
                    span: ByteSpan::new(base_offset + tag_start as u64, base_offset + pos as u64),
                    kind: DiagnosticKind::BudgetExceeded(BudgetDimension::TagsPerRecord),
                    detail: "tag count exceeds max_tags_per_record".into(),
                });
                return Err(Err(()));
            }

            visit(
                BorrowedLexEvent::Tag {
                    name,
                    value: unescaped,
                    span: ByteSpan::new(base_offset + tag_start as u64, base_offset + pos as u64),
                },
                diagnostics,
            )
            .map_err(Ok)?;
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
                    return Err(Err(()));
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
                    return Err(Err(()));
                }
                had_error = true;
            }

            let inner_len = body_end - body_start;
            if inner_len > options.budget.max_comment_bytes {
                diagnostics.push(Diagnostic {
                    record_id,
                    span: ByteSpan::new(base_offset + start as u64, base_offset + pos as u64),
                    kind: DiagnosticKind::BudgetExceeded(BudgetDimension::CommentBytes),
                    detail: "comment exceeds max_comment_bytes".into(),
                });
                return Err(Err(()));
            }
            if inner_len > options.budget.max_working_memory_bytes {
                diagnostics.push(Diagnostic {
                    record_id,
                    span: ByteSpan::new(base_offset + start as u64, base_offset + pos as u64),
                    kind: DiagnosticKind::BudgetExceeded(BudgetDimension::WorkingMemoryBytes),
                    detail: "comment exceeds max_working_memory_bytes".into(),
                });
                return Err(Err(()));
            }

            let Ok((decoded, c_err)) = decode_utf8_cow(
                &record_bytes[body_start..body_end],
                base_offset + body_start as u64,
                record_id,
                options.parse_mode,
                diagnostics,
            ) else {
                return Err(Err(()));
            };
            had_error |= c_err;

            visit(
                BorrowedLexEvent::Comment {
                    style: CommentStyle::Brace,
                    text: normalize_crlf_cow(decoded),
                    span: ByteSpan::new(base_offset + start as u64, base_offset + pos as u64),
                },
                diagnostics,
            )
            .map_err(Ok)?;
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
                    return Err(Err(()));
                }
                pos += 1;
            }
            let content_end = if pos > body_start && record_bytes[pos - 1] == b'\r' {
                pos - 1
            } else {
                pos
            };
            if content_end - body_start > options.budget.max_comment_bytes {
                diagnostics.push(Diagnostic {
                    record_id,
                    span: ByteSpan::new(
                        base_offset + start as u64,
                        base_offset + content_end as u64,
                    ),
                    kind: DiagnosticKind::BudgetExceeded(BudgetDimension::CommentBytes),
                    detail: "semicolon comment exceeds max_comment_bytes".into(),
                });
                return Err(Err(()));
            }
            if content_end - body_start > options.budget.max_working_memory_bytes {
                diagnostics.push(Diagnostic {
                    record_id,
                    span: ByteSpan::new(
                        base_offset + start as u64,
                        base_offset + content_end as u64,
                    ),
                    kind: DiagnosticKind::BudgetExceeded(BudgetDimension::WorkingMemoryBytes),
                    detail: "semicolon comment exceeds max_working_memory_bytes".into(),
                });
                return Err(Err(()));
            }
            let Ok((text, c_err)) = decode_utf8_cow(
                &record_bytes[body_start..content_end],
                base_offset + body_start as u64,
                record_id,
                options.parse_mode,
                diagnostics,
            ) else {
                return Err(Err(()));
            };
            had_error |= c_err;

            visit(
                BorrowedLexEvent::Comment {
                    style: CommentStyle::Semicolon,
                    text,
                    span: ByteSpan::new(
                        base_offset + start as u64,
                        base_offset + content_end as u64,
                    ),
                },
                diagnostics,
            )
            .map_err(Ok)?;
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
                diagnostics.push(Diagnostic {
                    record_id,
                    span: ByteSpan::new(base_offset + pos as u64, base_offset + pos as u64 + 1),
                    kind: DiagnosticKind::BudgetExceeded(BudgetDimension::RavDepth),
                    detail: "RAV depth exceeds max_rav_depth".into(),
                });
                return Err(Err(()));
            }
            visit(
                BorrowedLexEvent::RavStart {
                    span: ByteSpan::new(base_offset + pos as u64, base_offset + pos as u64 + 1),
                },
                diagnostics,
            )
            .map_err(Ok)?;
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
                    return Err(Err(()));
                }
                had_error = true;
            } else {
                rav_depth -= 1;
            }
            visit(
                BorrowedLexEvent::RavEnd {
                    span: ByteSpan::new(base_offset + pos as u64, base_offset + pos as u64 + 1),
                },
                diagnostics,
            )
            .map_err(Ok)?;
            pos += 1;
            continue;
        }

        // Standalone dots `.` / `...`
        if b == b'.' {
            let start = pos;
            while pos < total && record_bytes[pos] == b'.' {
                pos += 1;
            }
            let text = std::str::from_utf8(&record_bytes[start..pos]).unwrap_or(".");
            visit(
                BorrowedLexEvent::MoveNumber {
                    text,
                    span: ByteSpan::new(base_offset + start as u64, base_offset + pos as u64),
                },
                diagnostics,
            )
            .map_err(Ok)?;
            continue;
        }

        // Game termination marker (outside RAVs emits Result; inside RAVs advances cleanly
        // without emitting Result/SAN or consuming move budget).
        if let Some((marker, len)) = match_termination_at(record_bytes, pos) {
            let start = pos;
            pos += len;
            if rav_depth == 0 {
                visit(
                    BorrowedLexEvent::Result {
                        marker,
                        span: ByteSpan::new(base_offset + start as u64, base_offset + pos as u64),
                    },
                    diagnostics,
                )
                .map_err(Ok)?;
            }
            continue;
        }

        // Stray closing/quote delimiters outside their enclosing constructs (`]`, `}`, `"`)
        if matches!(b, b']' | b'}' | b'"') {
            let start = pos;
            pos += 1;
            diagnostics.push(Diagnostic {
                record_id,
                span: ByteSpan::new(base_offset + start as u64, base_offset + pos as u64),
                kind: DiagnosticKind::UnexpectedDelimiter,
                detail: format!("unexpected delimiter '{}'", b as char),
            });
            if options.parse_mode == ParseMode::Strict {
                return Err(Err(()));
            }
            had_error = true;
            continue;
        }

        // Numeric NAG `$N`
        if b == b'$' {
            let start = pos;
            pos += 1;
            while pos < total && record_bytes[pos].is_ascii_digit() {
                pos += 1;
            }
            let raw = std::str::from_utf8(&record_bytes[start..pos]).unwrap_or("$");
            if let Some(code) =
                parse_numeric_nag_digits(&record_bytes[start + 1..pos], options.nag_policy)
            {
                visit(
                    BorrowedLexEvent::Nag {
                        code,
                        raw,
                        span: ByteSpan::new(base_offset + start as u64, base_offset + pos as u64),
                    },
                    diagnostics,
                )
                .map_err(Ok)?;
            } else {
                diagnostics.push(Diagnostic {
                    record_id,
                    span: ByteSpan::new(base_offset + start as u64, base_offset + pos as u64),
                    kind: DiagnosticKind::NagOverflow,
                    detail: format!("invalid or out-of-range numeric NAG `{raw}`"),
                });
                if options.parse_mode == ParseMode::Strict {
                    return Err(Err(()));
                }
                had_error = true;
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
                return Err(Err(()));
            }
            pos += 1;
        }
        if pos == start {
            let c = record_bytes[pos];
            pos += 1;
            diagnostics.push(Diagnostic {
                record_id,
                span: ByteSpan::new(base_offset + start as u64, base_offset + pos as u64),
                kind: DiagnosticKind::UnexpectedDelimiter,
                detail: format!("unexpected delimiter byte 0x{c:02x}"),
            });
            if options.parse_mode == ParseMode::Strict {
                return Err(Err(()));
            }
            had_error = true;
            continue;
        }
        if record_bytes[start..pos].iter().all(|c| c.is_ascii_digit()) {
            while pos < total && record_bytes[pos] == b'.' {
                pos += 1;
            }
        }

        let tok_bytes = &record_bytes[start..pos];
        if let Ok(tok_str) = std::str::from_utf8(tok_bytes) {
            if is_move_number_token(tok_str) {
                visit(
                    BorrowedLexEvent::MoveNumber {
                        text: tok_str,
                        span: ByteSpan::new(base_offset + start as u64, base_offset + pos as u64),
                    },
                    diagnostics,
                )
                .map_err(Ok)?;
                continue;
            }
            if let Some(code) = symbolic_to_nag(tok_str) {
                visit(
                    BorrowedLexEvent::Nag {
                        code: u16::from(code),
                        raw: tok_str,
                        span: ByteSpan::new(base_offset + start as u64, base_offset + pos as u64),
                    },
                    diagnostics,
                )
                .map_err(Ok)?;
                continue;
            }
            if rav_depth > 0 && matches!(tok_str, "1-0" | "0-1" | "1/2-1/2" | "*") {
                continue;
            }
            if DIALECT && let Some(mark) = dialect.and_then(|p| p.classify(tok_bytes)) {
                let span = ByteSpan::new(base_offset + start as u64, base_offset + pos as u64);
                if tok_bytes.len() > options.budget.max_comment_bytes {
                    diagnostics.push(Diagnostic {
                        record_id,
                        span,
                        kind: DiagnosticKind::BudgetExceeded(BudgetDimension::CommentBytes),
                        detail: "publisher annotation exceeds max_comment_bytes".into(),
                    });
                    return Err(Err(()));
                }
                if !charge_annotation(
                    &mut publisher_bytes,
                    tok_bytes.len(),
                    options.budget.max_working_memory_bytes,
                ) {
                    diagnostics.push(Diagnostic {
                        record_id,
                        span,
                        kind: DiagnosticKind::BudgetExceeded(BudgetDimension::WorkingMemoryBytes),
                        detail: "publisher annotation budget exceeded".into(),
                    });
                    return Err(Err(()));
                }
                visit(
                    match mark {
                        PublisherAnnotation::Nag(code) => BorrowedLexEvent::Nag {
                            code,
                            raw: tok_str,
                            span,
                        },
                        PublisherAnnotation::Raw => BorrowedLexEvent::Comment {
                            style: CommentStyle::Publisher,
                            text: std::borrow::Cow::Borrowed(tok_str),
                            span,
                        },
                    },
                    diagnostics,
                )
                .map_err(Ok)?;
                continue;
            }
            move_count += 1;
            if move_count > options.budget.max_moves_per_record {
                diagnostics.push(Diagnostic {
                    record_id,
                    span: ByteSpan::new(base_offset + start as u64, base_offset + pos as u64),
                    kind: DiagnosticKind::BudgetExceeded(BudgetDimension::MovesPerRecord),
                    detail: "move count exceeds max_moves_per_record".into(),
                });
                return Err(Err(()));
            }

            let (san_part, maybe_nag) = split_symbolic_nag(tok_str);
            let san_end = start + san_part.len();
            visit(
                BorrowedLexEvent::San {
                    text: std::borrow::Cow::Borrowed(san_part),
                    span: ByteSpan::new(base_offset + start as u64, base_offset + san_end as u64),
                },
                diagnostics,
            )
            .map_err(Ok)?;
            if let Some((nag_raw, code)) = maybe_nag {
                visit(
                    BorrowedLexEvent::Nag {
                        code: u16::from(code),
                        raw: nag_raw,
                        span: ByteSpan::new(base_offset + san_end as u64, base_offset + pos as u64),
                    },
                    diagnostics,
                )
                .map_err(Ok)?;
            }
        } else {
            let Ok((tok, t_err)) = decode_utf8_cow(
                tok_bytes,
                base_offset + start as u64,
                record_id,
                options.parse_mode,
                diagnostics,
            ) else {
                return Err(Err(()));
            };
            had_error |= t_err;
            move_count += 1;
            if move_count > options.budget.max_moves_per_record {
                diagnostics.push(Diagnostic {
                    record_id,
                    span: ByteSpan::new(base_offset + start as u64, base_offset + pos as u64),
                    kind: DiagnosticKind::BudgetExceeded(BudgetDimension::MovesPerRecord),
                    detail: "move count exceeds max_moves_per_record".into(),
                });
                return Err(Err(()));
            }
            visit(
                BorrowedLexEvent::San {
                    text: tok,
                    span: ByteSpan::new(base_offset + start as u64, base_offset + pos as u64),
                },
                diagnostics,
            )
            .map_err(Ok)?;
        }
    }

    if rav_depth > 0 {
        diagnostics.push(Diagnostic {
            record_id,
            span: ByteSpan::new(base_offset + pos as u64, base_offset + pos as u64),
            kind: DiagnosticKind::UnclosedVariation,
            detail: format!("{rav_depth} unclosed variation(s) at end of record"),
        });
        if options.parse_mode == ParseMode::Strict {
            return Err(Err(()));
        }
        had_error = true;
    }

    Ok(had_error)
}
