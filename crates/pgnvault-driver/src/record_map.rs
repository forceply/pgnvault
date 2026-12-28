//! Mapping from `pgnvault-core` PGN records into `chessdb =0.5.0` logical records,
//! borrowed views, and native annotation inventory (`N11`).

use pgnvault_core::publisher::PublisherDialect;
use std::collections::BTreeMap;

use chessdb::annotation::{Attachment, Placement, Value};
use chessdb::metadata::{
    Fact, MetadataView, NumberField, PartialDate, PlayerSide, RatingKind, Score, TextField,
};
use chessdb::query::{Cancellation, QueryError, Truth};
use chessdb::read::{CoverageSummary, ProjectionCoverage};
use chessdb::record::records::{PlayableRecord, RecordAttributes};
use chessdb::record::{Annotation, Entity, Error, Game, Header, Line, Node, Start};
use chessdb::{GameId, MainlineView, VariationLine};
use chessdb_exec::annotation::{BorrowedAnnotations, Compiled as CompiledAnnotation};
use chessdb_exec::query::EvaluationView;
use gigachess::{Board, Variant};
use pgnvault_core::lex::{BorrowedLexEvent, visit_record_normalized_with_optional_dialect};
use pgnvault_core::policy::{
    DiagnosticKind, DuplicateTagPolicy, MoveIndicatorPolicy, ParseMode, RecordId, VariantMode,
};
use pgnvault_core::replay::ReplayConfig;
use pgnvault_core::san::{
    resolve_san_and_play_fast_bytes_with_castling_notation, validate_move_indicator,
};
use pgnvault_core::scan::{OwnedTag, RecordSpan, select_tag_value};

/// Native PGN projection coverage receipt (`Inventory::NativeSource`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PgnCoverage {
    pub observed: u64,
    pub text: u64,
    pub symbols: u64,
}

impl ProjectionCoverage for PgnCoverage {
    fn summary(&self) -> CoverageSummary {
        CoverageSummary::NativeSource {
            observed: self.observed,
            text: self.text,
            symbols: self.symbols,
            omitted: 0,
            unresolved_attachments: 0,
            relocated_text: 0,
            language_labels_omitted: 0,
            symbol_roles_omitted: 0,
            decoding_fallback: 0,
            metadata_incomplete: false,
        }
    }
}

