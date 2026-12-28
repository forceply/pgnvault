//! In-memory browser/Node ABI for the existing native PgnVault parser and writer.
#![forbid(unsafe_code)]
use chessdb::record::{Cancel, Error, Game, Line};
use pgnvault_core::{
    ByteSpan, CanonicalWriterConfig, CoverageReport, Diagnostic, DiagnosticKind,
    DuplicateTagPolicy, GameTermination, LexEvent, LexMode, MoveIndicatorPolicy, NagPolicy,
    NullMovePolicy, OwnedTag, ParseMode, ParseOptions, RecordSpan, RecordStatus, ResourceBudget,
    VariantMode, extract_record_tags, lex_record, scan::scan_partition_with_observer,
};
use pgnvault_driver::interchange::{
    PgnInterchangeConfig, StarResultMapping, read_pgn_games_bytes, write_pgn_game,
};
use serde::{Deserialize, Serialize};
use std::{
    io::{self, Write},
    ops::ControlFlow,
};
use wasm_bindgen::prelude::*;

pub const MAX_INPUT_BYTES: usize = 8 * 1024 * 1024;
pub const MAX_JSON_BYTES: usize = 24 * 1024 * 1024;
pub const MAX_RECORDS: usize = 4096;
pub const MAX_TOTAL_MOVES: usize = 65_536;
// Serde's default recursion bound also applies to the nested logical tree.
// Leave enough headroom for object/array levels around each RAV level.
const MAX_RAV_DEPTH: usize = 24;
const MAX_DIAGNOSTICS: usize = 256;

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Options {
    #[serde(default)]
    tolerant: bool,
    #[serde(default)]
    allow_incomplete: bool,
    // Explicitly selected variant for a bare movetext fragment or FEN parse.
    #[serde(default)]
    chess960: Option<bool>,
    #[serde(default)]
    fen: Option<String>,
    #[serde(default)]
    publisher_dialect: bool,
    #[serde(default)]
    annotation_words: Vec<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
struct Range {
    start: u64,
    end: u64,
}
impl From<ByteSpan> for Range {
    fn from(s: ByteSpan) -> Self {
        Self {
            start: s.start,
            end: s.end,
        }
    }
}
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct DiagnosticWire {
    record_id: Option<u64>,
    span: Range,
    kind: String,
    detail: String,
}
fn diag(d: &Diagnostic) -> DiagnosticWire {
    DiagnosticWire {
        record_id: d.record_id.map(|r| r.0),
        span: d.span.into(),
        kind: format!("{:?}", d.kind),
        detail: d.detail.clone(),
    }
}
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct Failure {
    code: &'static str,
    message: String,
    diagnostics: Vec<DiagnosticWire>,
}
impl Failure {
    fn new(code: &'static str, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
            diagnostics: vec![],
        }
    }
    fn diagnostics(code: &'static str, message: impl Into<String>, ds: &[Diagnostic]) -> Self {
        Self {
            code,
            message: message.into(),
            diagnostics: ds.iter().take(MAX_DIAGNOSTICS).map(diag).collect(),
        }
    }
    fn native(e: Error) -> Self {
        let code = match e {
            Error::ResourceLimit => "resource_limit",
            Error::Unsupported(_) => "unsupported",
            Error::Invalid(_) | Error::Corrupt(_) => "invalid_pgn",
            Error::Cancelled => "cancelled",
            Error::Io(_) => "io",
            _ => "native_error",
        };
        Self::new(code, e.to_string())
    }
}
type Result<T> = std::result::Result<T, Failure>;

