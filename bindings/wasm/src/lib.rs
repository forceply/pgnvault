//! In-memory browser/Node ABI for the existing native PgnVault parser and writer.
#![forbid(unsafe_code)]
use chessdb::record::{Cancel, Error, Game, Line};
use pgnvault_core::{
    BorrowedLexEvent, ByteSpan, CanonicalWriterConfig, CoverageReport, Diagnostic, DiagnosticKind,
    DuplicateTagPolicy, GameTermination, LineEnding, MoveIndicatorPolicy, NagPolicy,
    NullMovePolicy, OwnedTag, ParseMode, ParseOptions, PublisherDialect, RecordSpan, RecordStatus,
    ResourceBudget, VariantMode, record_layout, scan::scan_partition_with_observer,
    visit_record_normalized, visit_record_normalized_with_dialect,
};
use pgnvault_driver::interchange::{
    PgnInterchangeConfig, StarResultMapping, read_movetext_game, read_movetext_game_with_dialect,
    read_pgn_games_bytes, read_pgn_games_bytes_with_dialect, write_pgn_game, write_pgn_movetext,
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
        detail: bounded_message(&d.detail),
    }
}
fn bounded_message(text: &str) -> String {
    const MAX: usize = 1024;
    if text.len() <= MAX {
        return text.to_owned();
    }
    let mut end = MAX;
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    format!("{}…", &text[..end])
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
            message: bounded_message(&message.into()),
            diagnostics: vec![],
        }
    }
    fn diagnostics(code: &'static str, message: impl Into<String>, ds: &[Diagnostic]) -> Self {
        Self {
            code,
            message: bounded_message(&message.into()),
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
    if !o.publisher_dialect && !o.annotation_words.is_empty() {
        return Err(Failure::new(
            "invalid_options",
            "annotationWords requires publisherDialect",
        ));
    }
    Ok(o)
}
fn dialect(o: &Options) -> Result<Option<PublisherDialect>> {
    if !o.publisher_dialect {
        return Ok(None);
    }
    let words: Vec<&str> = o.annotation_words.iter().map(String::as_str).collect();
    PublisherDialect::with_words(&words)
        .map(Some)
        .map_err(|e| Failure::new("invalid_options", e.to_string()))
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
        star_result_mapping: StarResultMapping::Unfinished,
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
fn layout(
    bytes: &[u8],
    record: &RecordSpan,
    opts: &ParseOptions,
) -> Result<pgnvault_core::RecordLayout> {
    let layout = record_layout(
        slice(bytes, record.trimmed_range)?,
        record.trimmed_range.start,
        Some(record.id),
        opts,
    )
    .map_err(|ds| Failure::diagnostics("invalid_pgn", "invalid tag section", &ds))?;
    if layout.had_error && opts.parse_mode == ParseMode::Strict {
        return Err(Failure::diagnostics(
            "invalid_pgn",
            "invalid tag section",
            &layout.diagnostics,
        ));
    }
    Ok(layout)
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
    let layout = layout(bytes, r, &opts)?;
    let tags = layout.tags.into_iter().map(Tag::from).collect();
    let mut diagnostics: Vec<_> = layout
        .diagnostics
        .iter()
        .take(MAX_DIAGNOSTICS)
        .map(diag)
        .collect();
    let dialect = dialect(o)?;
    let span = (layout.body_start < r.trimmed_range.end)
        .then(|| ByteSpan::new(layout.body_start, r.trimmed_range.end));
    let mut has_movetext = false;
    if let Some(s) = span {
        let body = slice(bytes, s)?;
        let mut ds = Vec::new();
        let visit = |event, _: &mut Vec<Diagnostic>| -> std::result::Result<(), ()> {
            match event {
                BorrowedLexEvent::San { .. }
                | BorrowedLexEvent::MoveNumber { .. }
                | BorrowedLexEvent::Nag { .. }
                | BorrowedLexEvent::RavStart { .. }
                | BorrowedLexEvent::RavEnd { .. } => {
                    has_movetext = true;
                    Err(())
                }
                BorrowedLexEvent::Result { .. } => Err(()),
                _ => Ok(()),
            }
        };
        let r = match &dialect {
            Some(d) => visit_record_normalized_with_dialect(
                body,
                s.start,
                Some(r.id),
                &opts,
                d,
                &mut ds,
                visit,
            ),
            None => visit_record_normalized(body, s.start, Some(r.id), &opts, &mut ds, visit),
        };
        if matches!(r, Err(Err(()))) {
            return Err(Failure::diagnostics(
                "invalid_pgn",
                "invalid movetext prefix",
                &ds,
            ));
        }
        diagnostics.extend(
            ds.iter()
                .take(MAX_DIAGNOSTICS.saturating_sub(diagnostics.len()))
                .map(diag),
        );
    }
    diagnostics.extend(
        report
            .diagnostics
            .iter()
            .take(MAX_DIAGNOSTICS.saturating_sub(diagnostics.len()))
            .map(diag),
    );
    let movetext = match span {
        Some(s) => bytes_to_text(slice(bytes, s)?)?,
        None => "",
    };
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
    let dialect = dialect(o)?;
    let (records, _, report) = scan(bytes, &cfg.parse_options)?;
    let mut games = Vec::with_capacity(records.len());
    let mut moves = 0usize;
    for r in &records {
        let data = slice(bytes, r.trimmed_range)?;
        let tags = layout(bytes, r, &cfg.parse_options)?
            .tags
            .into_iter()
            .map(Tag::from)
            .collect();
        let record_config = &cfg;
        let mut game = None;
        let mut visit = |g| {
            if game.is_some() {
                return Err(Error::Invalid(
                    "multiple records in structural range".into(),
                ));
            }
            game = Some(g);
            Ok(())
        };
        let cancel = Cancel::default();
        let parsed = match &dialect {
            Some(d) => {
                read_pgn_games_bytes_with_dialect(data, record_config, d, &cancel, &mut visit)
            }
            None => read_pgn_games_bytes(data, record_config, &cancel, &mut visit),
        };
        if let Err(e) = parsed {
            let mut failure = Failure::native(e);
            // On the failure path only, obtain exact native replay diagnostics;
            // never use recovered plies in place of the rejected logical game.
            let mut replay = pgnvault_core::ReplayConfig::interchange();
            replay.parse_options = record_config.parse_options.clone();
            replay.suffix_policy = record_config.suffix_policy;
            replay.variant_mode = record_config.variant_mode;
            replay.null_move_policy = record_config.null_move_policy;
            replay.move_indicator_policy = record_config.move_indicator_policy;
            replay.materialize_ply_board96 = false;
            let diagnostic = match &dialect {
                Some(d) => pgnvault_core::replay_record_with_dialect(
                    data,
                    r.trimmed_range.start,
                    r.id,
                    r.status,
                    &replay,
                    d,
                ),
                None => pgnvault_core::replay_record(
                    data,
                    r.trimmed_range.start,
                    r.id,
                    r.status,
                    &replay,
                ),
            };
            let ds = match diagnostic {
                Ok(v) => v.diagnostics,
                Err(d) => d,
            };
            failure.diagnostics = ds.iter().take(MAX_DIAGNOSTICS).map(diag).collect();
            if failure.diagnostics.is_empty() {
                failure.diagnostics.push(DiagnosticWire {
                    record_id: Some(r.id.0),
                    span: r.trimmed_range.into(),
                    kind: "NativeInterchange".into(),
                    detail: failure.message.clone(),
                });
            }
            return Err(failure);
        }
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
    let fen = o
        .fen
        .as_deref()
        .ok_or_else(|| Failure::new("invalid_options", "explicit start FEN required"))?;
    use pgnvault_core::gigachess::{
        Variant,
        fen::{parse_fen, parse_fen_with_variant},
    };
    let board = match o.chess960 {
        Some(true) => parse_fen_with_variant(fen, Variant::Chess960),
        Some(false) => parse_fen_with_variant(fen, Variant::Standard),
        None => parse_fen(fen),
    }
    .map_err(|e| Failure::new("invalid_pgn", e.to_string()))?;
    let cfg = config(o);
    let (records, _, _) = scan(bytes, &cfg.parse_options)?;
    if records.len() > 1 {
        return Err(Failure::new(
            "invalid_pgn",
            "one bare movetext fragment required",
        ));
    }
    let cancel = Cancel::default();
    let g = match dialect(o)? {
        Some(d) => read_movetext_game_with_dialect(bytes, &board, &cfg, &d, &cancel),
        None => read_movetext_game(bytes, &board, &cfg, &cancel),
    }
    .map_err(Failure::native)?;
    let mut moves = 0;
    validate_line(&g.line, 0, &mut moves)?;
    portable(
        g,
        ByteSpan::new(0, bytes.len() as u64),
        vec![],
        records.first().and_then(|r| status(r.status).1),
    )
}
#[derive(Default, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct WriteOptions {
    #[serde(default)]
    line_width: Option<usize>,
    #[serde(default)]
    line_ending: Option<String>,
}
fn writer_config(opts: &str) -> Result<CanonicalWriterConfig> {
    if opts.len() > 4096 {
        return Err(Failure::new("resource_limit", "options budget exceeded"));
    }
    let o: WriteOptions =
        serde_json::from_str(opts).map_err(|e| Failure::new("invalid_options", e.to_string()))?;
    let line_ending = match o.line_ending.as_deref() {
        None | Some("lf") => LineEnding::Lf,
        Some("crlf") => LineEnding::CrLf,
        _ => {
            return Err(Failure::new(
                "invalid_options",
                "lineEnding must be lf or crlf",
            ));
        }
    };
    let max_line_width = match o.line_width {
        None => 80,
        Some(0) => usize::MAX,
        Some(n) if n <= MAX_INPUT_BYTES => n,
        _ => {
            return Err(Failure::new(
                "invalid_options",
                "lineWidth exceeds input budget",
            ));
        }
    };
    Ok(CanonicalWriterConfig {
        line_ending,
        max_line_width,
        ..CanonicalWriterConfig::default()
    })
}
fn serialize(
    bytes: &[u8],
    movetext_only: bool,
    include_result: bool,
    cfg: CanonicalWriterConfig,
) -> Result<String> {
    let game: Game =
        serde_json::from_slice(bytes).map_err(|e| Failure::new("invalid_game", e.to_string()))?;
    let mut moves = 0;
    validate_line(&game.line, 0, &mut moves)?;
    let mut out = Bounded::new(MAX_INPUT_BYTES);
    let cancel = Cancel::default();
    let result = if movetext_only {
        write_pgn_movetext(
            &game,
            &mut out,
            &cfg,
            NullMovePolicy::AllowAnalysis,
            include_result,
            &cancel,
        )
    } else {
        write_pgn_game(
            &game,
            &mut out,
            &cfg,
            NullMovePolicy::AllowAnalysis,
            &cancel,
        )
    };
    result.map_err(|e| {
        if matches!(e, Error::Io(_)) {
            Failure::new("resource_limit", "PGN output budget exceeded")
        } else {
            Failure::native(e)
        }
    })?;
    String::from_utf8(out.bytes).map_err(|_| Failure::new("internal", "invalid native output"))
}
// Construct typed metadata from structured UI tag edits using the existing
// canonical tag encoder and native header-only interchange admission.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct HeaderInput {
    tags: std::collections::BTreeMap<String, String>,
    mainline_plies: u32,
}
fn header_from_tags(bytes: &[u8]) -> Result<chessdb::record::Header> {
    use pgnvault_core::native_writer::{push_canonical_tag_bytes, validate_canonical_tag_name};
    let input: HeaderInput =
        serde_json::from_slice(bytes).map_err(|e| Failure::new("invalid_game", e.to_string()))?;
    if input.mainline_plies as usize > MAX_TOTAL_MOVES {
        return Err(Failure::new("resource_limit", "move limit"));
    }
    let mut encoded = Vec::new();
    if input.tags.is_empty() {
        // Native "?" is the missing Event fact. Ensure one header-only record,
        // including the empty editing case, without inventing a result.
        push_canonical_tag_bytes(&mut encoded, "Event", "?", b"\n")
            .map_err(|e| Failure::new("invalid_game", e.to_string()))?;
    }
    for (name, value) in input.tags {
        validate_canonical_tag_name(&name)
            .map_err(|e| Failure::new("invalid_game", e.to_string()))?;
        push_canonical_tag_bytes(&mut encoded, &name, &value, b"\n")
            .map_err(|e| Failure::new("invalid_game", e.to_string()))?;
        if encoded.len() > MAX_INPUT_BYTES {
            return Err(Failure::new(
                "resource_limit",
                "header byte budget exceeded",
            ));
        }
    }
    let cfg = PgnInterchangeConfig {
        require_termination: false,
        ..PgnInterchangeConfig::default()
    };
    let mut header = None;
    read_pgn_games_bytes(&encoded, &cfg, &Cancel::default(), |g| {
        if header.is_some() {
            return Err(Error::Invalid("multiple header records".into()));
        }
        header = Some(g.header);
        Ok(())
    })
    .map_err(Failure::native)?;
    let mut header =
        header.ok_or_else(|| Failure::new("invalid_game", "native header admission failed"))?;
    header.mainline_plies = input.mainline_plies;
    Ok(header)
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
    if matches!(op, "serialize" | "serializeMovetext" | "serializeLine") {
        let cfg = writer_config(opts)?;
        return json_result(serialize(
            bytes,
            op != "serialize",
            op != "serializeLine",
            cfg,
        )?);
    }
    if op == "headerFromTags" {
        if opts != "{}" {
            return Err(Failure::new(
                "invalid_options",
                "header options must be empty",
            ));
        }
        return json_result(header_from_tags(bytes)?);
    }
    let o = options(opts)?;
    match op {
        "split" => json_result(split(bytes, &o)?),
        "headers" => json_result(headers(bytes, &o)?),
        "parse" => json_result(parse(bytes, &o)?),
        "parseMovetext" => json_result(parse_movetext(bytes, &o)?),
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
