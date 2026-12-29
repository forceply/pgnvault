//! Bounded streaming and resident `chessdb::record::Game` PGN interchange built
//! directly on `pgnvault-core`'s single-pass `PgnVisitor` and `CanonicalMovetextEmitter`.
//!
//! Completes the shared ForcePly ADR-001 interchange contract (`u16` numeric NAGs,
//! explicit analysis null moves `--`/`Z0`, branch-local move-indicator validation,
//! and complete before/after/initial comment + variation attachment with identical
//! streaming and resident semantics across arbitrary chunk boundaries).

use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::ops::ControlFlow;

use chessdb::GameId;
use chessdb::metadata::{Fact, PartialDate, Score};
use chessdb::record::{Annotation, Cancel, Entity, Error, Game, Header, Line, Node, Start};
use gigachess::{Board, Color, Move, Variant};
use pgnvault_core::lex::CommentStyle;
use pgnvault_core::native_writer::{
    CanonicalMovetextEmitter, push_canonical_tag_bytes, validate_canonical_tag_name,
};
use pgnvault_core::policy::{
    CancelToken, CastlingNotation, DiagnosticKind, DuplicateTagPolicy, GameTermination,
    MoveIndicatorPolicy, NagPolicy, NullMovePolicy, ParseMode, RecordId, RecordStatus,
    SuffixPolicy, VariantMode,
};
use pgnvault_core::publisher::PublisherDialect;
use pgnvault_core::san::{
    resolve_san_and_play_fast_bytes_with_castling_notation, validate_move_indicator,
};
use pgnvault_core::scan::ParseOptions;
use pgnvault_core::stream_visit::{
    PgnVisitor, visit_pgn_bytes, visit_pgn_bytes_with_dialect, visit_pgn_reader,
    visit_pgn_reader_with_dialect,
};
use pgnvault_core::writer::CanonicalWriterConfig;

/// How PGN's `*` (unfinished/unknown) termination marker maps into `Header::result`.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash, Default)]
pub enum StarResultMapping {
    /// Map `*` to `Fact::Value(Score::Unfinished)` (standard ChessDB/PgnDatabase convention).
    #[default]
    Unfinished,
    /// Map `*` to `Fact::Missing` (used by consumers treating `*` as absent outcome).
    Missing,
}

/// Configuration for streaming and resident `Game` PGN interchange.
#[derive(Clone, Debug)]
pub struct PgnInterchangeConfig {
    pub parse_options: ParseOptions,
    pub null_move_policy: NullMovePolicy,
    pub move_indicator_policy: MoveIndicatorPolicy,
    pub suffix_policy: SuffixPolicy,
    pub variant_mode: VariantMode,
    pub require_termination: bool,
    pub require_non_empty_variations: bool,
    pub strict_tag_escapes: bool,
    pub star_result_mapping: StarResultMapping,
}

impl Default for PgnInterchangeConfig {
    fn default() -> Self {
        let parse_options = ParseOptions {
            parse_mode: ParseMode::Strict,
            duplicate_tag_policy: DuplicateTagPolicy::ErrorOnDuplicate,
            nag_policy: NagPolicy::ExtendedU16,
            ..ParseOptions::default()
        };
        Self {
            parse_options,
            null_move_policy: NullMovePolicy::AllowAnalysis,
            move_indicator_policy: MoveIndicatorPolicy::StrictBranchLocal,
            suffix_policy: SuffixPolicy::ValidatePresent,
            variant_mode: VariantMode::AutoFromTag,
            require_termination: true,
            require_non_empty_variations: true,
            strict_tag_escapes: true,
            star_result_mapping: StarResultMapping::Unfinished,
        }
    }
}

impl PgnInterchangeConfig {
    /// Strict interchange preset matching PlyByte's `Game` PGN contract (`*` -> `Fact::Missing`,
    /// `u16` NAGs, `--` null moves, branch-local move-indicator validation, strict duplicates/escapes).
    pub fn strict_canonical_interchange() -> Self {
        Self {
            star_result_mapping: StarResultMapping::Missing,
            ..Self::default()
        }
    }
}

struct Frame {
    board: Board,
    pre_last_move: Option<Board>,
    line: Line,
    pending_indicator: bool,
    pending_before: Vec<String>,
}

struct InterchangeVisitor<'a, F> {
    config: &'a PgnInterchangeConfig,
    castling_notation: CastlingNotation,
    cancel: &'a Cancel,
    visit: F,
    count: u64,
    error: Option<Error>,
    tags: BTreeMap<String, String>,
    tags_seen: bool,
    start: Option<Start>,
    stack: Vec<Frame>,
    pending_initial_comments: Vec<String>,
    start_override: Option<Board>,
}

impl<'a, F: FnMut(Game) -> Result<(), Error>> InterchangeVisitor<'a, F> {
    fn new(
        config: &'a PgnInterchangeConfig,
        castling_notation: CastlingNotation,
        cancel: &'a Cancel,
        visit: F,
    ) -> Self {
        Self {
            config,
            castling_notation,
            cancel,
            visit,
            count: 0,
            error: None,
            tags: BTreeMap::new(),
            tags_seen: false,
            start: None,
            stack: Vec::new(),
            pending_initial_comments: Vec::new(),
            start_override: None,
        }
    }

    fn fail(&mut self, err: Error) -> ControlFlow<()> {
        if self.error.is_none() {
            self.error = Some(err);
        }
        ControlFlow::Break(())
    }