struct Bounded {
    bytes: Vec<u8>,
    max: usize,
}
impl Bounded {
    fn new(max: usize) -> Self {
        Self {
            bytes: Vec::new(),
            max,
        }
    }
}
impl Write for Bounded {
    fn write(&mut self, b: &[u8]) -> io::Result<usize> {
        if b.len() > self.max - self.bytes.len() {
            return Err(io::Error::other("binding output budget exceeded"));
        }
        self.bytes.extend_from_slice(b);
        Ok(b.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}
fn json_result<T: Serialize>(value: T) -> Result<String> {
    let mut out = Bounded::new(MAX_JSON_BYTES);
    serde_json::to_writer(&mut out, &json_envelope(value))
        .map_err(|_| Failure::new("resource_limit", "JSON output budget exceeded"))?;
    String::from_utf8(out.bytes).map_err(|_| Failure::new("internal", "invalid UTF-8 output"))
}
#[derive(Serialize)]
struct Envelope<T> {
    ok: bool,
    value: T,
}
fn json_envelope<T: Serialize>(value: T) -> Envelope<T> {
    Envelope { ok: true, value }
}
#[derive(Serialize)]
struct ErrorEnvelope {
    ok: bool,
    error: Failure,
}
fn bytes_to_text(bytes: &[u8]) -> Result<&str> {
    std::str::from_utf8(bytes).map_err(|_| Failure::new("invalid_utf8", "input is not UTF-8"))
}
fn options(text: &str) -> Result<Options> {
    if text.len() > 4096 {
        return Err(Failure::new("resource_limit", "options budget exceeded"));
    }
    let o: Options =
        serde_json::from_str(text).map_err(|e| Failure::new("invalid_options", e.to_string()))?;
    if o.fen.as_ref().is_some_and(|s| s.len() > 256)
        || o.annotation_words.len() > 32
        || o.annotation_words.iter().any(|s| s.len() > 64)
    {
        return Err(Failure::new("resource_limit", "options budget exceeded"));
    }
    // Until the coordinated publisher implementation is merged, fail rather
    // than advertising unsupported tolerance or silently ignoring tokens.
    if o.publisher_dialect || !o.annotation_words.is_empty() {
        return Err(Failure::new(
            "unsupported",
            "publisher dialect not available in this candidate",
        ));
    }
    Ok(o)
}
fn parse_options(o: &Options) -> ParseOptions {
    ParseOptions {
        parse_mode: if o.tolerant {
            ParseMode::Tolerant
        } else {
            ParseMode::Strict
        },
        duplicate_tag_policy: if o.tolerant {
            DuplicateTagPolicy::LastWins
        } else {
            DuplicateTagPolicy::ErrorOnDuplicate
        },
        nag_policy: NagPolicy::ExtendedU16,
        budget: ResourceBudget {
            max_rav_depth: MAX_RAV_DEPTH,
            ..ResourceBudget::default()
        },
        ..ParseOptions::default()
    }
}
fn config(o: &Options) -> PgnInterchangeConfig {
    PgnInterchangeConfig {
        parse_options: parse_options(o),
        require_termination: !o.allow_incomplete,
        star_result_mapping: if o.allow_incomplete {
            StarResultMapping::Missing
        } else {
            StarResultMapping::Unfinished
        },
        move_indicator_policy: if o.tolerant {
            MoveIndicatorPolicy::Ignore
        } else {
            MoveIndicatorPolicy::StrictBranchLocal
        },
        variant_mode: match o.chess960 {
            Some(true) => VariantMode::Chess960,
            Some(false) => VariantMode::Standard,
            None => VariantMode::AutoFromTag,
        },
        strict_tag_escapes: !o.tolerant,
        ..PgnInterchangeConfig::default()
    }
}
fn term(t: GameTermination) -> &'static str {
    match t {
        GameTermination::WhiteWins => "1-0",
        GameTermination::BlackWins => "0-1",
        GameTermination::Draw => "1/2-1/2",
        GameTermination::Star => "*",
    }
}
fn status(s: RecordStatus) -> (&'static str, Option<&'static str>) {
    match s {
        RecordStatus::Terminated(t) => ("terminated", Some(term(t))),
        RecordStatus::Incomplete => ("incomplete", None),
        RecordStatus::RecoveredWithErrors(t) => ("recovered", t.map(term)),
    }
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Coverage {
    consumed_bytes: u64,
    committed_records: u64,
    incomplete_records: u64,
    error_records: u64,
    decoder_verified: bool,
    diagnostics: Vec<DiagnosticWire>,
    diagnostic_count: usize,
}
fn coverage(r: &CoverageReport) -> Coverage {
    Coverage {
        consumed_bytes: r.consumed_bytes,
        committed_records: r.committed_records,
        incomplete_records: r.incomplete_records,
        error_records: r.error_records,
        decoder_verified: r.decoder_verified,
        diagnostics: r
            .diagnostics
            .iter()
            .take(MAX_DIAGNOSTICS)
            .map(diag)
            .collect(),
        diagnostic_count: r.diagnostics.len(),
    }
}
fn scan(bytes: &[u8], opts: &ParseOptions) -> Result<(Vec<RecordSpan>, ByteSpan, CoverageReport)> {
    let mut records = Vec::new();
    let (trailing, report) = scan_partition_with_observer(bytes, opts, |span| {
        if records.len() == MAX_RECORDS {
            return ControlFlow::Break(());
        }
        records.push(span);
        ControlFlow::Continue(())
    });
    if report.observer_stopped
        || report
            .diagnostics
            .iter()
            .any(|d| matches!(d.kind, DiagnosticKind::BudgetExceeded(_)))
    {
        return Err(Failure::diagnostics(
            "resource_limit",
            "structural scan budget exceeded",
            &report.diagnostics,
        ));
    }
    if report.consumed_bytes != bytes.len() as u64 || !report.decoder_verified {
        return Err(Failure::diagnostics(
            "incomplete_scan",
            "PGN structural scan did not consume the input",
            &report.diagnostics,
        ));
    }
    Ok((records, trailing, report))
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct SplitRecord<'a> {
    id: u64,
    range: Range,
    preceding_gap: Range,
    status: &'static str,
    termination: Option<&'static str>,
    text: &'a str,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Split<'a> {
    records: Vec<SplitRecord<'a>>,
    trailing_gap: Range,
    coverage: Coverage,
}
fn slice(bytes: &[u8], span: ByteSpan) -> Result<&[u8]> {
    bytes
        .get(span.start as usize..span.end as usize)
        .ok_or_else(|| Failure::new("internal", "native range outside source"))
}
fn split<'a>(bytes: &'a [u8], o: &Options) -> Result<Split<'a>> {
    let (records, trailing, r) = scan(bytes, &parse_options(o))?;
    let records = records
        .into_iter()
        .map(|s| {
            let (st, termination) = status(s.status);
            Ok(SplitRecord {
                id: s.id.0,
                range: s.trimmed_range.into(),
                preceding_gap: s.preceding_gap.into(),
                status: st,
                termination,
                text: bytes_to_text(slice(bytes, s.trimmed_range)?)?,
            })
        })
        .collect::<Result<_>>()?;
    Ok(Split {
        records,
        trailing_gap: trailing.into(),
        coverage: coverage(&r),
    })
}
#[derive(Serialize)]
struct Tag {
    name: String,
    value: String,
    span: Range,
}
impl From<OwnedTag> for Tag {
    fn from(t: OwnedTag) -> Self {
        Self {
            name: t.name,
            value: t.value,
            span: t.span.into(),
        }
    }
}
fn tags(
    bytes: &[u8],
    record: &RecordSpan,
    opts: &ParseOptions,
) -> Result<(Vec<Tag>, Vec<DiagnosticWire>)> {
    let (tags, ds, had_error) = extract_record_tags(
        slice(bytes, record.trimmed_range)?,
        record.trimmed_range.start,
        Some(record.id),
        opts,
    )
    .map_err(|d| Failure::diagnostics("invalid_pgn", "invalid tag section", &d))?;
    if had_error && opts.parse_mode == ParseMode::Strict {
        return Err(Failure::diagnostics(
            "invalid_pgn",
            "invalid tag section",
            &ds,
        ));
    }
    Ok((
        tags.into_iter().map(Tag::from).collect(),
        ds.iter().take(MAX_DIAGNOSTICS).map(diag).collect(),
    ))
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Headers<'a> {
    tags: Vec<Tag>,
    range: Option<Range>,
    movetext_range: Option<Range>,
    movetext: &'a str,
    has_movetext: bool,
    diagnostics: Vec<DiagnosticWire>,
}
fn event_span(ev: &LexEvent) -> ByteSpan {
    match ev {
        LexEvent::Tag { span, .. }
        | LexEvent::MoveNumber { span, .. }
        | LexEvent::San { span, .. }
        | LexEvent::Nag { span, .. }
        | LexEvent::Comment { span, .. }
        | LexEvent::RavStart { span }
        | LexEvent::RavEnd { span }
        | LexEvent::Result { span, .. } => *span,
    }
}
fn headers<'a>(bytes: &'a [u8], o: &Options) -> Result<Headers<'a>> {
    let opts = parse_options(o);
    let (records, _, report) = scan(bytes, &opts)?;
    if records.len() > 1 {
        return Err(Failure::new(
            "invalid_pgn",
            "header inspection requires one record",
        ));
    }
    let Some(r) = records.first() else {
        return Ok(Headers {
            tags: vec![],
            range: None,
            movetext_range: None,
            movetext: "",
            has_movetext: false,
            diagnostics: report
                .diagnostics
                .iter()
                .take(MAX_DIAGNOSTICS)
                .map(diag)
                .collect(),
        });
    };
    let (tags, mut diagnostics) = tags(bytes, r, &opts)?;
    let lex = lex_record(
        slice(bytes, r.trimmed_range)?,
        r.trimmed_range.start,
        Some(r.id),
        LexMode::Raw,
        &opts,
    )
    .map_err(|d| Failure::diagnostics("invalid_pgn", "invalid movetext", &d))?;
    let last_tag = lex
        .events
        .iter()
        .filter_map(|e| {
            if let LexEvent::Tag { span, .. } = e {
                Some(span.end)
            } else {
                None
            }
        })
        .max()
        .unwrap_or(r.trimmed_range.start);
    let first = lex
        .events
        .iter()
        .filter(|e| !matches!(e, LexEvent::Tag { .. }))
        .map(event_span)
        .find(|s| s.start >= last_tag);
    let span = first.map(|s| ByteSpan::new(s.start, r.trimmed_range.end));
    diagnostics.extend(
        lex.diagnostics
            .iter()
            .take(MAX_DIAGNOSTICS.saturating_sub(diagnostics.len()))
            .map(diag),
    );
    let movetext = match span {
        Some(s) => bytes_to_text(slice(bytes, s)?)?,
        None => "",
    };
    let has_movetext = lex.events.iter().any(|e| {
        matches!(
            e,
            LexEvent::San { .. }
                | LexEvent::MoveNumber { .. }
                | LexEvent::Nag { .. }
                | LexEvent::RavStart { .. }
                | LexEvent::RavEnd { .. }
        )
    });
    Ok(Headers {
        tags,
        range: Some(r.trimmed_range.into()),
        movetext_range: span.map(Into::into),
        movetext,
        has_movetext,
        diagnostics,
    })
}
fn validate_line(line: &Line, depth: usize, moves: &mut usize) -> Result<()> {
    if depth > MAX_RAV_DEPTH {
        return Err(Failure::new("resource_limit", "variation depth limit"));
    }
    *moves = moves
        .checked_add(line.moves.len())
        .ok_or_else(|| Failure::new("resource_limit", "move limit"))?;
    if *moves > MAX_TOTAL_MOVES {
        return Err(Failure::new("resource_limit", "move limit"));
    }
    for node in &line.moves {
        for alt in &node.alternatives {
            validate_line(alt, depth + 1, moves)?;
        }
    }
    Ok(())
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Parsed {
    game: Game,
    range: Range,
    tags: Vec<Tag>,
    start_fen: String,
    start_board96: Vec<u8>,
    termination: Option<&'static str>,
}
fn portable(
    game: Game,
    range: ByteSpan,
    tags: Vec<Tag>,
    termination: Option<&'static str>,
) -> Result<Parsed> {
    let b = game.start.board().map_err(Failure::native)?;
    let board96 = pgnvault_core::canonical_board96(&b).to_vec();
    Ok(Parsed {
        game,
        range: range.into(),
        tags,
        start_fen: b.to_fen(),
        start_board96: board96,
        termination,
    })
}
#[derive(Serialize)]
struct Parse {
    games: Vec<Parsed>,
    coverage: Coverage,
}
fn parse(bytes: &[u8], o: &Options) -> Result<Parse> {
    if o.fen.is_some() {
        return Err(Failure::new(
            "invalid_options",
            "use parseMovetext for explicit FEN",
        ));
    }
    let cfg = config(o);
    let (records, _, report) = scan(bytes, &cfg.parse_options)?;
    let mut games = Vec::with_capacity(records.len());
    let mut moves = 0usize;
    for r in &records {
        let data = slice(bytes, r.trimmed_range)?;
        let (tags, _) = tags(bytes, r, &cfg.parse_options)?;
        let mut game = None;
        read_pgn_games_bytes(data, &cfg, &Cancel::default(), |g| {
            if game.is_some() {
                return Err(Error::Invalid(
                    "multiple records in structural range".into(),
                ));
            }
            game = Some(g);
            Ok(())
        })
        .map_err(Failure::native)?;
        let mut g = game
            .ok_or_else(|| Failure::new("invalid_pgn", "no playable game in structural range"))?;
        g.header.id = chessdb::GameId(r.id.0 + 1);
        validate_line(&g.line, 0, &mut moves)?;
        games.push(portable(g, r.trimmed_range, tags, status(r.status).1)?);
    }
    Ok(Parse {
        games,
        coverage: coverage(&report),
    })
}
fn parse_movetext(bytes: &[u8], o: &Options) -> Result<Parsed> {
    // The shared explicit-start fragment entry point is being integrated in
    // the coordinated publisher change. No tag interpolation workaround.
    let _ = (bytes, o);
    Err(Failure::new(
        "unsupported",
        "explicit-FEN fragment API awaits native candidate",
    ))
}
fn serialize(bytes: &[u8], movetext_only: bool, include_result: bool) -> Result<String> {
    let game: Game =
        serde_json::from_slice(bytes).map_err(|e| Failure::new("invalid_game", e.to_string()))?;
    let mut moves = 0;
    validate_line(&game.line, 0, &mut moves)?;
    let mut out = Bounded::new(MAX_INPUT_BYTES);
    write_pgn_game(
        &game,
        &mut out,
        &CanonicalWriterConfig::default(),
        NullMovePolicy::AllowAnalysis,
        &Cancel::default(),
    )
    .map_err(|e| {
        if matches!(e, Error::Io(_)) {
            Failure::new("resource_limit", "PGN output budget exceeded")
        } else {
            Failure::native(e)
        }
    })?;
    if !movetext_only {
        return String::from_utf8(out.bytes)
            .map_err(|_| Failure::new("internal", "invalid native output"));
    }
    let mut o = Options::default();
    o.allow_incomplete = true;
    let h = headers(&out.bytes, &o)?;
    let Some(r) = h.movetext_range else {
        return Ok(String::new());
    };
    let mut end = r.end as usize;
    if !include_result {
        let lex =
            lex_record(&out.bytes, 0, None, LexMode::Raw, &parse_options(&o)).map_err(|d| {
                Failure::diagnostics("internal", "native output failed lexical verification", &d)
            })?;
        if let Some(LexEvent::Result { span, .. }) = lex.events.last() {
            end = span.start as usize;
        }
    }
    Ok(bytes_to_text(&out.bytes[r.start as usize..end])?
        .trim_end()
        .into())
}
fn run(op: &str, bytes: &[u8], opts: &str) -> Result<String> {
    let max = if matches!(op, "serialize" | "serializeMovetext" | "serializeLine") {
        MAX_JSON_BYTES
    } else {
        MAX_INPUT_BYTES
    };
    if bytes.len() > max {
        return Err(Failure::new("resource_limit", "input byte budget exceeded"));
    }
    bytes_to_text(bytes)?;
    let o = options(opts)?;
    match op {
        "split" => json_result(split(bytes, &o)?),
        "headers" => json_result(headers(bytes, &o)?),
        "parse" => json_result(parse(bytes, &o)?),
        "parseMovetext" => json_result(parse_movetext(bytes, &o)?),
        "serialize" => json_result(serialize(bytes, false, true)?),
        "serializeMovetext" => json_result(serialize(bytes, true, true)?),
        "serializeLine" => json_result(serialize(bytes, true, false)?),
        _ => Err(Failure::new("invalid_options", "unknown operation")),
    }
}
/// Versioned string/byte ABI. JS wraps the envelope in a typed PgnVaultError;
/// native errors never need a JS-side PGN fallback.
#[wasm_bindgen]
pub fn invoke(op: &str, bytes: &[u8], options_json: &str) -> String {
    match run(op, bytes, options_json) {
        Ok(text) => text,
        Err(error) => serde_json::to_string(&ErrorEnvelope { ok: false, error })
            .expect("error envelope serializable"),
    }
}