/// Owned annotation entry used for native borrowed annotation scanning (`Q2`/`Q3`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FlatAnnotationKind {
    Text(String),
    Symbol(u16),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FlatAttachment {
    Initial {
        path: Vec<u32>,
    },
    Move {
        path: Vec<u32>,
        ply: u32,
        placement: Placement,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FlatAnnotation {
    pub attachment: FlatAttachment,
    pub kind: FlatAnnotationKind,
}

/// One indexed playable PGN record inside [`crate::PgnDatabase`].
#[derive(Clone, Debug)]
pub struct IndexedPgnRecord {
    pub id: GameId,
    pub span: RecordSpan,
    pub playable: PlayableRecord,
    pub start_board: Board,
    pub mainline_words: Vec<u16>,
    pub variations: Vec<(Vec<u32>, Vec<u16>)>,
    pub annotations: Vec<FlatAnnotation>,
    pub coverage: PgnCoverage,
    /// When `false`, `playable.game.line` and `playable.game.header.tags` are deferred
    /// and lazily reconstructed from immutable backing PGN bytes on demand (`read_record` /
    /// variation-tree replay), cutting 1M-game driver memory by ~8x.
    pub(crate) line_materialized: bool,
}

impl MetadataView for IndexedPgnRecord {
    fn text(&self, field: TextField) -> Fact<&str> {
        self.playable.text(field)
    }

    fn number(&self, field: NumberField) -> Fact<u32> {
        self.playable.number(field)
    }

    fn eco_code(&self) -> Fact<chessdb::metadata::EcoCode> {
        self.playable.eco_code()
    }

    fn date(&self) -> Fact<PartialDate> {
        self.playable.date()
    }

    fn event_date(&self) -> Fact<PartialDate> {
        self.playable.event_date()
    }

    fn rating(&self, side: PlayerSide, kind: RatingKind) -> Fact<u32> {
        self.playable.rating(side, kind)
    }

    fn reported_count(
        &self,
        unit: chessdb::metadata::CountUnit,
    ) -> Fact<chessdb::metadata::ReportedCount> {
        self.playable.reported_count(unit)
    }

    fn score(&self) -> Fact<Score> {
        self.playable.score()
    }

    fn award_method(&self) -> Fact<chessdb::metadata::AwardMethod> {
        self.playable.award_method()
    }

    fn time_controls(&self) -> Fact<chessdb::metadata::TimeControls> {
        self.playable.time_controls()
    }
}

impl MetadataView for &IndexedPgnRecord {
    fn text(&self, field: TextField) -> Fact<&str> {
        (*self).text(field)
    }

    fn number(&self, field: NumberField) -> Fact<u32> {
        (*self).number(field)
    }

    fn eco_code(&self) -> Fact<chessdb::metadata::EcoCode> {
        (*self).eco_code()
    }

    fn date(&self) -> Fact<PartialDate> {
        (*self).date()
    }

    fn event_date(&self) -> Fact<PartialDate> {
        (*self).event_date()
    }

    fn rating(&self, side: PlayerSide, kind: RatingKind) -> Fact<u32> {
        (*self).rating(side, kind)
    }

    fn reported_count(
        &self,
        unit: chessdb::metadata::CountUnit,
    ) -> Fact<chessdb::metadata::ReportedCount> {
        (*self).reported_count(unit)
    }

    fn score(&self) -> Fact<Score> {
        (*self).score()
    }

    fn award_method(&self) -> Fact<chessdb::metadata::AwardMethod> {
        (*self).award_method()
    }

    fn time_controls(&self) -> Fact<chessdb::metadata::TimeControls> {
        (*self).time_controls()
    }
}

impl BorrowedAnnotations for IndexedPgnRecord {
    fn visit_annotations(
        &self,
        _demand: chessdb::annotation::Demand,
        mut visit: impl FnMut(chessdb::annotation::AnnotationRef<'_>) -> chessdb::query::Result<()>,
        cancel: Cancellation<'_>,
    ) -> chessdb::query::Result<bool> {
        for ann in &self.annotations {
            cancel.check()?;
            let attachment = match &ann.attachment {
                FlatAttachment::Initial { path } => Attachment::Initial { path },
                FlatAttachment::Move {
                    path,
                    ply,
                    placement,
                } => Attachment::Move {
                    path,
                    ply: *ply,
                    placement: *placement,
                },
            };
            let value = match &ann.kind {
                FlatAnnotationKind::Text(s) => Value::Text(s.as_str()),
                FlatAnnotationKind::Symbol(n) => Value::Symbol(*n),
            };
            visit(chessdb::annotation::AnnotationRef::new(
                attachment, value, None,
            ))?;
        }
        Ok(true)
    }
}

impl EvaluationView for IndexedPgnRecord {
    fn annotation(
        &self,
        predicate: &CompiledAnnotation,
        scratch: &mut String,
    ) -> chessdb::query::Result<Truth> {
        self.evaluate(predicate, scratch, Cancellation::default())
    }
}

/// Borrowed mainline view for [`chessdb::BorrowedMainline`].
pub struct PgnMainlineView<'a> {
    pub(crate) start: Board,
    pub(crate) words: &'a [u16],
}

impl MainlineView for PgnMainlineView<'_> {
    fn start(&self) -> chessdb::record::Result<Board> {
        Ok(self.start)
    }

    fn moves(&self) -> VariationLine<'_> {
        VariationLine::from_words(self.words)
    }
}