    fn reset_game(&mut self) {
        self.tags.clear();
        self.tags_seen = false;
        self.start = None;
        self.stack.clear();
        self.pending_initial_comments.clear();
    }

    fn ensure_started(&mut self) -> Result<(), Error> {
        if self.start.is_some() {
            return Ok(());
        }
        if let Some(board) = self.start_override {
            self.stack.push(Frame {
                board,
                pre_last_move: None,
                line: Line {
                    initial_comments: std::mem::take(&mut self.pending_initial_comments),
                    moves: Vec::with_capacity(32),
                },
                pending_indicator: false,
                pending_before: Vec::new(),
            });
            self.start = Some(if board == Board::startpos() {
                Start::Standard
            } else {
                Start::Fen {
                    fen: board.to_fen(),
                    chess960: board.is_chess960(),
                }
            });
            return Ok(());
        }
        let variant = self.tags.get("Variant").map(String::as_str);
        let c960 = match variant {
            None | Some("Standard") => false,
            Some("Chess960" | "Fischerandom" | "Fischer Random") => true,
            _ => return Err(Error::Unsupported("PGN variant")),
        };
        let setup = self.tags.get("SetUp").map(String::as_str);
        let fen = self.tags.get("FEN").map(String::as_str);
        if setup.is_some_and(|v| v != "0" && v != "1")
            || (setup == Some("1") && fen.is_none())
            || (setup == Some("0") && fen.is_some())
        {
            return Err(Error::Invalid("inconsistent PGN setup".into()));
        }
        let (board, start) = match fen {
            Some(fen_str) => {
                let parsed = gigachess::fen::parse_fen(fen_str)
                    .map_err(|e| Error::Invalid(e.to_string()))?;
                let chess960 = if variant.is_some() {
                    c960
                } else {
                    match self.config.variant_mode {
                        VariantMode::Standard => false,
                        VariantMode::Chess960 => true,
                        VariantMode::AutoFromTag => parsed.is_chess960(),
                    }
                };
                let v = if chess960 {
                    Variant::Chess960
                } else {
                    Variant::Standard
                };
                let b = gigachess::fen::parse_fen_with_variant(fen_str, v)
                    .map_err(|e| Error::Invalid(e.to_string()))?;
                let canon_fen = b.to_fen();
                (
                    b,
                    Start::Fen {
                        fen: canon_fen,
                        chess960,
                    },
                )
            }
            None if c960 => return Err(Error::Invalid("Chess960 requires setup FEN".into())),
            None => (Board::startpos(), Start::Standard),
        };
        self.stack.push(Frame {
            board,
            pre_last_move: None,
            line: Line {
                initial_comments: std::mem::take(&mut self.pending_initial_comments),
                moves: Vec::with_capacity(32),
            },
            pending_indicator: false,
            pending_before: Vec::new(),
        });
        self.start = Some(start);
        Ok(())
    }
}

fn unescape_tag(raw: &[u8], strict_escapes: bool) -> Result<String, Error> {
    let mut out = Vec::with_capacity(raw.len());
    let mut i = 0usize;
    while i < raw.len() {
        let b = raw[i];
        if b == b'\\' {
            i += 1;
            if i >= raw.len() {
                return Err(Error::Invalid("unterminated PGN tag escape".into()));
            }
            let esc = raw[i];
            if esc == b'\\' || esc == b'"' {
                out.push(esc);
            } else if strict_escapes {
                return Err(Error::Invalid("invalid PGN tag escape".into()));
            } else {
                out.push(b'\\');
                out.push(esc);
            }
        } else if b == b'\n' || b == b'\r' || b == 0 {
            return Err(Error::Invalid(
                "unterminated or invalid PGN tag value".into(),
            ));
        } else {
            out.push(b);
        }
        i += 1;
    }
    String::from_utf8(out).map_err(|_| Error::Invalid("PGN tag value is not valid UTF-8".into()))
}

fn map_termination(term: GameTermination, star: StarResultMapping) -> Fact<Score> {
    match term {
        GameTermination::WhiteWins => Fact::Value(Score::WhiteWin),
        GameTermination::BlackWins => Fact::Value(Score::BlackWin),
        GameTermination::Draw => Fact::Value(Score::Draw),
        GameTermination::Star => match star {
            StarResultMapping::Unfinished => Fact::Value(Score::Unfinished),
            StarResultMapping::Missing => Fact::Missing,
        },
    }
}

fn parse_result_tag(raw: &str, star: StarResultMapping) -> Option<Fact<Score>> {
    match raw {
        "1-0" => Some(Fact::Value(Score::WhiteWin)),
        "0-1" => Some(Fact::Value(Score::BlackWin)),
        "1/2-1/2" => Some(Fact::Value(Score::Draw)),
        "*" => Some(match star {
            StarResultMapping::Unfinished => Fact::Value(Score::Unfinished),
            StarResultMapping::Missing => Fact::Missing,
        }),
        _ => None,
    }
}

