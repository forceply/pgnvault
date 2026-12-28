//! Fused semantic mainline & variation replay engine (`N05`, `N06`, profiles `P4`/`P5`).

use std::collections::HashMap;
use std::sync::OnceLock;

use gigachess::types::NO_EP;
use gigachess::{BOARD96_SIZE, Board, Board96Fields, Move, Variant};

use crate::lex::{BorrowedLexEvent, visit_record_normalized_with_optional_dialect};
use crate::policy::{
    AttachmentPoint, BudgetDimension, ByteSpan, CoverageLevel, CoverageReport, Diagnostic,
    DiagnosticKind, DuplicateTagPolicy, GameTermination, MoveIndicatorPolicy, NagPolicy,
    NullMovePolicy, ParseMode, RecordId, RecordStatus, ResourceBudget, SemanticLevel, SuffixPolicy,
    VariantMode,
};
use crate::publisher::PublisherDialect;
use crate::san::{
    SanError, resolve_san_and_play_fast_bytes_with_castling_notation,
    resolve_san_and_play_with_castling_notation, resolve_san_strict_and_play,
    resolve_san_strict_and_play_fast_bytes, validate_move_indicator,
};
use crate::scan::{OwnedTag, ParseOptions, scan_partition, select_tag_value};

/// Cached canonical `Board96` bytes for standard starting position (avoids redundant `to_board96()`).
#[inline]
pub fn startpos_board96() -> [u8; BOARD96_SIZE] {
    static CACHE: OnceLock<[u8; BOARD96_SIZE]> = OnceLock::new();
    *CACHE.get_or_init(|| {
        Board::startpos()
            .to_board96()
            .expect("standard startpos must encode to Board96")
    })
}

/// Resolved move paired with its canonical `moves2` word and post-move `Board96` snapshot.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct ResolvedPly {
    pub branch_id: u32,
    pub ply_index: u32,
    pub mv: Move,
    pub moves2_le: [u8; 2],
    pub board96_after: [u8; BOARD96_SIZE],
}

/// Annotation bound to a deterministic [`AttachmentPoint`] (`N06`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AttachedAnnotation {
    pub point: AttachmentPoint,
    pub ord: u32,
    pub kind: AnnotationPayload,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AnnotationPayload {
    Comment(String),
    Nag(u16),
}

/// A single replayed RAV branch (`branch_id >= 1`) (`N06`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VariationLine {
    pub branch_id: u32,
    pub parent_branch_id: u32,
    pub start_board96: [u8; BOARD96_SIZE],
    pub plies: Vec<ResolvedPly>,
    pub moves2_bytes: Vec<u8>,
    pub final_board96_canonical: [u8; BOARD96_SIZE],
}

/// Configuration for semantic PGN replay (`N05`, `N06`).
#[derive(Clone, Debug)]
pub struct ReplayConfig {
    pub semantic_level: SemanticLevel,
    pub suffix_policy: SuffixPolicy,
    pub variant_mode: VariantMode,
    pub null_move_policy: NullMovePolicy,
    pub move_indicator_policy: MoveIndicatorPolicy,
    pub parse_options: ParseOptions,
    /// When `true` (default), materializes a canonical 96-byte `Board96` snapshot after
    /// every ply into `ResolvedPly::board96_after`.
    /// When `false` (`ReplayConfig::compact()`), skips per-ply `Board96` materialization
    /// and per-ply Zobrist hashing, using `Board96` strictly at game/branch start and
    /// final canonical endpoints while still populating exact `moves2`, tags, variations,
    /// annotations, `start_board96`, `final_board96_canonical`, and `final_zobrist_canonical`.
    pub materialize_ply_board96: bool,
}

impl Default for ReplayConfig {
    fn default() -> Self {
        Self {
            semantic_level: SemanticLevel::ResolvedReplay,
            suffix_policy: SuffixPolicy::ValidatePresent,
            variant_mode: VariantMode::AutoFromTag,
            null_move_policy: NullMovePolicy::Reject,
            move_indicator_policy: MoveIndicatorPolicy::Ignore,
            parse_options: ParseOptions::default(),
            materialize_ply_board96: true,
        }
    }
}

impl ReplayConfig {
    /// Complete shared ForcePly interchange configuration: `u16` NAGs, analysis null
    /// moves (`--`), strict branch-local move-indicator validation, and auto Chess960.
    pub fn interchange() -> Self {
        let parse_options = ParseOptions {
            nag_policy: NagPolicy::ExtendedU16,
            ..ParseOptions::default()
        };
        Self {
            null_move_policy: NullMovePolicy::AllowAnalysis,
            move_indicator_policy: MoveIndicatorPolicy::StrictBranchLocal,
            parse_options,
            ..Self::default()
        }
    }
}