fn parse_pgn_date(raw: &str) -> PartialDate {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.starts_with('?') {
        return PartialDate::default();
    }
    let mut parts = trimmed.split('.');
    let year = match parts.next().and_then(|s| s.parse::<u16>().ok()) {
        Some(y) if y > 0 => y,
        _ => return PartialDate::default(),
    };
    let month = parts
        .next()
        .and_then(|s| s.parse::<u8>().ok())
        .filter(|m| (1..=12).contains(m));
    let day = if month.is_some() {
        parts
            .next()
            .and_then(|s| s.parse::<u8>().ok())
            .filter(|d| (1..=31).contains(d))
    } else {
        None
    };
    let candidate = PartialDate { year, month, day };
    if candidate.valid() {
        candidate
    } else {
        PartialDate::default()
    }
}

fn parse_pgn_elo(raw: Option<&str>) -> Fact<u32> {
    let Some(s) = raw.map(str::trim).filter(|s| !s.is_empty()) else {
        return Fact::Missing;
    };
    if s == "?" || s == "-" || s == "0" {
        return Fact::Missing;
    }
    match s.parse::<u32>() {
        Ok(v) if v > 0 => Fact::Value(v),
        _ => Fact::Undecodable,
    }
}

fn parse_pgn_result(raw: Option<&str>) -> Fact<Score> {
    let Some(s) = raw.map(str::trim).filter(|s| !s.is_empty()) else {
        return Fact::Missing;
    };
    match s {
        "1-0" => Fact::Value(Score::WhiteWin),
        "0-1" => Fact::Value(Score::BlackWin),
        "1/2-1/2" => Fact::Value(Score::Draw),
        "*" => Fact::Value(Score::Unfinished),
        "0-0" => Fact::Value(Score::BothLost),
        "?" => Fact::Missing,
        _ => Fact::Undecodable,
    }
}

fn termination_to_score(term: pgnvault_core::policy::GameTermination) -> Score {
    match term {
        pgnvault_core::policy::GameTermination::WhiteWins => Score::WhiteWin,
        pgnvault_core::policy::GameTermination::BlackWins => Score::BlackWin,
        pgnvault_core::policy::GameTermination::Draw => Score::Draw,
        pgnvault_core::policy::GameTermination::Star => Score::Unfinished,
    }
}

/// Resolve authoritative `Header::result` from `[Result]` tag and top-level movetext
/// termination marker (`Fix 2.3`):
/// - Matching tag and movetext termination agree directly.
/// - When `[Result]` tag is absent (or `"?"`) and movetext termination is present, preserve
///   the known movetext outcome (e.g., tagless `1. e4 e5 1-0` -> `WhiteWin`, `1. e4 *` -> `Unfinished`).
/// - When both tag and movetext termination are absent, preserve `Fact::Missing` without inventing an outcome.
/// - `[Result "0-0"]` (`BothLost`) with `*` or absent movetext preserves `Score::BothLost`
///   (since PGN has no `0-0` movetext termination token; serialization rejects `BothLost` explicitly).
/// - Contradictory tag vs movetext outcomes (or undecodable Result tags) fail with `Error::Invalid`
///   in `ParseMode::Strict` and resolve deterministically in `ParseMode::Tolerant`.
fn resolve_authoritative_result(
    raw_tag: Option<&str>,
    movetext_termination: Option<pgnvault_core::policy::GameTermination>,
    mode: ParseMode,
) -> Result<Fact<Score>, Error> {
    let tag_fact = parse_pgn_result(raw_tag);
    let term_score = movetext_termination.map(termination_to_score);

    match (tag_fact, term_score) {
        (Fact::Value(t), Some(m)) => {
            if t == m {
                Ok(Fact::Value(t))
            } else if t == Score::BothLost && m == Score::Unfinished {
                Ok(Fact::Value(Score::BothLost))
            } else if mode == ParseMode::Strict {
                Err(Error::Invalid(format!(
                    "contradictory Result tag `{t:?}` and movetext termination `{m:?}`"
                )))
            } else if m != Score::Unfinished {
                Ok(Fact::Value(m))
            } else {
                Ok(Fact::Value(t))
            }
        }
        (Fact::Value(t), None) => Ok(Fact::Value(t)),
        (Fact::Missing, Some(m)) => Ok(Fact::Value(m)),
        (Fact::Missing, None) => Ok(Fact::Missing),
        (Fact::Undecodable, Some(m)) => {
            if mode == ParseMode::Strict {
                Err(Error::Invalid(format!(
                    "invalid Result tag value {:?}",
                    raw_tag.unwrap_or("")
                )))
            } else {
                Ok(Fact::Value(m))
            }
        }
        (Fact::Undecodable, None) => {
            if mode == ParseMode::Strict {
                Err(Error::Invalid(format!(
                    "invalid Result tag value {:?}",
                    raw_tag.unwrap_or("")
                )))
            } else {
                Ok(Fact::Undecodable)
            }
        }
        (Fact::Unsupported, _) => Ok(Fact::Unsupported),
    }
}