fn parse_interchange_date(value: Option<String>) -> Result<PartialDate, Error> {
    let Some(s) = value else {
        return Ok(PartialDate::default());
    };
    let parts: Vec<&str> = s.split('.').collect();
    if parts.len() != 3 {
        return Err(Error::Invalid("invalid PGN date".into()));
    }
    fn comp(s: &str, max: u16) -> Result<Option<u16>, Error> {
        if !s.is_empty() && s.bytes().all(|b| b == b'?') {
            return Ok(None);
        }
        let n = s
            .parse::<u16>()
            .map_err(|_| Error::Invalid("invalid PGN date component".into()))?;
        if n == 0 {
            return Ok(None);
        }
        if n > max {
            return Err(Error::Invalid("PGN date component out of range".into()));
        }
        Ok(Some(n))
    }
    Ok(PartialDate {
        year: comp(parts[0], 9999)?.unwrap_or(0),
        month: comp(parts[1], 12)?.map(|x| x as u8),
        day: comp(parts[2], 31)?.map(|x| x as u8),
    })
}

fn parse_interchange_rating(value: Option<String>) -> Result<Fact<u32>, Error> {
    match value.as_deref() {
        None | Some("" | "?" | "-") => Ok(Fact::Missing),
        Some(s) => s
            .parse::<u32>()
            .map(|n| {
                if n == 0 {
                    Fact::Missing
                } else {
                    Fact::Value(n)
                }
            })
            .map_err(|_| Error::Invalid("invalid PGN rating".into())),
    }
}

fn known(value: Option<String>) -> Option<String> {
    value.filter(|s| !s.is_empty() && s != "?")
}

fn entity(value: Option<String>) -> Entity {
    Entity {
        id: None,
        name: known(value),
    }
}