impl ReplayConfig {
    /// High-throughput replay configuration that computes `Board96` strictly where needed
    /// (start and final canonical positions of each game/branch) and stores compact 2-byte
    /// `moves2` per ply without materializing 96-byte intermediate snapshots.
    pub fn compact() -> Self {
        Self {
            materialize_ply_board96: false,
            ..Self::default()
        }
    }
}

/// Complete replayed record with mainline, variations, canonical `Board96`, `moves2`, and annotations.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReplayedRecord {
    pub id: RecordId,
    pub status: RecordStatus,
    pub coverage: CoverageLevel,
    pub termination: Option<GameTermination>,
    pub tags: Vec<OwnedTag>,
    pub start_board96: [u8; BOARD96_SIZE],
    pub mainline: Vec<ResolvedPly>,
    pub variations: Vec<VariationLine>,
    pub moves2_mainline: Vec<u8>,
    pub final_board96_canonical: [u8; BOARD96_SIZE],
    pub final_zobrist_canonical: u64,
    pub annotations: Vec<AttachedAnnotation>,
    pub diagnostics: Vec<Diagnostic>,
}

/// Normalize a `gigachess::Board` to legal-only en passant (`Erratum C4(d)`, `N05`).
#[inline]
pub fn normalize_legal_ep(board: &Board) -> Board {
    // Fast path: if no raw EP square is set, legal_en_passant() is guaranteed None.
    let Some(raw_ep) = board.en_passant() else {
        return *board;
    };
    let legal_ep = board
        .legal_en_passant()
        .map_or(NO_EP, |sq| sq.index() as u8);
    if legal_ep == raw_ep.index() as u8 {
        return *board;
    }

    let raw = board
        .to_board96()
        .expect("playable gigachess Board must encode to Board96");
    let mut roles = [0u64; 6];
    for (i, slot) in roles.iter_mut().enumerate() {
        *slot = u64::from_le_bytes(raw[i * 8..i * 8 + 8].try_into().unwrap());
    }
    let colors = [
        u64::from_le_bytes(raw[48..56].try_into().unwrap()),
        u64::from_le_bytes(raw[56..64].try_into().unwrap()),
    ];
    let kings = [raw[64], raw[65]];
    let castling_rooks = [raw[66], raw[67], raw[68], raw[69]];
    let fields = Board96Fields {
        roles,
        colors,
        kings,
        castling_rooks,
        turn: board.turn(),
        rights: board.castling_rights(),
        ep: legal_ep,
        halfmove: board.halfmove_clock(),
        fullmove: board.fullmove_number(),
        chess960: board.is_chess960(),
    };
    Board::from_board96_fields(fields).expect("legal-EP-normalized Board96Fields must be valid")
}

/// Encode a `Board` (including cache-free fast-replayed boards) into canonical
/// legal-EP-normalized `Board96` bytes (`N05`, `Erratum C4(d)`).
#[inline]
pub fn canonical_board96_refresh(board: &Board) -> ([u8; BOARD96_SIZE], u64) {
    let mut b = *board;
    let _ = b.refresh_caches();
    let norm = normalize_legal_ep(&b);
    let b96 = norm
        .to_board96()
        .expect("refreshed playable Board must encode to Board96");
    let z = norm.zobrist();
    (b96, z)
}