/// Preserve accepted non-empty optional text tag values verbatim (without trimming)
/// so committed records match reopened snapshots identically.
fn non_empty_opt(raw: Option<&str>) -> Option<String> {
    raw.filter(|s| !s.is_empty()).map(ToOwned::to_owned)
}

/// Edwards 1994 §9 treats exact `"?"` as the unknown/absent sentinel for Seven Tag Roster
/// text fields (`Event`, `Site`, `Round`, `White`, `Black`). All other non-empty values
/// (including leading/trailing spaces) are preserved verbatim without trimming.
fn str_text_opt(raw: Option<&str>) -> Option<String> {
    raw.filter(|s| !s.is_empty() && *s != "?")
        .map(ToOwned::to_owned)
}

fn detect_variant(tags: &[OwnedTag], mode: VariantMode, policy: DuplicateTagPolicy) -> Variant {
    match mode {
        VariantMode::Standard => Variant::Standard,
        VariantMode::Chess960 => Variant::Chess960,
        VariantMode::AutoFromTag => {
            if let Ok(Some(val)) = select_tag_value(tags, "Variant", policy) {
                let lower = val.to_ascii_lowercase();
                if lower.contains("960") || lower.contains("fischer") {
                    return Variant::Chess960;
                }
            }
            if let Ok(Some(fen)) = select_tag_value(tags, "FEN", policy)
                && let Some(castling) = fen.split_whitespace().nth(2)
                && castling.bytes().any(|b| {
                    matches!(b, b'A'..=b'H' | b'a'..=b'h')
                        && !matches!(b, b'K' | b'Q' | b'k' | b'q')
                })
            {
                return Variant::Chess960;
            }
            Variant::Standard
        }
    }
}

struct LineBuilder {
    board: Board,
    pre_last_move: Board,
    line: Line,
    pending_move_indicator: bool,
    pending_before_comments: Vec<String>,
}

pub(crate) fn flatten_line_variations(
    line: &Line,
    path: &mut Vec<u32>,
    out_vars: &mut Vec<(Vec<u32>, Vec<u16>)>,
    out_anns: &mut Vec<FlatAnnotation>,
) {
    for c in &line.initial_comments {
        out_anns.push(FlatAnnotation {
            attachment: FlatAttachment::Initial { path: path.clone() },
            kind: FlatAnnotationKind::Text(c.clone()),
        });
    }

    for (idx, node) in line.moves.iter().enumerate() {
        let ply = (idx as u32) + 1;
        for c in &node.annotation.before {
            out_anns.push(FlatAnnotation {
                attachment: FlatAttachment::Move {
                    path: path.clone(),
                    ply,
                    placement: Placement::Before,
                },
                kind: FlatAnnotationKind::Text(c.clone()),
            });
        }
        for c in &node.annotation.after {
            out_anns.push(FlatAnnotation {
                attachment: FlatAttachment::Move {
                    path: path.clone(),
                    ply,
                    placement: Placement::After,
                },
                kind: FlatAnnotationKind::Text(c.clone()),
            });
        }
        for &nag in &node.annotation.nags {
            out_anns.push(FlatAnnotation {
                attachment: FlatAttachment::Move {
                    path: path.clone(),
                    ply,
                    placement: Placement::After,
                },
                kind: FlatAnnotationKind::Symbol(nag),
            });
        }

        for (sib_ord, alt) in node.alternatives.iter().enumerate() {
            path.push(idx as u32);
            path.push(sib_ord as u32);
            let words: Vec<u16> = alt.moves.iter().map(|n| n.word).collect();
            out_vars.push((path.clone(), words));
            flatten_line_variations(alt, path, out_vars, out_anns);
            path.pop();
            path.pop();
        }
    }
}