impl<F: FnMut(Game) -> Result<(), Error>> PgnVisitor for InterchangeVisitor<'_, F> {
    #[inline(always)]
    fn wants_tags(&self) -> bool {
        true
    }
    #[inline(always)]
    fn wants_movetext(&self) -> bool {
        true
    }
    #[inline(always)]
    fn wants_variations(&self) -> bool {
        true
    }
    #[inline(always)]
    fn wants_move_numbers(&self) -> bool {
        true
    }

    fn begin_game(&mut self, _id: RecordId) -> ControlFlow<()> {
        if let Err(e) = self.cancel.check() {
            return self.fail(e);
        }
        if self.start_override.is_some() && self.count != 0 {
            return self.fail(Error::Invalid(
                "single bare movetext fragment required".into(),
            ));
        }
        self.reset_game();
        ControlFlow::Continue(())
    }

    fn tag(&mut self, name: &[u8], raw_value: &[u8]) -> ControlFlow<()> {
        if self.start_override.is_some() {
            return self.fail(Error::Invalid(
                "tags are not allowed in a bare movetext fragment".into(),
            ));
        }
        if let Err(e) = self.cancel.check() {
            return self.fail(e);
        }
        if self.start.is_some() {
            return self.fail(Error::Invalid(
                "PGN result missing before next record".into(),
            ));
        }
        self.tags_seen = true;
        let Ok(name_str) = std::str::from_utf8(name) else {
            return self.fail(Error::Invalid("PGN tag name is not valid UTF-8".into()));
        };
        if name_str.is_empty()
            || !name_str.bytes().all(|b| {
                b.is_ascii_alphanumeric() || matches!(b, b'_' | b'+' | b'#' | b'=' | b':' | b'-')
            })
        {
            return self.fail(Error::Invalid(format!("invalid PGN tag name `{name_str}`")));
        }
        let val = match unescape_tag(raw_value, self.config.strict_tag_escapes) {
            Ok(v) => v,
            Err(e) => return self.fail(e),
        };
        match self.config.parse_options.duplicate_tag_policy {
            DuplicateTagPolicy::ErrorOnDuplicate => {
                if self.tags.insert(name_str.to_owned(), val).is_some() {
                    return self.fail(Error::Invalid(format!("duplicate PGN tag `{name_str}`")));
                }
            }
            DuplicateTagPolicy::FirstWins => {
                self.tags.entry(name_str.to_owned()).or_insert(val);
            }
            DuplicateTagPolicy::LastWins => {
                self.tags.insert(name_str.to_owned(), val);
            }
        }
        ControlFlow::Continue(())
    }

    fn begin_movetext(&mut self) -> ControlFlow<()> {
        if let Err(e) = self.ensure_started() {
            return self.fail(e);
        }
        ControlFlow::Continue(())
    }

    fn move_number(&mut self, raw: &[u8]) -> ControlFlow<()> {
        if let Err(e) = self.ensure_started() {
            return self.fail(e);
        }
        let frame = self.stack.last_mut().unwrap();
        if self.config.move_indicator_policy == MoveIndicatorPolicy::StrictBranchLocal {
            if frame.pending_indicator {
                return self.fail(Error::Invalid(
                    "duplicate PGN move indicator before move".into(),
                ));
            }
            if let Err(msg) = validate_move_indicator(raw, &frame.board) {
                return self.fail(Error::Invalid(msg));
            }
        }
        frame.pending_indicator = true;
        ControlFlow::Continue(())
    }

    fn san(&mut self, san: &[u8], symbolic_nag: Option<u8>) -> ControlFlow<()> {
        if let Err(e) = self.cancel.check() {
            return self.fail(e);
        }
        if let Err(e) = self.ensure_started() {
            return self.fail(e);
        }
        let frame = self.stack.last_mut().unwrap();
        let pre = frame.board;
        let resolved = match resolve_san_and_play_fast_bytes_with_castling_notation(
            &mut frame.board,
            san,
            self.config.suffix_policy,
            self.config.null_move_policy,
            self.castling_notation,
        ) {
            Ok(r) => r,
            Err(e) => {
                let tok = String::from_utf8_lossy(san);
                return self.fail(Error::Invalid(format!("invalid SAN `{tok}`: {e:?}")));
            }
        };
        frame.pre_last_move = Some(pre);
        frame.pending_indicator = false;
        let before = std::mem::take(&mut frame.pending_before);
        let nags = symbolic_nag.map(u16::from).into_iter().collect();
        frame.line.moves.push(Node {
            word: resolved.mv.word(),
            annotation: Annotation {
                before,
                after: Vec::new(),
                nags,
            },
            alternatives: Vec::new(),
        });
        ControlFlow::Continue(())
    }

    fn nag(&mut self, code: u16) -> ControlFlow<()> {
        if let Err(e) = self.ensure_started() {
            return self.fail(e);
        }
        let frame = self.stack.last_mut().unwrap();
        if frame.pending_indicator {
            return self.fail(Error::Invalid("NAG before move".into()));
        }
        let Some(last) = frame.line.moves.last_mut() else {
            return self.fail(Error::Invalid("NAG without move".into()));
        };
        last.annotation.nags.push(code);
        ControlFlow::Continue(())
    }

    fn comment(&mut self, _style: CommentStyle, body: &[u8]) -> ControlFlow<()> {
        let Ok(text) = std::str::from_utf8(body) else {
            return self.fail(Error::Invalid("PGN comment is not valid UTF-8".into()));
        };
        if self.start.is_none() {
            self.pending_initial_comments.push(text.to_owned());
            return ControlFlow::Continue(());
        }
        let frame = self.stack.last_mut().unwrap();
        if frame.pending_indicator {
            frame.pending_before.push(text.to_owned());
        } else if let Some(last) = frame.line.moves.last_mut() {
            last.annotation.after.push(text.to_owned());
        } else {
            frame.line.initial_comments.push(text.to_owned());
        }
        ControlFlow::Continue(())
    }

    fn begin_variation(&mut self) -> ControlFlow<()> {
        if let Err(e) = self.ensure_started() {
            return self.fail(e);
        }
        if self.stack.len() > self.config.parse_options.budget.max_rav_depth {
            return self.fail(Error::Invalid("PGN variation depth exceeds limit".into()));
        }
        let parent = self.stack.last().unwrap();
        if parent.pending_indicator {
            return self.fail(Error::Invalid("variation before move".into()));
        }
        let Some(fork) = parent.pre_last_move else {
            return self.fail(Error::Invalid("variation without preceding move".into()));
        };
        self.stack.push(Frame {
            board: fork,
            pre_last_move: None,
            line: Line::default(),
            pending_indicator: false,
            pending_before: Vec::new(),
        });
        ControlFlow::Continue(())
    }

    fn end_variation(&mut self) -> ControlFlow<()> {
        if self.stack.len() <= 1 {
            return self.fail(Error::Invalid("unexpected closing variation".into()));
        }
        let closed = self.stack.pop().unwrap();
        if closed.pending_indicator || !closed.pending_before.is_empty() {
            return self.fail(Error::Invalid("unfinished move in variation".into()));
        }
        if self.config.require_non_empty_variations && closed.line.moves.is_empty() {
            return self.fail(Error::Invalid("empty variation".into()));
        }
        self.stack
            .last_mut()
            .unwrap()
            .line
            .moves
            .last_mut()
            .unwrap()
            .alternatives
            .push(closed.line);
        ControlFlow::Continue(())
    }

    fn end_game(&mut self, _id: RecordId, status: RecordStatus) -> ControlFlow<()> {
        if let Err(e) = self.cancel.check() {
            return self.fail(e);
        }
        if let Err(e) = self.ensure_started() {
            return self.fail(e);
        }
        if self.stack.len() != 1 {
            return self.fail(Error::Invalid("unclosed variation before result".into()));
        }
        let root = self.stack.pop().unwrap();
        if root.pending_indicator || !root.pending_before.is_empty() {
            return self.fail(Error::Invalid("unfinished move before result".into()));
        }
        let actual = match status {
            RecordStatus::Terminated(marker) => {
                map_termination(marker, self.config.star_result_mapping)
            }
            RecordStatus::Incomplete => {
                if self.config.require_termination {
                    return self.fail(Error::Invalid(
                        "PGN result or movetext termination missing".into(),
                    ));
                }
                // Incomplete records have no movetext marker. When explicitly
                // admitted, retain a valid authoritative Result tag if present;
                // default strict complete-record semantics are unchanged.
                match self
                    .tags
                    .get("Result")
                    .map(|s| parse_result_tag(s, self.config.star_result_mapping))
                {
                    Some(Some(result)) => result,
                    Some(None) => {
                        return self.fail(Error::Invalid("invalid PGN result tag".into()));
                    }
                    None => Fact::Missing,
                }
            }
            RecordStatus::RecoveredWithErrors(_) => {
                return self.fail(Error::Invalid("malformed PGN record".into()));
            }
        };

        let mut tags = std::mem::take(&mut self.tags);
        tags.remove("Variant");
        tags.remove("SetUp");
        tags.remove("FEN");
        if let Some(res_tag) = tags.remove("Result")
            && parse_result_tag(&res_tag, self.config.star_result_mapping) != Some(actual)
        {
            return self.fail(Error::Invalid("PGN result mismatch".into()));
        }
        let date = match parse_interchange_date(tags.remove("Date")) {
            Ok(d) => d,
            Err(e) => return self.fail(e),
        };
        let white_elo = match parse_interchange_rating(tags.remove("WhiteElo")) {
            Ok(r) => r,
            Err(e) => return self.fail(e),
        };
        let black_elo = match parse_interchange_rating(tags.remove("BlackElo")) {
            Ok(r) => r,
            Err(e) => return self.fail(e),
        };
        let Some(next_count) = self.count.checked_add(1) else {
            return self.fail(Error::Invalid("PGN game count overflow".into()));
        };
        self.count = next_count;
        let Ok(mainline_plies) = u32::try_from(root.line.moves.len()) else {
            return self.fail(Error::Invalid("ply count overflow".into()));
        };
        let header = Header {
            id: GameId(self.count),
            white: entity(tags.remove("White")),
            black: entity(tags.remove("Black")),
            event: entity(tags.remove("Event")),
            site: entity(tags.remove("Site")),
            date,
            white_elo,
            black_elo,
            result: actual,
            eco: known(tags.remove("ECO")),
            round: known(tags.remove("Round")),
            tags,
            mainline_plies,
        };
        let game = Game {
            header,
            start: self.start.take().unwrap(),
            line: root.line,
        };
        if let Err(e) = (self.visit)(game) {
            return self.fail(e);
        }
        ControlFlow::Continue(())
    }
}