/// Encode a `Board` into canonical legal-EP-normalized `Board96` bytes (`N05`, `Erratum C4(d)`).
#[inline]
pub fn canonical_board96(board: &Board) -> [u8; BOARD96_SIZE] {
    if board.en_passant().is_none() {
        return board
            .to_board96()
            .expect("playable Board must encode to Board96");
    }
    normalize_legal_ep(board)
        .to_board96()
        .expect("normalized Board must encode to Board96")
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

fn resolve_starting_board(
    tags: &[OwnedTag],
    record_id: RecordId,
    config: &ReplayConfig,
    diagnostics: &mut Vec<Diagnostic>,
) -> Result<(Board, bool), ()> {
    let policy = config.parse_options.duplicate_tag_policy;
    let fen_tag = match select_tag_value(tags, "FEN", policy) {
        Ok(v) => v,
        Err(kind) => {
            diagnostics.push(Diagnostic {
                record_id: Some(record_id),
                span: ByteSpan::new(0, 0),
                kind,
                detail: "duplicate FEN tag under ErrorOnDuplicate".into(),
            });
            return Err(());
        }
    };
    let setup_tag = match select_tag_value(tags, "SetUp", policy) {
        Ok(v) => v,
        Err(kind) => {
            diagnostics.push(Diagnostic {
                record_id: Some(record_id),
                span: ByteSpan::new(0, 0),
                kind,
                detail: "duplicate SetUp tag under ErrorOnDuplicate".into(),
            });
            return Err(());
        }
    };

    let variant = detect_variant(tags, config.variant_mode, policy);
    let mut had_error = false;

    match (setup_tag, fen_tag) {
        (Some("1"), Some(fen)) => match gigachess::fen::parse_fen_with_variant(fen, variant) {
            Ok(b) => Ok((b, had_error)),
            Err(_) => {
                diagnostics.push(Diagnostic {
                    record_id: Some(record_id),
                    span: ByteSpan::new(0, 0),
                    kind: DiagnosticKind::InvalidFen,
                    detail: format!("invalid FEN `{fen}`"),
                });
                Err(())
            }
        },
        (Some("1"), None) => {
            diagnostics.push(Diagnostic {
                record_id: Some(record_id),
                span: ByteSpan::new(0, 0),
                kind: DiagnosticKind::InvalidFen,
                detail: "[SetUp \"1\"] present without [FEN] tag".into(),
            });
            Err(())
        }
        (None | Some("0"), Some(fen)) => {
            diagnostics.push(Diagnostic {
                record_id: Some(record_id),
                span: ByteSpan::new(0, 0),
                kind: DiagnosticKind::FenWithoutSetUp,
                detail: "[FEN] tag requires [SetUp \"1\"] per Edwards 1994 §9.7".into(),
            });
            if config.parse_options.parse_mode == ParseMode::Strict {
                return Err(());
            }
            had_error = true;
            match gigachess::fen::parse_fen_with_variant(fen, variant) {
                Ok(b) => Ok((b, had_error)),
                Err(_) => {
                    diagnostics.push(Diagnostic {
                        record_id: Some(record_id),
                        span: ByteSpan::new(0, 0),
                        kind: DiagnosticKind::InvalidFen,
                        detail: format!("invalid FEN `{fen}`"),
                    });
                    Err(())
                }
            }
        }
        (Some(other), Some(fen)) => {
            diagnostics.push(Diagnostic {
                record_id: Some(record_id),
                span: ByteSpan::new(0, 0),
                kind: DiagnosticKind::FenWithoutSetUp,
                detail: format!("unexpected [SetUp \"{other}\"] with [FEN]"),
            });
            if config.parse_options.parse_mode == ParseMode::Strict {
                return Err(());
            }
            had_error = true;
            match gigachess::fen::parse_fen_with_variant(fen, variant) {
                Ok(b) => Ok((b, had_error)),
                Err(_) => {
                    diagnostics.push(Diagnostic {
                        record_id: Some(record_id),
                        span: ByteSpan::new(0, 0),
                        kind: DiagnosticKind::InvalidFen,
                        detail: format!("invalid FEN `{fen}`"),
                    });
                    Err(())
                }
            }
        }
        (_, None) => Ok((Board::startpos(), false)),
    }
}

#[inline]
fn resolve_starting_board_fast(
    tags: &[OwnedTag],
    record_id: RecordId,
    config: &ReplayConfig,
    diagnostics: &mut Vec<Diagnostic>,
) -> Result<(Board, [u8; BOARD96_SIZE], bool), ()> {
    let mut has_fen_or_setup = false;
    for t in tags {
        if t.name == "FEN" || t.name == "SetUp" {
            has_fen_or_setup = true;
            break;
        }
    }
    if !has_fen_or_setup {
        return Ok((Board::startpos(), startpos_board96(), false));
    }
    let (b, had_err) = resolve_starting_board(tags, record_id, config, diagnostics)?;
    let b96 = canonical_board96(&b);
    Ok((b, b96, had_err))
}

struct BranchFrame {
    branch_id: u32,
    parent_branch_id: u32,
    start_board96: [u8; BOARD96_SIZE],
    board: Board,
    pre_last_move_board: Board,
    plies: Vec<ResolvedPly>,
    moves2_bytes: Vec<u8>,
    attach: AttachmentPoint,
    pending_move_indicator: bool,
    pending_before_comments: Vec<String>,
}

#[inline]
fn san_err_to_diag(err: SanError) -> DiagnosticKind {
    match err {
        SanError::Malformed => DiagnosticKind::SanMalformed,
        SanError::Illegal => DiagnosticKind::SanIllegal,
        SanError::Ambiguous => DiagnosticKind::SanAmbiguous,
        SanError::InvalidSuffix { .. } => DiagnosticKind::SanInvalidSuffix,
    }
}

/// Replay a single PGN record slice directly from bytes into canonical `moves2`, `Board96`,
/// variations, and annotations without intermediate `LexEvent` or per-SAN `String` allocations (`P4`/`P5`).
pub fn replay_record(
    record_bytes: &[u8],
    base_offset: u64,
    record_id: RecordId,
    initial_status: RecordStatus,
    config: &ReplayConfig,
) -> Result<ReplayedRecord, Vec<Diagnostic>> {
    replay_record_optional(
        record_bytes,
        base_offset,
        record_id,
        initial_status,
        config,
        None,
        None,
    )
}
/// Replay a record using explicit publisher annotation admission.
pub fn replay_record_with_dialect(
    record_bytes: &[u8],
    base_offset: u64,
    record_id: RecordId,
    initial_status: RecordStatus,
    config: &ReplayConfig,
    dialect: &PublisherDialect,
) -> Result<ReplayedRecord, Vec<Diagnostic>> {
    replay_record_optional(
        record_bytes,
        base_offset,
        record_id,
        initial_status,
        config,
        Some(dialect),
        None,
    )
}
/// Replay a bare fragment using the existing lexical/SAN policies, without
/// opting in to publisher annotations. Offsets remain relative to input bytes.
pub fn replay_movetext(
    movetext: &[u8],
    start: &Board,
    config: &ReplayConfig,
) -> Result<ReplayedRecord, Vec<Diagnostic>> {
    replay_record_optional(
        movetext,
        0,
        RecordId(0),
        RecordStatus::Incomplete,
        config,
        None,
        Some(*start),
    )
}
/// Replay a bare movetext fragment with a caller-provided validated starting board.
/// The original byte offsets are unchanged, tags are forbidden, and an absent result is allowed.
pub fn replay_movetext_with_dialect(
    movetext: &[u8],
    start: &Board,
    config: &ReplayConfig,
    dialect: &PublisherDialect,
) -> Result<ReplayedRecord, Vec<Diagnostic>> {
    replay_record_optional(
        movetext,
        0,
        RecordId(0),
        RecordStatus::Incomplete,
        config,
        Some(dialect),
        Some(*start),
    )
}
fn replay_record_optional(
    record_bytes: &[u8],
    base_offset: u64,
    record_id: RecordId,
    initial_status: RecordStatus,
    config: &ReplayConfig,
    dialect: Option<&PublisherDialect>,
    start_override: Option<Board>,
) -> Result<ReplayedRecord, Vec<Diagnostic>> {
    if config.parse_options.parse_mode == ParseMode::Strict
        && config.null_move_policy == NullMovePolicy::Reject
    {
        replay_record_impl::<true>(
            record_bytes,
            base_offset,
            record_id,
            initial_status,
            config,
            dialect,
            start_override,
        )
    } else {
        replay_record_impl::<false>(
            record_bytes,
            base_offset,
            record_id,
            initial_status,
            config,
            dialect,
            start_override,
        )
    }
}
fn replay_record_impl<const DEFAULT_SAN: bool>(
    record_bytes: &[u8],
    base_offset: u64,
    record_id: RecordId,
    initial_status: RecordStatus,
    config: &ReplayConfig,
    dialect: Option<&PublisherDialect>,
    start_override: Option<Board>,
) -> Result<ReplayedRecord, Vec<Diagnostic>> {
    let mut diagnostics = Vec::new();
    let mut tags = Vec::new();
    let mut stack: Vec<BranchFrame> = Vec::new();
    let mut start_b96 = [0u8; BOARD96_SIZE];
    let mut initialized = false;
    let mut had_error = false;
    let mut next_branch_id = 1u32;
    let mut finished_variations: Vec<VariationLine> = Vec::new();
    let mut annotations: Vec<AttachedAnnotation> = Vec::new();
    let mut ord_by_point: Option<HashMap<AttachmentPoint, u32>> = None;
    let mut termination: Option<GameTermination> = None;

    let effective_suffix_policy = match config.semantic_level {
        SemanticLevel::LegalResolve => SuffixPolicy::Ignore,
        _ => config.suffix_policy,
    };
    let resolve_variations = !matches!(config.semantic_level, SemanticLevel::LexicalOnly);
    let skip_semantics = matches!(config.semantic_level, SemanticLevel::LexicalOnly);
    let materialize_ply_b96 = config.materialize_ply_board96;

    let ensure_init = |initialized: &mut bool,
                       tags: &[OwnedTag],
                       stack: &mut Vec<BranchFrame>,
                       start_b96: &mut [u8; BOARD96_SIZE],
                       had_error: &mut bool,
                       diags: &mut Vec<Diagnostic>|
     -> Result<(), ()> {
        if *initialized {
            return Ok(());
        }
        let (start_board, b96, fen_err) = if let Some(board) = start_override {
            (board, canonical_board96(&board), false)
        } else {
            resolve_starting_board_fast(tags, record_id, config, diags)?
        };
        *had_error |= fen_err;
        *start_b96 = b96;
        stack.push(BranchFrame {
            branch_id: 0,
            parent_branch_id: 0,
            start_board96: b96,
            board: start_board,
            pre_last_move_board: start_board,
            plies: if materialize_ply_b96 {
                Vec::with_capacity(32)
            } else {
                Vec::new()
            },
            moves2_bytes: Vec::with_capacity(128),
            attach: AttachmentPoint::BeforeFirstMove,
            pending_move_indicator: false,
            pending_before_comments: Vec::new(),
        });
        *initialized = true;
        Ok(())
    };

    let visit_res = visit_record_normalized_with_optional_dialect(
        record_bytes,
        base_offset,
        Some(record_id),
        &config.parse_options,
        dialect,
        &mut diagnostics,
        |ev, diags| -> Result<(), ()> {
            match ev {
                BorrowedLexEvent::Tag { name, value, span } => {
                    if start_override.is_some() {
                        diags.push(Diagnostic {
                            record_id: Some(record_id),
                            span,
                            kind: DiagnosticKind::MalformedTag,
                            detail: "tags are not allowed in a bare movetext fragment".into(),
                        });
                        return Err(());
                    }
                    tags.push(OwnedTag {
                        name: name.into_owned(),
                        value: value.into_owned(),
                        span,
                    });
                }
                BorrowedLexEvent::MoveNumber { text, span } => {
                    ensure_init(
                        &mut initialized,
                        &tags,
                        &mut stack,
                        &mut start_b96,
                        &mut had_error,
                        diags,
                    )?;
                    let frame = stack.last_mut().unwrap();
                    if config.move_indicator_policy == MoveIndicatorPolicy::StrictBranchLocal {
                        if frame.pending_move_indicator {
                            diags.push(Diagnostic {
                                record_id: Some(record_id),
                                span,
                                kind: DiagnosticKind::InvalidMoveIndicator,
                                detail: format!("duplicate PGN move indicator `{text}`"),
                            });
                            if config.parse_options.parse_mode == ParseMode::Strict {
                                return Err(());
                            }
                            had_error = true;
                        } else if let Err(detail) =
                            validate_move_indicator(text.as_bytes(), &frame.board)
                        {
                            diags.push(Diagnostic {
                                record_id: Some(record_id),
                                span,
                                kind: DiagnosticKind::InvalidMoveIndicator,
                                detail,
                            });
                            if config.parse_options.parse_mode == ParseMode::Strict {
                                return Err(());
                            }
                            had_error = true;
                        }
                    }
                    frame.pending_move_indicator = true;
                }
                BorrowedLexEvent::San { text, span } => {
                    ensure_init(
                        &mut initialized,
                        &tags,
                        &mut stack,
                        &mut start_b96,
                        &mut had_error,
                        diags,
                    )?;
                    if skip_semantics {
                        if let Some(frame) = stack.last_mut() {
                            frame.pending_move_indicator = false;
                            frame.pending_before_comments.clear();
                        }
                        return Ok(());
                    }
                    let frame = stack.last_mut().unwrap();
                    let pre = frame.board;
                    let resolved_res = if DEFAULT_SAN {
                        if materialize_ply_b96 {
                            resolve_san_strict_and_play(
                                &mut frame.board,
                                &text,
                                effective_suffix_policy,
                            )
                        } else {
                            resolve_san_strict_and_play_fast_bytes(
                                &mut frame.board,
                                text.as_bytes(),
                                effective_suffix_policy,
                            )
                        }
                    } else if materialize_ply_b96 {
                        resolve_san_and_play_with_castling_notation(
                            &mut frame.board,
                            &text,
                            effective_suffix_policy,
                            config.null_move_policy,
                            config.parse_options.parse_mode.into(),
                        )
                    } else {
                        resolve_san_and_play_fast_bytes_with_castling_notation(
                            &mut frame.board,
                            text.as_bytes(),
                            effective_suffix_policy,
                            config.null_move_policy,
                            config.parse_options.parse_mode.into(),
                        )
                    };
                    match resolved_res {
                        Ok(resolved) => {
                            frame.pre_last_move_board = pre;
                            let ply_index = (frame.moves2_bytes.len() as u32 / 2) + 1;
                            let le = resolved.mv.word().to_le_bytes();
                            frame.moves2_bytes.extend_from_slice(&le);
                            if materialize_ply_b96 {
                                let b96 = canonical_board96(&frame.board);
                                frame.plies.push(ResolvedPly {
                                    branch_id: frame.branch_id,
                                    ply_index,
                                    mv: resolved.mv,
                                    moves2_le: le,
                                    board96_after: b96,
                                });
                            }
                            if !frame.pending_before_comments.is_empty() {
                                let bpt = AttachmentPoint::BeforeMove {
                                    ply: ply_index,
                                    branch_id: frame.branch_id,
                                };
                                let map = ord_by_point.get_or_insert_with(HashMap::new);
                                let ord = map.entry(bpt).or_insert(0);
                                for comment in frame.pending_before_comments.drain(..) {
                                    annotations.push(AttachedAnnotation {
                                        point: bpt,
                                        ord: *ord,
                                        kind: AnnotationPayload::Comment(comment),
                                    });
                                    *ord += 1;
                                }
                            }
                            frame.pending_move_indicator = false;
                            frame.attach = AttachmentPoint::AfterMove {
                                ply: ply_index,
                                branch_id: frame.branch_id,
                            };
                        }
                        Err(err) => {
                            diags.push(Diagnostic {
                                record_id: Some(record_id),
                                span,
                                kind: san_err_to_diag(err),
                                detail: format!("SAN `{text}` failed: {err:?}"),
                            });
                            if config.parse_options.parse_mode == ParseMode::Strict {
                                return Err(());
                            }
                            had_error = true;
                        }
                    }
                }
                BorrowedLexEvent::RavStart { span } => {
                    ensure_init(
                        &mut initialized,
                        &tags,
                        &mut stack,
                        &mut start_b96,
                        &mut had_error,
                        diags,
                    )?;
                    if stack.len() > config.parse_options.budget.max_rav_depth {
                        diags.push(Diagnostic {
                            record_id: Some(record_id),
                            span,
                            kind: DiagnosticKind::BudgetExceeded(BudgetDimension::RavDepth),
                            detail: "RAV depth exceeds max_rav_depth".into(),
                        });
                        return Err(());
                    }
                    let parent = stack.last().unwrap();
                    if config.move_indicator_policy == MoveIndicatorPolicy::StrictBranchLocal
                        && (parent.pending_move_indicator || parent.moves2_bytes.is_empty())
                    {
                        diags.push(Diagnostic {
                            record_id: Some(record_id),
                            span,
                            kind: DiagnosticKind::InvalidMoveIndicator,
                            detail: "variation cannot appear before a move or after a dangling move indicator".into(),
                        });
                        if config.parse_options.parse_mode == ParseMode::Strict {
                            return Err(());
                        }
                        had_error = true;
                    }
                    let fork_board = parent.pre_last_move_board;
                    let parent_id = parent.branch_id;
                    let branch_id = next_branch_id;
                    next_branch_id += 1;
                    if resolve_variations {
                        let fork_b96 = if materialize_ply_b96 {
                            canonical_board96(&fork_board)
                        } else {
                            canonical_board96_refresh(&fork_board).0
                        };
                        stack.push(BranchFrame {
                            branch_id,
                            parent_branch_id: parent_id,
                            start_board96: fork_b96,
                            board: fork_board,
                            pre_last_move_board: fork_board,
                            plies: Vec::new(),
                            moves2_bytes: Vec::new(),
                            attach: AttachmentPoint::BeforeFirstMove,
                            pending_move_indicator: false,
                            pending_before_comments: Vec::new(),
                        });
                    }
                }
                BorrowedLexEvent::RavEnd { span } => {
                    ensure_init(
                        &mut initialized,
                        &tags,
                        &mut stack,
                        &mut start_b96,
                        &mut had_error,
                        diags,
                    )?;
                    if stack.len() <= 1 {
                        diags.push(Diagnostic {
                            record_id: Some(record_id),
                            span,
                            kind: DiagnosticKind::UnexpectedVariationClose,
                            detail: "unexpected ')' in replay".into(),
                        });
                        if config.parse_options.parse_mode == ParseMode::Strict {
                            return Err(());
                        }
                        had_error = true;
                    } else {
                        let closed = stack.pop().unwrap();
                        if config.move_indicator_policy == MoveIndicatorPolicy::StrictBranchLocal
                            && (closed.pending_move_indicator
                                || !closed.pending_before_comments.is_empty())
                        {
                            diags.push(Diagnostic {
                                record_id: Some(record_id),
                                span,
                                kind: DiagnosticKind::InvalidMoveIndicator,
                                detail: "dangling move indicator before end of variation".into(),
                            });
                            if config.parse_options.parse_mode == ParseMode::Strict {
                                return Err(());
                            }
                            had_error = true;
                        }
                        let closed_id = closed.branch_id;
                        let final_b96 = if materialize_ply_b96 {
                            canonical_board96(&closed.board)
                        } else {
                            canonical_board96_refresh(&closed.board).0
                        };
                        finished_variations.push(VariationLine {
                            branch_id: closed.branch_id,
                            parent_branch_id: closed.parent_branch_id,
                            start_board96: closed.start_board96,
                            plies: closed.plies,
                            moves2_bytes: closed.moves2_bytes,
                            final_board96_canonical: final_b96,
                        });
                        stack.last_mut().unwrap().attach = AttachmentPoint::AfterBranch {
                            branch_id: closed_id,
                        };
                    }
                }
                BorrowedLexEvent::Comment { text, .. } => {
                    if initialized && stack.last().unwrap().pending_move_indicator {
                        stack
                            .last_mut()
                            .unwrap()
                            .pending_before_comments
                            .push(text.into_owned());
                    } else {
                        let pt = if initialized {
                            stack.last().unwrap().attach
                        } else {
                            AttachmentPoint::BeforeFirstMove
                        };
                        let map = ord_by_point.get_or_insert_with(HashMap::new);
                        let ord = map.entry(pt).or_insert(0);
                        annotations.push(AttachedAnnotation {
                            point: pt,
                            ord: *ord,
                            kind: AnnotationPayload::Comment(text.into_owned()),
                        });
                        *ord += 1;
                    }
                }
                BorrowedLexEvent::Nag { code, span, raw } => {
                    ensure_init(
                        &mut initialized,
                        &tags,
                        &mut stack,
                        &mut start_b96,
                        &mut had_error,
                        diags,
                    )?;
                    if dialect.is_some_and(|d| d.classify(raw.as_bytes()).is_some())
                        && (stack.last().unwrap().moves2_bytes.is_empty()
                            || stack.last().unwrap().pending_move_indicator)
                    {
                        diags.push(Diagnostic {
                            record_id: Some(record_id),
                            span,
                            kind: DiagnosticKind::InvalidMoveIndicator,
                            detail: "publisher numeric annotation has no preceding move".into(),
                        });
                        return Err(());
                    }
                    if config.move_indicator_policy == MoveIndicatorPolicy::StrictBranchLocal
                        && stack.last().unwrap().pending_move_indicator
                    {
                        diags.push(Diagnostic {
                            record_id: Some(record_id),
                            span,
                            kind: DiagnosticKind::InvalidMoveIndicator,
                            detail: "NAG cannot appear after a move indicator before a move".into(),
                        });
                        if config.parse_options.parse_mode == ParseMode::Strict {
                            return Err(());
                        }
                        had_error = true;
                    }
                    let pt = stack.last().unwrap().attach;
                    let map = ord_by_point.get_or_insert_with(HashMap::new);
                    let ord = map.entry(pt).or_insert(0);
                    annotations.push(AttachedAnnotation {
                        point: pt,
                        ord: *ord,
                        kind: AnnotationPayload::Nag(code),
                    });
                    *ord += 1;
                }
                BorrowedLexEvent::Result { marker, span } => {
                    // Bare fragments are exactly one game. Check the tail once
                    // at its terminal marker, not on the ordinary SAN hot path.
                    if start_override.is_some() {
                        let tail = (span.end - base_offset) as usize;
                        if let Some(extra) = record_bytes[tail..]
                            .iter()
                            .position(|&b| !crate::scan::is_pgn_ws(b))
                        {
                            diags.push(Diagnostic {
                                record_id: Some(record_id),
                                span: ByteSpan::new(
                                    span.end + extra as u64,
                                    base_offset + record_bytes.len() as u64,
                                ),
                                kind: DiagnosticKind::UnexpectedDelimiter,
                                detail: "unexpected content after bare movetext result".into(),
                            });
                            return Err(());
                        }
                    }
                    if initialized
                        && config.move_indicator_policy == MoveIndicatorPolicy::StrictBranchLocal
                    {
                        let frame = stack.last().unwrap();
                        if frame.pending_move_indicator || !frame.pending_before_comments.is_empty()
                        {
                            diags.push(Diagnostic {
                                record_id: Some(record_id),
                                span,
                                kind: DiagnosticKind::InvalidMoveIndicator,
                                detail: "dangling move indicator before game termination".into(),
                            });
                            if config.parse_options.parse_mode == ParseMode::Strict {
                                return Err(());
                            }
                            had_error = true;
                        }
                    }
                    termination = Some(marker);
                }
            }
            Ok(())
        },
    );

    match visit_res {
        Ok(lex_err) => had_error |= lex_err,
        Err(_) => return Err(diagnostics),
    }

    if ensure_init(
        &mut initialized,
        &tags,
        &mut stack,
        &mut start_b96,
        &mut had_error,
        &mut diagnostics,
    )
    .is_err()
    {
        return Err(diagnostics);
    }

    while stack.len() > 1 {
        let closed = stack.pop().unwrap();
        let final_b96 = if materialize_ply_b96 {
            canonical_board96(&closed.board)
        } else {
            canonical_board96_refresh(&closed.board).0
        };
        finished_variations.push(VariationLine {
            branch_id: closed.branch_id,
            parent_branch_id: closed.parent_branch_id,
            start_board96: closed.start_board96,
            plies: closed.plies,
            moves2_bytes: closed.moves2_bytes,
            final_board96_canonical: final_b96,
        });
    }

    if finished_variations.len() > 1 {
        finished_variations.sort_by_key(|v| v.branch_id);
    }

    let main_frame = stack.pop().unwrap();
    let (final_b96, final_zobrist) = if materialize_ply_b96 {
        let final_norm = normalize_legal_ep(&main_frame.board);
        let b96 = final_norm
            .to_board96()
            .expect("final board must encode to Board96");
        (b96, final_norm.zobrist())
    } else {
        canonical_board96_refresh(&main_frame.board)
    };

    let status = if had_error {
        RecordStatus::RecoveredWithErrors(termination)
    } else if start_override.is_some() {
        termination.map_or(RecordStatus::Incomplete, RecordStatus::Terminated)
    } else {
        initial_status
    };
    let coverage = if skip_semantics {
        CoverageLevel::Lexical
    } else if finished_variations.is_empty() {
        CoverageLevel::MainlineLegal
    } else {
        CoverageLevel::FullTreeLegal
    };

    Ok(ReplayedRecord {
        id: record_id,
        status,
        coverage,
        termination,
        tags,
        start_board96: start_b96,
        mainline: main_frame.plies,
        variations: finished_variations,
        moves2_mainline: main_frame.moves2_bytes,
        final_board96_canonical: final_b96,
        final_zobrist_canonical: final_zobrist,
        annotations,
        diagnostics,
    })
}

/// Replay all records in a PGN byte slice (`P4`/`P5`).
pub fn replay_pgn(input: &[u8], config: &ReplayConfig) -> (Vec<ReplayedRecord>, CoverageReport) {
    replay_pgn_optional(input, config, None)
}
/// Replay all records with explicit publisher annotation admission.
pub fn replay_pgn_with_dialect(
    input: &[u8],
    config: &ReplayConfig,
    dialect: &PublisherDialect,
) -> (Vec<ReplayedRecord>, CoverageReport) {
    replay_pgn_optional(input, config, Some(dialect))
}
fn replay_pgn_optional(
    input: &[u8],
    config: &ReplayConfig,
    dialect: Option<&PublisherDialect>,
) -> (Vec<ReplayedRecord>, CoverageReport) {
    let (partition, mut report) = scan_partition(input, &config.parse_options);
    let mut records = Vec::with_capacity(partition.records.len());

    for span in &partition.records {
        let slice = &input[span.trimmed_range.start as usize..span.trimmed_range.end as usize];
        match replay_record_optional(
            slice,
            span.trimmed_range.start,
            span.id,
            span.status,
            config,
            dialect,
            None,
        ) {
            Ok(rec) => {
                report.diagnostics.extend(rec.diagnostics.iter().cloned());
                records.push(rec);
            }
            Err(diags) => {
                report.diagnostics.extend(diags);
                report.error_records += 1;
                if config.parse_options.parse_mode == ParseMode::Strict {
                    break;
                }
            }
        }
    }

    let _ = ResourceBudget::default();
    (records, report)
}