fn resolve_driver_start(tags: &[OwnedTag], config: &ReplayConfig) -> Result<(Board, Start), Error> {
    let dup_policy = config.parse_options.duplicate_tag_policy;
    let get_tag = |name: &str| -> Result<Option<&str>, Error> {
        select_tag_value(tags, name, dup_policy)
            .map_err(|_| Error::Invalid(format!("duplicate tag `{name}`")))
    };

    let variant = detect_variant(tags, config.variant_mode, dup_policy);
    let fen_opt = get_tag("FEN")?;
    let setup_opt = get_tag("SetUp")?;

    match (setup_opt, fen_opt) {
        (Some("1"), Some(fen)) => {
            let b = gigachess::fen::parse_fen_with_variant(fen, variant)
                .map_err(|e| Error::Invalid(format!("invalid FEN: {e}")))?;
            Ok((
                b,
                Start::Fen {
                    fen: fen.to_owned(),
                    chess960: b.is_chess960(),
                },
            ))
        }
        (Some("1"), None) => Err(Error::Invalid("[SetUp \"1\"] without [FEN]".into())),
        (None | Some("0"), Some(fen)) => {
            if config.parse_options.parse_mode == ParseMode::Strict {
                return Err(Error::Invalid("[FEN] without [SetUp \"1\"]".into()));
            }
            let b = gigachess::fen::parse_fen_with_variant(fen, variant)
                .map_err(|e| Error::Invalid(format!("invalid FEN: {e}")))?;
            Ok((
                b,
                Start::Fen {
                    fen: fen.to_owned(),
                    chess960: b.is_chess960(),
                },
            ))
        }
        (_, None) => Ok((Board::startpos(), Start::Standard)),
        (Some(_), Some(fen)) => {
            if config.parse_options.parse_mode == ParseMode::Strict {
                return Err(Error::Invalid("unexpected [SetUp] with [FEN]".into()));
            }
            let b = gigachess::fen::parse_fen_with_variant(fen, variant)
                .map_err(|e| Error::Invalid(format!("invalid FEN: {e}")))?;
            Ok((
                b,
                Start::Fen {
                    fen: fen.to_owned(),
                    chess960: b.is_chess960(),
                },
            ))
        }
    }
}

/// Build an [`IndexedPgnRecord`] directly from one `pgnvault-core` record slice
/// using the fused zero-allocation [`visit_record_normalized_with_optional_dialect`] scanner.
pub fn build_indexed_record(
    record_bytes: &[u8],
    span: RecordSpan,
    config: &ReplayConfig,
) -> Result<IndexedPgnRecord, Error> {
    build_indexed_record_inner(record_bytes, span, config, None, true)
}