fn finalize_visit<F>(
    visitor: InterchangeVisitor<'_, F>,
    report: pgnvault_core::policy::CoverageReport,
    cancel: &Cancel,
) -> Result<u64, Error> {
    if let Some(err) = visitor.error {
        return Err(err);
    }
    cancel.check()?;
    if report.error_records > 0 {
        if report
            .diagnostics
            .iter()
            .any(|d| matches!(d.kind, DiagnosticKind::BudgetExceeded(_)))
        {
            return Err(Error::ResourceLimit);
        }
        if report
            .diagnostics
            .iter()
            .any(|d| matches!(d.kind, DiagnosticKind::Cancelled))
        {
            return Err(Error::Cancelled);
        }
        let detail = report
            .diagnostics
            .first()
            .map(|d| format!("{:?}: {}", d.kind, d.detail))
            .unwrap_or_else(|| "malformed PGN stream".into());
        return Err(Error::Invalid(detail));
    }
    Ok(visitor.count)
}

/// Stream complete [`chessdb::record::Game`] records directly from any [`Read`] source
/// using `pgnvault-core`'s bounded rolling-window `visit_pgn_reader`.
///
/// Guarantees identical logical trees, before/after/initial comments, `u16` NAGs,
/// analysis null moves, and diagnostics across arbitrary chunk boundaries.
pub fn read_pgn_games<R: Read, F: FnMut(Game) -> Result<(), Error>>(
    reader: R,
    config: &PgnInterchangeConfig,
    cancel: &Cancel,
    visit: F,
) -> Result<u64, Error> {
    read_pgn_games_with_castling_notation(
        reader,
        config,
        config.parse_options.parse_mode.into(),
        cancel,
        visit,
    )
}

/// Read streaming games with an explicit castling spelling policy, independent of
/// structural parse mode. Existing strict structure and null/suffix checks are retained.
pub fn read_pgn_games_with_castling_notation<R: Read, F: FnMut(Game) -> Result<(), Error>>(
    reader: R,
    config: &PgnInterchangeConfig,
    castling_notation: CastlingNotation,
    cancel: &Cancel,
    visit: F,
) -> Result<u64, Error> {
    cancel.check()?;
    let mut opts = config.parse_options.clone();
    if opts.cancel.is_none() {
        opts.cancel = Some(CancelToken::new());
    }
    let mut visitor = InterchangeVisitor::new(config, castling_notation, cancel, visit);
    let report =
        visit_pgn_reader(reader, &opts, &mut visitor).map_err(|e| Error::Io(e.to_string()))?;
    finalize_visit(visitor, report, cancel)
}

/// Parse complete [`chessdb::record::Game`] records from a contiguous byte slice using
/// the exact same [`PgnVisitor`] state machine as [`read_pgn_games`].
pub fn read_pgn_games_bytes<F: FnMut(Game) -> Result<(), Error>>(
    bytes: &[u8],
    config: &PgnInterchangeConfig,
    cancel: &Cancel,
    visit: F,
) -> Result<u64, Error> {
    read_pgn_games_bytes_with_castling_notation(
        bytes,
        config,
        config.parse_options.parse_mode.into(),
        cancel,
        visit,
    )
}

/// Contiguous-byte equivalent of [read_pgn_games_with_castling_notation].
pub fn read_pgn_games_bytes_with_castling_notation<F: FnMut(Game) -> Result<(), Error>>(
    bytes: &[u8],
    config: &PgnInterchangeConfig,
    castling_notation: CastlingNotation,
    cancel: &Cancel,
    visit: F,
) -> Result<u64, Error> {
    cancel.check()?;
    let mut visitor = InterchangeVisitor::new(config, castling_notation, cancel, visit);
    let report = visit_pgn_bytes(bytes, &config.parse_options, &mut visitor);
    finalize_visit(visitor, report, cancel)
}

/// Bounded streaming shared-Game interchange with explicitly admitted publisher marks.
pub fn read_pgn_games_with_dialect<R: Read, F: FnMut(Game) -> Result<(), Error>>(
    reader: R,
    config: &PgnInterchangeConfig,
    dialect: &PublisherDialect,
    cancel: &Cancel,
    visit: F,
) -> Result<u64, Error> {
    read_pgn_games_with_dialect_and_castling_notation(
        reader,
        config,
        dialect,
        config.parse_options.parse_mode.into(),
        cancel,
        visit,
    )
}
/// Publisher admission and castling aliases are independent of strict structural checks.
pub fn read_pgn_games_with_dialect_and_castling_notation<
    R: Read,
    F: FnMut(Game) -> Result<(), Error>,
>(
    reader: R,
    config: &PgnInterchangeConfig,
    dialect: &PublisherDialect,
    castling: CastlingNotation,
    cancel: &Cancel,
    visit: F,
) -> Result<u64, Error> {
    cancel.check()?;
    let mut opts = config.parse_options.clone();
    if opts.cancel.is_none() {
        opts.cancel = Some(CancelToken::new());
    }
    let mut visitor = InterchangeVisitor::new(config, castling, cancel, visit);
    let report = visit_pgn_reader_with_dialect(reader, &opts, dialect, &mut visitor)
        .map_err(|e| Error::Io(e.to_string()))?;
    finalize_visit(visitor, report, cancel)
}
/// Resident equivalent of read_pgn_games_with_dialect.
pub fn read_pgn_games_bytes_with_dialect<F: FnMut(Game) -> Result<(), Error>>(
    bytes: &[u8],
    config: &PgnInterchangeConfig,
    dialect: &PublisherDialect,
    cancel: &Cancel,
    visit: F,
) -> Result<u64, Error> {
    read_pgn_games_bytes_with_dialect_and_castling_notation(
        bytes,
        config,
        dialect,
        config.parse_options.parse_mode.into(),
        cancel,
        visit,
    )
}
pub fn read_pgn_games_bytes_with_dialect_and_castling_notation<
    F: FnMut(Game) -> Result<(), Error>,
>(
    bytes: &[u8],
    config: &PgnInterchangeConfig,
    dialect: &PublisherDialect,
    castling: CastlingNotation,
    cancel: &Cancel,
    visit: F,
) -> Result<u64, Error> {
    cancel.check()?;
    let mut visitor = InterchangeVisitor::new(config, castling, cancel, visit);
    let report = visit_pgn_bytes_with_dialect(bytes, &config.parse_options, dialect, &mut visitor);
    finalize_visit(visitor, report, cancel)
}
/// Read a single bare fragment from an explicit checked board without enabling
/// publisher annotations. No synthetic PGN tags or source rewriting.
pub fn read_movetext_game(
    bytes: &[u8],
    start: &Board,
    config: &PgnInterchangeConfig,
    cancel: &Cancel,
) -> Result<Game, Error> {
    read_movetext_game_optional(
        bytes,
        start,
        config,
        None,
        config.parse_options.parse_mode.into(),
        cancel,
    )
}
/// Read a bare fragment with opt-in publisher annotations; the result is optional.
pub fn read_movetext_game_with_dialect(
    bytes: &[u8],
    start: &Board,
    config: &PgnInterchangeConfig,
    dialect: &PublisherDialect,
    cancel: &Cancel,
) -> Result<Game, Error> {
    read_movetext_game_with_dialect_and_castling_notation(
        bytes,
        start,
        config,
        dialect,
        config.parse_options.parse_mode.into(),
        cancel,
    )
}
pub fn read_movetext_game_with_dialect_and_castling_notation(
    bytes: &[u8],
    start: &Board,
    config: &PgnInterchangeConfig,
    dialect: &PublisherDialect,
    castling: CastlingNotation,
    cancel: &Cancel,
) -> Result<Game, Error> {
    read_movetext_game_optional(bytes, start, config, Some(dialect), castling, cancel)
}
fn read_movetext_game_optional(
    bytes: &[u8],
    start: &Board,
    config: &PgnInterchangeConfig,
    dialect: Option<&PublisherDialect>,
    castling: CastlingNotation,
    cancel: &Cancel,
) -> Result<Game, Error> {
    cancel.check()?;
    let mut config = config.clone();
    config.require_termination = false;
    let mut result = None;
    let mut visitor = InterchangeVisitor::new(&config, castling, cancel, |g| {
        if result.replace(g).is_some() {
            return Err(Error::Invalid(
                "single bare movetext fragment required".into(),
            ));
        }
        Ok(())
    });
    visitor.start_override = Some(*start);
    let report = if let Some(dialect) = dialect {
        visit_pgn_bytes_with_dialect(bytes, &config.parse_options, dialect, &mut visitor)
    } else {
        visit_pgn_bytes(bytes, &config.parse_options, &mut visitor)
    };
    if visitor.count == 0
        && visitor.error.is_none()
        && report.error_records == 0
        && report.incomplete_records == 0
        && bytes.iter().all(u8::is_ascii_whitespace)
    {
        let _ = visitor.begin_game(RecordId(0));
        let _ = visitor.end_game(RecordId(0), RecordStatus::Incomplete);
    }
    finalize_visit(visitor, report, cancel)?;
    result.ok_or_else(|| Error::Invalid("no bare movetext fragment".into()))
}

const RESERVED_INTERCHANGE_TAGS: &[&str] = &[
    "White", "Black", "Event", "Site", "Date", "Round", "Result", "ECO", "WhiteElo", "BlackElo",
    "SetUp", "FEN", "Variant",
];