pub(crate) fn build_indexed_record_with_optional_dialect(
    record_bytes: &[u8],
    span: RecordSpan,
    config: &ReplayConfig,
    dialect: Option<&PublisherDialect>,
    materialize_line: bool,
) -> Result<IndexedPgnRecord, Error> {
    build_indexed_record_inner(record_bytes, span, config, dialect, materialize_line)
}
fn build_indexed_record_inner(
    record_bytes: &[u8],
    span: RecordSpan,
    config: &ReplayConfig,
    dialect: Option<&PublisherDialect>,
    materialize_line: bool,
) -> Result<IndexedPgnRecord, Error> {
    if record_bytes.len() > config.parse_options.budget.max_working_memory_bytes {
        return Err(Error::ResourceLimit);
    }
    let mut tags = Vec::new();
    let mut diagnostics = Vec::new();
    let mut start_state: Option<(Board, Start)> = None;
    let mut stack: Vec<LineBuilder> = Vec::new();
    let mut pending_initial_comments: Vec<String> = Vec::new();
    let mut movetext_termination: Option<pgnvault_core::policy::GameTermination> = None;

    let ensure_start = |start_state: &mut Option<(Board, Start)>,
                        stack: &mut Vec<LineBuilder>,
                        pending_comments: &mut Vec<String>,
                        tags: &[OwnedTag]|
     -> Result<(), Error> {
        if start_state.is_some() {
            return Ok(());
        }
        let (b, st) = resolve_driver_start(tags, config)?;
        stack.push(LineBuilder {
            board: b,
            pre_last_move: b,
            line: Line {
                initial_comments: std::mem::take(pending_comments),
                moves: Vec::with_capacity(32),
            },
            pending_move_indicator: false,
            pending_before_comments: Vec::new(),
        });
        *start_state = Some((b, st));
        Ok(())
    };

    let visit_res = visit_record_normalized_with_optional_dialect(
        record_bytes,
        span.trimmed_range.start,
        Some(span.id),
        &config.parse_options,
        dialect,
        &mut diagnostics,
        |ev, _diags| -> Result<(), Error> {
            match ev {
                BorrowedLexEvent::Tag { name, value, span } => {
                    tags.push(OwnedTag {
                        name: name.into_owned(),
                        value: value.into_owned(),
                        span,
                    });
                }
                BorrowedLexEvent::Result { marker, .. } => {
                    if start_state.is_some()
                        && config.move_indicator_policy == MoveIndicatorPolicy::StrictBranchLocal
                    {
                        let frame = stack.last().unwrap();
                        if (frame.pending_move_indicator
                            || !frame.pending_before_comments.is_empty())
                            && config.parse_options.parse_mode == ParseMode::Strict
                        {
                            return Err(Error::Invalid(
                                "dangling PGN move indicator before termination".into(),
                            ));
                        }
                    }
                    movetext_termination = Some(marker);
                }
                BorrowedLexEvent::MoveNumber { text, .. } => {
                    ensure_start(
                        &mut start_state,
                        &mut stack,
                        &mut pending_initial_comments,
                        &tags,
                    )?;
                    let frame = stack.last_mut().unwrap();
                    if config.move_indicator_policy == MoveIndicatorPolicy::StrictBranchLocal {
                        if frame.pending_move_indicator {
                            if config.parse_options.parse_mode == ParseMode::Strict {
                                return Err(Error::Invalid(format!(
                                    "duplicate PGN move indicator `{text}`"
                                )));
                            }
                        } else if let Err(detail) =
                            validate_move_indicator(text.as_bytes(), &frame.board)
                            && config.parse_options.parse_mode == ParseMode::Strict
                        {
                            return Err(Error::Invalid(detail));
                        }
                    }
                    frame.pending_move_indicator = true;
                }
                BorrowedLexEvent::San { text, .. } => {
                    ensure_start(
                        &mut start_state,
                        &mut stack,
                        &mut pending_initial_comments,
                        &tags,
                    )?;
                    let frame = stack.last_mut().unwrap();
                    let pre = frame.board;
                    match resolve_san_and_play_fast_bytes_with_castling_notation(
                        &mut frame.board,
                        text.as_bytes(),
                        config.suffix_policy,
                        config.null_move_policy,
                        config.parse_options.parse_mode.into(),
                    ) {
                        Ok(res) => {
                            frame.pre_last_move = pre;
                            frame.pending_move_indicator = false;
                            let before = std::mem::take(&mut frame.pending_before_comments);
                            frame.line.moves.push(Node {
                                word: res.mv.word(),
                                annotation: Annotation {
                                    before,
                                    after: Vec::new(),
                                    nags: Vec::new(),
                                },
                                alternatives: Vec::new(),
                            });
                        }
                        Err(e) => {
                            if config.parse_options.parse_mode == ParseMode::Strict
                                || dialect.is_some()
                            {
                                return Err(Error::Corrupt(format!("SAN `{text}` failed: {e:?}")));
                            }
                        }
                    }
                }
                BorrowedLexEvent::Comment { text, .. } => {
                    // Defer board resolution for inter-tag / pre-movetext comments so any
                    // following `[SetUp]`/`[FEN]`/`[Variant]` tags are collected first.
                    if start_state.is_none() {
                        pending_initial_comments.push(text.into_owned());
                    } else {
                        let frame = stack.last_mut().unwrap();
                        if frame.pending_move_indicator {
                            frame.pending_before_comments.push(text.into_owned());
                        } else if let Some(last_node) = frame.line.moves.last_mut() {
                            last_node.annotation.after.push(text.into_owned());
                        } else {
                            frame.line.initial_comments.push(text.into_owned());
                        }
                    }
                }
                BorrowedLexEvent::Nag { code, raw, .. } => {
                    ensure_start(
                        &mut start_state,
                        &mut stack,
                        &mut pending_initial_comments,
                        &tags,
                    )?;
                    let frame = stack.last_mut().unwrap();
                    if dialect.is_some_and(|d| d.classify(raw.as_bytes()).is_some())
                        && (frame.pending_move_indicator || frame.line.moves.is_empty())
                    {
                        return Err(Error::Invalid(
                            "publisher numeric annotation has no preceding move".into(),
                        ));
                    }
                    if config.move_indicator_policy == MoveIndicatorPolicy::StrictBranchLocal
                        && frame.pending_move_indicator
                        && config.parse_options.parse_mode == ParseMode::Strict
                    {
                        return Err(Error::Invalid("NAG before move".into()));
                    }
                    if let Some(last_node) = frame.line.moves.last_mut() {
                        last_node.annotation.nags.push(code);
                    }
                }
                BorrowedLexEvent::RavStart { .. } => {
                    ensure_start(
                        &mut start_state,
                        &mut stack,
                        &mut pending_initial_comments,
                        &tags,
                    )?;
                    let parent = stack.last().unwrap();
                    if config.move_indicator_policy == MoveIndicatorPolicy::StrictBranchLocal
                        && (parent.pending_move_indicator || parent.line.moves.is_empty())
                        && config.parse_options.parse_mode == ParseMode::Strict
                    {
                        return Err(Error::Invalid(
                            "variation before move or after dangling move indicator".into(),
                        ));
                    }
                    let fork = parent.pre_last_move;
                    stack.push(LineBuilder {
                        board: fork,
                        pre_last_move: fork,
                        line: Line::default(),
                        pending_move_indicator: false,
                        pending_before_comments: Vec::new(),
                    });
                }
                BorrowedLexEvent::RavEnd { .. } => {
                    if stack.len() > 1 {
                        let closed = stack.pop().unwrap();
                        if config.move_indicator_policy == MoveIndicatorPolicy::StrictBranchLocal
                            && (closed.pending_move_indicator
                                || !closed.pending_before_comments.is_empty())
                            && config.parse_options.parse_mode == ParseMode::Strict
                        {
                            return Err(Error::Invalid(
                                "dangling move indicator before end of variation".into(),
                            ));
                        }
                        if let Some(parent_node) = stack.last_mut().unwrap().line.moves.last_mut() {
                            parent_node.alternatives.push(closed.line);
                        }
                    }
                }
            }
            Ok(())
        },
    );

    match visit_res {
        Ok(_) => {}
        Err(Ok(err)) => return Err(err),
        Err(Err(())) => {
            if diagnostics
                .iter()
                .any(|d| matches!(d.kind, DiagnosticKind::BudgetExceeded(_)))
            {
                return Err(Error::ResourceLimit);
            }
            if diagnostics
                .iter()
                .any(|d| matches!(d.kind, DiagnosticKind::Cancelled))
            {
                return Err(Error::Cancelled);
            }
            return Err(Error::Corrupt(format!(
                "lex error on record {}: {diagnostics:?}",
                span.id.0
            )));
        }
    }

    ensure_start(
        &mut start_state,
        &mut stack,
        &mut pending_initial_comments,
        &tags,
    )?;
    let (start_board, start_enum) = start_state.unwrap();
    let dup_policy = config.parse_options.duplicate_tag_policy;
    let get_tag = |name: &str| -> Result<Option<&str>, Error> {
        select_tag_value(&tags, name, dup_policy)
            .map_err(|_| Error::Invalid(format!("duplicate tag `{name}`")))
    };

    while stack.len() > 1 {
        let finished = stack.pop().unwrap().line;
        if let Some(parent_node) = stack.last_mut().unwrap().line.moves.last_mut() {
            parent_node.alternatives.push(finished);
        }
    }

    let root_line = stack.pop().unwrap().line;
    let mainline_words: Vec<u16> = root_line.moves.iter().map(|n| n.word).collect();

    let mut variations = Vec::new();
    let mut annotations = Vec::new();
    let mut path = Vec::new();
    flatten_line_variations(&root_line, &mut path, &mut variations, &mut annotations);

    let text_count = annotations
        .iter()
        .filter(|a| matches!(a.kind, FlatAnnotationKind::Text(_)))
        .count() as u64;
    let sym_count = annotations
        .iter()
        .filter(|a| matches!(a.kind, FlatAnnotationKind::Symbol(_)))
        .count() as u64;
    let coverage = PgnCoverage {
        observed: text_count + sym_count,
        text: text_count,
        symbols: sym_count,
    };

    let standard_handled = [
        "White",
        "Black",
        "Event",
        "Site",
        "Date",
        "WhiteElo",
        "BlackElo",
        "Result",
        "ECO",
        "Round",
        "Annotator",
        "Source",
        "FEN",
        "SetUp",
        crate::serializer::RECORD_KIND_TAG,
    ];
    let mut extra_tags = BTreeMap::new();
    if materialize_line {
        for t in &tags {
            if !standard_handled.contains(&t.name.as_str()) {
                extra_tags.insert(t.name.clone(), t.value.clone());
            }
        }
    }

    let id = GameId(span.id.0);
    let header = Header {
        id,
        white: Entity {
            id: None,
            name: str_text_opt(get_tag("White")?),
        },
        black: Entity {
            id: None,
            name: str_text_opt(get_tag("Black")?),
        },
        event: Entity {
            id: None,
            name: str_text_opt(get_tag("Event")?),
        },
        site: Entity {
            id: None,
            name: str_text_opt(get_tag("Site")?),
        },
        date: get_tag("Date")?.map(parse_pgn_date).unwrap_or_default(),
        white_elo: parse_pgn_elo(get_tag("WhiteElo")?),
        black_elo: parse_pgn_elo(get_tag("BlackElo")?),
        result: resolve_authoritative_result(
            get_tag("Result")?,
            movetext_termination,
            config.parse_options.parse_mode,
        )?,
        eco: non_empty_opt(get_tag("ECO")?),
        round: str_text_opt(get_tag("Round")?),
        tags: extra_tags,
        mainline_plies: mainline_words.len() as u32,
    };

    let stored_line = if materialize_line {
        root_line
    } else {
        Line::default()
    };
    let game = Game {
        header,
        start: start_enum,
        line: stored_line,
    };
    let mut attributes = RecordAttributes::authored(&game)?;
    attributes.annotator = non_empty_opt(get_tag("Annotator")?);
    attributes.source = non_empty_opt(get_tag("Source")?);
    if let Some(kind_tag) = get_tag(crate::serializer::RECORD_KIND_TAG)? {
        let trimmed = kind_tag.trim();
        if trimmed.eq_ignore_ascii_case("analysis") {
            attributes.kind = chessdb::record::records::RecordKind::Analysis;
        } else if trimmed.eq_ignore_ascii_case("game") {
            attributes.kind = chessdb::record::records::RecordKind::Game;
        } else {
            return Err(Error::Invalid(format!(
                "invalid reserved `{}` value `{kind_tag}`; expected `Game` or `Analysis`",
                crate::serializer::RECORD_KIND_TAG
            )));
        }
    }

    let playable = PlayableRecord { game, attributes };

    let _ = (RecordId(0), QueryError::Cancelled);

    let mut mainline_words = mainline_words;
    if !materialize_line {
        mainline_words.shrink_to_fit();
    }
    Ok(IndexedPgnRecord {
        id,
        span,
        playable,
        start_board,
        mainline_words,
        variations,
        annotations,
        coverage,
        line_materialized: materialize_line,
    })
}