fn emit_line(
    line: &Line,
    mut board: Board,
    em: &mut CanonicalMovetextEmitter<'_>,
    nag_policy: NagPolicy,
    null_move_policy: NullMovePolicy,
    cancel: &Cancel,
    depth: usize,
) -> Result<(), Error> {
    if depth > 128 {
        return Err(Error::Invalid("PGN variation depth exceeds limit".into()));
    }
    for c in &line.initial_comments {
        cancel.check()?;
        em.push_comment(c)
            .map_err(|e| Error::Invalid(e.to_string()))?;
    }
    let mut need_black = true;
    for node in &line.moves {
        cancel.check()?;
        let pre = board;
        let has_before = !node.annotation.before.is_empty();
        if board.turn() == Color::White {
            em.push_move_number(board.fullmove_number(), true);
        } else if need_black || has_before {
            em.push_move_number(board.fullmove_number(), false);
        }
        need_black = false;
        for c in &node.annotation.before {
            cancel.check()?;
            em.push_comment(c)
                .map_err(|e| Error::Invalid(e.to_string()))?;
        }
        let mv = Move::from_word(node.word);
        if mv.is_null() && null_move_policy == NullMovePolicy::Reject {
            return Err(Error::Unsupported(
                "null move (--) requires NullMovePolicy::AllowAnalysis",
            ));
        }
        // Board::play performs the same checked admission and maintains the
        // full post-move state. Preserve the old diagnostic distinction on
        // failure only; successful emission must not validate twice.
        if board.play(mv).is_err() {
            let message = if pre.is_legal(mv) {
                "illegal export move"
            } else {
                "invalid move in PGN export"
            };
            return Err(Error::Invalid(message.into()));
        }
        em.push_san_split(&pre, mv, &board)
            .map_err(|_| Error::Invalid("invalid SAN in PGN export".into()))?;
        for &nag in &node.annotation.nags {
            if nag_policy == NagPolicy::StandardU8 && nag > u16::from(u8::MAX) {
                return Err(Error::Invalid(format!(
                    "NAG code ${nag} exceeds StandardU8 range 0..=255"
                )));
            }
            em.push_nag(nag);
        }
        for c in &node.annotation.after {
            cancel.check()?;
            em.push_comment(c)
                .map_err(|e| Error::Invalid(e.to_string()))?;
            need_black = true;
        }
        for alt in &node.alternatives {
            if alt.moves.is_empty() {
                return Err(Error::Invalid("empty variation".into()));
            }
            em.push_rav_open();
            emit_line(
                alt,
                pre,
                em,
                nag_policy,
                null_move_policy,
                cancel,
                depth + 1,
            )?;
            em.push_rav_close();
            need_black = true;
        }
    }
    Ok(())
}

/// Write just the canonical movetext of a shared game. Uses the same checked
/// native emitter as complete document export. When `include_result` is false,
/// no result marker is emitted; a final semicolon comment still ends with a mandatory
/// configured line ending, so appended tokens cannot become part of that comment.
pub fn write_pgn_movetext<W: Write>(
    game: &Game,
    mut out: W,
    config: &CanonicalWriterConfig,
    null_move_policy: NullMovePolicy,
    include_result: bool,
    cancel: &Cancel,
) -> Result<(), Error> {
    cancel.check()?;
    if game.header.mainline_plies as usize != game.line.moves.len() {
        return Err(Error::Invalid("header ply count mismatch".into()));
    }
    let result = if include_result {
        match game.header.result {
            Fact::Value(Score::WhiteWin) => Some("1-0"),
            Fact::Value(Score::BlackWin) => Some("0-1"),
            Fact::Value(Score::Draw) => Some("1/2-1/2"),
            Fact::Value(Score::Unfinished) | Fact::Missing => Some("*"),
            _ => {
                return Err(Error::Unsupported(
                    "result not faithfully representable in PGN",
                ));
            }
        }
    } else {
        None
    };
    let mut buf = Vec::new();
    let mut em = CanonicalMovetextEmitter::new(&mut buf, *config);
    emit_line(
        &game.line,
        game.start.board()?,
        &mut em,
        config.nag_policy,
        null_move_policy,
        cancel,
        0,
    )?;
    if let Some(result) = result {
        em.finish(result);
        let newline = config.line_ending.as_str().len();
        buf.truncate(buf.len() - newline);
    }
    out.write_all(&buf).map_err(|e| Error::Io(e.to_string()))
}

/// Write a single [`chessdb::record::Game`] to any [`Write`] sink using `pgnvault-core`'s
/// streaming `CanonicalMovetextEmitter` and checked `push_canonical_tag_bytes`.
///
/// Preserves before-move comments (`1. {before} e4`), after-move comments, initial
/// comments, `u16` NAGs (respecting `config.nag_policy`), analysis null moves (`--`),
/// nested variations, custom `SetUp`/`FEN`/`Variant`, and `u32` ratings.
/// Writes an additional configured line ending after the termination line, so successive
/// calls form a PGN collection with a blank line between records.
/// Rejects unrepresentable values (entity IDs, reserved tag collisions, `0`/`Undecodable` ratings,
/// `BothLost`, unrepresentable multiline closing-brace comments, illegal moves, empty variations) explicitly.
pub fn write_pgn_game<W: Write>(
    game: &Game,
    mut out: W,
    config: &CanonicalWriterConfig,
    null_move_policy: NullMovePolicy,
    cancel: &Cancel,
) -> Result<(), Error> {
    cancel.check()?;
    let h = &game.header;
    if h.mainline_plies as usize != game.line.moves.len() {
        return Err(Error::Invalid("header ply count mismatch".into()));
    }
    let (mut buf, start_board, res_str) = canonical_header(h, &game.start, config)?;
    let nl = config.line_ending.as_str().as_bytes();
    let mut em = CanonicalMovetextEmitter::new(&mut buf, *config);
    emit_line(
        &game.line,
        start_board,
        &mut em,
        config.nag_policy,
        null_move_policy,
        cancel,
        0,
    )?;
    em.finish(res_str);
    // A complete PGN game ends with a blank separator line. Readers such
    // as python-chess use blank lines to delimit games in a stream. Keep
    // this document-level contract here, not in downstream format drivers.
    buf.extend_from_slice(nl);

    cancel.check()?;
    out.write_all(&buf).map_err(|e| Error::Io(e.to_string()))
}

/// Write only a checked canonical PGN header and its blank separator, with no
/// synthetic moves, termination token or body. The header and start use the
/// same validation and representation as `write_pgn_game`. `mainline_plies`
/// cannot be checked without a body; callers must independently validate any
/// original movetext, including its start and result, before appending it.
/// Validation (and preflight cancellation) completes before writing to the sink.
pub fn write_pgn_header<W: Write>(
    header: &Header,
    start: &Start,
    mut out: W,
    config: &CanonicalWriterConfig,
    cancel: &Cancel,
) -> Result<(), Error> {
    cancel.check()?;
    let (buf, _, _) = canonical_header(header, start, config)?;
    cancel.check()?;
    out.write_all(&buf).map_err(|e| Error::Io(e.to_string()))
}

fn canonical_header(
    h: &Header,
    start: &Start,
    config: &CanonicalWriterConfig,
) -> Result<(Vec<u8>, Board, &'static str), Error> {
    let res_str = match h.result {
        Fact::Value(Score::WhiteWin) => "1-0",
        Fact::Value(Score::BlackWin) => "0-1",
        Fact::Value(Score::Draw) => "1/2-1/2",
        Fact::Value(Score::Unfinished) | Fact::Missing => "*",
        _ => {
            return Err(Error::Unsupported(
                "result not faithfully representable in PGN",
            ));
        }
    };

    let extra_tags = &h.tags;
    for (key, ent) in [
        ("White", &h.white),
        ("Black", &h.black),
        ("Event", &h.event),
        ("Site", &h.site),
    ] {
        if ent.id.is_some() {
            return Err(Error::Unsupported("entity ID in PGN"));
        }
        if extra_tags.contains_key(key) {
            return Err(Error::Invalid("reserved PGN tag collision".into()));
        }
    }
    for &key in RESERVED_INTERCHANGE_TAGS {
        if extra_tags.contains_key(key) {
            return Err(Error::Invalid("reserved PGN tag collision".into()));
        }
    }

    fn rating_str(r: Fact<u32>) -> Result<Option<String>, Error> {
        match r {
            Fact::Value(n) if n != 0 => Ok(Some(n.to_string())),
            Fact::Missing => Ok(None),
            _ => Err(Error::Unsupported(
                "rating not faithfully representable in PGN",
            )),
        }
    }

    if h.date.year > 9999
        || h.date.month.is_some_and(|m| !(1..=12).contains(&m))
        || h.date.day.is_some_and(|d| !(1..=31).contains(&d))
    {
        return Err(Error::Invalid("invalid PGN date component".into()));
    }
    let start_board = start.board()?;
    let date = if h.date.year_opt().is_some() || h.date.month.is_some() || h.date.day.is_some() {
        Some(format!(
            "{}.{}.{}",
            h.date
                .year_opt()
                .map_or_else(|| "????".into(), |y| format!("{y:04}")),
            h.date
                .month
                .map_or_else(|| "??".into(), |m| format!("{m:02}")),
            h.date
                .day
                .map_or_else(|| "??".into(), |d| format!("{d:02}")),
        ))
    } else {
        None
    };
    let white_elo = rating_str(h.white_elo)?;
    let black_elo = rating_str(h.black_elo)?;
    // Preserve the complete preflight order: names are checked before any
    // tag values, and all bytes remain local until the full header succeeds.
    for k in extra_tags.keys() {
        validate_canonical_tag_name(k).map_err(|e| Error::Invalid(e.to_string()))?;
    }
    let nl = config.line_ending.as_str().as_bytes();
    let mut buf = Vec::with_capacity(1024);
    let mut append = |k: &str, v: &str| {
        push_canonical_tag_bytes(&mut buf, k, v, nl).map_err(|e| Error::Invalid(e.to_string()))
    };
    for (k, v) in [
        ("Event", h.event.name.as_deref()),
        ("Site", h.site.name.as_deref()),
        ("Date", date.as_deref()),
        ("Round", h.round.as_deref()),
        ("White", h.white.name.as_deref()),
        ("Black", h.black.name.as_deref()),
        ("Result", Some(res_str)),
        ("ECO", h.eco.as_deref()),
        ("WhiteElo", white_elo.as_deref()),
        ("BlackElo", black_elo.as_deref()),
    ] {
        if let Some(val) = v {
            append(k, val)?;
        }
    }
    if *start != Start::Standard {
        append("SetUp", "1")?;
        append("FEN", &start_board.to_fen())?;
        if start_board.is_chess960() {
            append("Variant", "Chess960")?;
        }
    }
    for (k, v) in extra_tags {
        append(k, v)?;
    }
    buf.extend_from_slice(nl);

    Ok((buf, start_board, res_str))
}
