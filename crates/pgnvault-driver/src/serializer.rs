//! Complete lossless PGN serializer and record validator for `pgnvault-driver`.
//!
//! Serializes any supported `chessdb::record::records::PlayableRecord` (headers,
//! supplemental tags, `SetUp`/`FEN`/`Variant`, mainline moves, arbitrarily nested
//! variations, initial and post-move comments, NAGs, and termination marker) using
//! `gigachess =0.6.0` canonical SAN and `CanonicalWriterConfig` formatting.
//!
//! Unrepresentable content (illegal moves, invalid FEN, NUL/CR/LF in tags, `}` or NUL
//! in brace comments, NAG > 255, ambiguous before-move comment placement, or non-PGN
//! `RecordAttributes`) is rejected explicitly with a typed `Error`; nothing is silently
//! dropped or degraded.

use chessdb::GameId;
use chessdb::metadata::{Fact, Score};
use chessdb::record::records::{PlayableRecord, RecordAttributes, RecordKind};
use chessdb::record::{Error, Game, Line, Start};
use gigachess::{Board, Move};
use pgnvault_core::native_writer::{CanonicalMovetextEmitter, push_canonical_tag_bytes};
use pgnvault_core::policy::{
    ByteSpan, CoverageLevel, DiagnosticKind, GameTermination, NagPolicy, NullMovePolicy, RecordId,
    RecordStatus, ResourceBudget,
};
use pgnvault_core::replay::ReplayConfig;
use pgnvault_core::scan::{RecordSpan, scan_partition};
use pgnvault_core::writer::{CanonicalWriterConfig, STR_TAG_ORDER};

use crate::record_map::{
    FlatAnnotationKind, IndexedPgnRecord, PgnCoverage, build_indexed_record,
    flatten_line_variations,
};

/// Internal tag used ONLY when persisting `RecordKind::Analysis` records in PGN so
/// reopening restores `RecordKind::Analysis` without loss. Ordinary `RecordKind::Game`
/// records emit pure standard PGN with zero custom tags.
pub(crate) const RECORD_KIND_TAG: &str = "PgnVaultRecordKind";

const MANAGED_TAGS: &[&str] = &[
    "Event",
    "Site",
    "Date",
    "Round",
    "White",
    "Black",
    "Result",
    "WhiteElo",
    "BlackElo",
    "ECO",
    "Annotator",
    "Source",
    "FEN",
    "SetUp",
    RECORD_KIND_TAG,
];

fn validate_tag_name(name: &str) -> Result<(), Error> {
    let bytes = name.as_bytes();
    if bytes.is_empty() || !bytes[0].is_ascii_alphanumeric() {
        return Err(Error::Invalid(format!(
            "invalid PGN tag name `{name}`: must start with ASCII alphanumeric"
        )));
    }
    if !bytes
        .iter()
        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'+' | b'#' | b'=' | b':' | b'-'))
    {
        return Err(Error::Invalid(format!(
            "invalid PGN tag name `{name}`: contains illegal symbol character"
        )));
    }
    Ok(())
}

pub(crate) fn escape_pgn_tag_value(val: &str) -> Result<String, Error> {
    if val.bytes().any(|b| b == 0 || b == b'\n' || b == b'\r') {
        return Err(Error::Invalid(
            "PGN tag value contains NUL or line break characters".into(),
        ));
    }
    let mut out = String::with_capacity(val.len());
    for ch in val.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            c => out.push(c),
        }
    }
    Ok(out)
}

fn validate_comment_text(text: &str) -> Result<String, Error> {
    if text.bytes().any(|b| b == 0) {
        return Err(Error::Invalid("PGN comment contains NUL byte".into()));
    }
    if text.contains('}') {
        return Err(Error::Invalid(
            "PGN brace comment contains unrepresentable `}` delimiter".into(),
        ));
    }
    if text.contains("\r\n") {
        return Err(Error::Invalid(
            "PGN brace comment contains CRLF which normalizes to LF on reopen; normalize to LF before committing".into(),
        ));
    }
    Ok(text.to_owned())
}

fn validate_attributes_representable(game: &Game, attrs: &RecordAttributes) -> Result<(), Error> {
    attrs.validate_playable(game)?;

    if attrs
        .names
        .iter()
        .any(|np| np.first.is_some() || np.last.is_some())
    {
        return Err(Error::Unsupported(
            "structured player name parts cannot be losslessly represented in PGN",
        ));
    }
    if attrs.author.is_some() {
        return Err(Error::Unsupported(
            "structured author name parts cannot be losslessly represented in PGN",
        ));
    }
    if attrs.subround.is_some() {
        return Err(Error::Unsupported(
            "numeric subround attribute cannot be losslessly represented in PGN",
        ));
    }
    if attrs.round.is_some() {
        return Err(Error::Unsupported(
            "structured numeric round attribute cannot be losslessly round-tripped in PGN; store round in header.round",
        ));
    }
    match attrs.eco {
        Fact::Missing => {}
        Fact::Value(_) => {
            return Err(Error::Unsupported(
                "structured ECO attribute cannot be losslessly round-tripped in PGN; store ECO in header.eco",
            ));
        }
        Fact::Undecodable | Fact::Unsupported => {
            return Err(Error::Invalid(
                "undecodable or unsupported ECO fact cannot be serialized to PGN".into(),
            ));
        }
    }
    if attrs.time_controls != Fact::Missing {
        return Err(Error::Unsupported(
            "structured time_controls attribute cannot be losslessly represented in PGN",
        ));
    }
    if attrs.provenance.is_some() {
        return Err(Error::Unsupported(
            "source provenance attribute cannot be losslessly represented in PGN",
        ));
    }
    if attrs.additional.is_some() {
        return Err(Error::Unsupported(
            "additional non-PGN metadata cannot be losslessly represented in PGN",
        ));
    }
    Ok(())
}

fn validate_line_recursive(
    line: &Line,
    mut board: Board,
    rav_depth: usize,
    total_moves: &mut usize,
    budget: &ResourceBudget,
    nag_policy: NagPolicy,
    null_move_policy: NullMovePolicy,
) -> Result<(), Error> {
    if rav_depth > budget.max_rav_depth {
        return Err(Error::ResourceLimit);
    }
    for c in &line.initial_comments {
        let _ = validate_comment_text(c)?;
        if c.len() > budget.max_comment_bytes || c.len() > budget.max_working_memory_bytes {
            return Err(Error::ResourceLimit);
        }
    }
    for (idx, node) in line.moves.iter().enumerate() {
        for c in &node.annotation.before {
            let _ = validate_comment_text(c)?;
            if c.len() > budget.max_comment_bytes || c.len() > budget.max_working_memory_bytes {
                return Err(Error::ResourceLimit);
            }
        }
        *total_moves = total_moves.saturating_add(1);
        if *total_moves > budget.max_moves_per_record {
            return Err(Error::ResourceLimit);
        }
        for c in &node.annotation.after {
            let _ = validate_comment_text(c)?;
            if c.len() > budget.max_comment_bytes || c.len() > budget.max_working_memory_bytes {
                return Err(Error::ResourceLimit);
            }
        }
        for &nag in &node.annotation.nags {
            if nag_policy == NagPolicy::StandardU8 && nag > u16::from(u8::MAX) {
                return Err(Error::Invalid(format!(
                    "NAG code ${nag} exceeds PGN Edwards 1994 range 0..=255"
                )));
            }
        }
        let pre_board = board;
        let mv = Move::from_word(node.word);
        if mv.is_null() && null_move_policy == NullMovePolicy::Reject {
            return Err(Error::Unsupported(
                "null move (--) requires NullMovePolicy::AllowAnalysis",
            ));
        }
        if !board.is_legal(mv) || gigachess::san::move_to_san(&board, mv).is_none() {
            return Err(Error::Invalid(format!(
                "illegal or unencodable move word 0x{:04x} at ply {}",
                node.word,
                idx + 1
            )));
        }
        board.play(mv).map_err(|e| {
            Error::Invalid(format!(
                "illegal move word 0x{:04x} at ply {}: {e:?}",
                node.word,
                idx + 1
            ))
        })?;
        for alt in &node.alternatives {
            validate_line_recursive(
                alt,
                pre_board,
                rav_depth + 1,
                total_moves,
                budget,
                nag_policy,
                null_move_policy,
            )?;
        }
    }
    Ok(())
}

fn emit_line_streaming(
    line: &Line,
    mut board: Board,
    emitter: &mut CanonicalMovetextEmitter<'_>,
    nag_policy: NagPolicy,
) -> Result<(), Error> {
    for c in &line.initial_comments {
        emitter
            .push_comment(c)
            .map_err(|e| Error::Invalid(e.to_string()))?;
    }

    let mut need_black_num = true;
    for (idx, node) in line.moves.iter().enumerate() {
        let pre_board = board;
        let turn = board.turn();
        let fullmove = board.fullmove_number();
        let has_before = !node.annotation.before.is_empty();
        if turn == gigachess::Color::White {
            emitter.push_move_number(fullmove, true);
        } else if need_black_num || has_before {
            emitter.push_move_number(fullmove, false);
        }
        need_black_num = false;

        for c in &node.annotation.before {
            emitter
                .push_comment(c)
                .map_err(|e| Error::Invalid(e.to_string()))?;
        }

        let mv = Move::from_word(node.word);
        board.play(mv).map_err(|e| {
            Error::Invalid(format!(
                "illegal move word 0x{:04x} at ply {}: {e:?}",
                node.word,
                idx + 1
            ))
        })?;
        emitter
            .push_san_split(&pre_board, mv, &board)
            .map_err(|_| {
                Error::Invalid(format!(
                    "illegal or unencodable move word 0x{:04x} at ply {}",
                    node.word,
                    idx + 1
                ))
            })?;

        for &nag in &node.annotation.nags {
            if nag_policy == NagPolicy::StandardU8 && nag > u16::from(u8::MAX) {
                return Err(Error::Invalid(format!(
                    "NAG code ${nag} exceeds PGN Edwards 1994 range 0..=255"
                )));
            }
            emitter.push_nag(nag);
        }

        for c in &node.annotation.after {
            emitter
                .push_comment(c)
                .map_err(|e| Error::Invalid(e.to_string()))?;
            need_black_num = true;
        }

        for alt in &node.alternatives {
            emitter.push_rav_open();
            emit_line_streaming(alt, pre_board, emitter, nag_policy)?;
            emitter.push_rav_close();
            need_black_num = true;
        }
    }
    Ok(())
}

fn format_partial_date(d: chessdb::metadata::PartialDate) -> Result<String, Error> {
    if d.year == 0 {
        if d.month.is_some() || d.day.is_some() {
            return Err(Error::Invalid(
                "partial date has month/day without year".into(),
            ));
        }
        return Ok("????.??.??".into());
    }
    if !d.valid() {
        return Err(Error::Invalid(format!("invalid game date: {d:?}")));
    }
    let m = match d.month {
        Some(m) => format!("{m:02}"),
        None => "??".into(),
    };
    let day = match d.day {
        Some(day) => format!("{day:02}"),
        None => "??".into(),
    };
    Ok(format!("{:04}.{m}.{day}", d.year))
}

fn result_strings(
    result: Fact<Score>,
) -> Result<(&'static str, &'static str, GameTermination), Error> {
    match result {
        Fact::Value(Score::WhiteWin) => Ok(("1-0", "1-0", GameTermination::WhiteWins)),
        Fact::Value(Score::BlackWin) => Ok(("0-1", "0-1", GameTermination::BlackWins)),
        Fact::Value(Score::Draw) => Ok(("1/2-1/2", "1/2-1/2", GameTermination::Draw)),
        Fact::Value(Score::Unfinished) => Ok(("*", "*", GameTermination::Star)),
        Fact::Value(Score::BothLost) => Err(Error::Unsupported(
            "Score::BothLost (0-0) cannot be unambiguously represented in standard PGN movetext",
        )),
        // Edwards 1994 §8.1.1.7 only permits "1-0", "0-1", "1/2-1/2", or "*" in [Result]
        // (never "?"). Canonical output therefore emits matching [Result "*"] and `*`.
        Fact::Missing => Ok(("*", "*", GameTermination::Star)),
        Fact::Value(_) => Err(Error::Unsupported(
            "score variant cannot be represented in PGN",
        )),
        Fact::Undecodable | Fact::Unsupported => Err(Error::Invalid(
            "undecodable or unsupported Result fact cannot be serialized to PGN".into(),
        )),
    }
}

/// Validate a `PlayableRecord` completely and produce an [`IndexedPgnRecord`] with
/// populated `variations`, `annotations`, `coverage`, and validated `Board96` start.
pub(crate) fn validate_and_index_record(
    id: GameId,
    record: &PlayableRecord,
    replay_config: &ReplayConfig,
) -> Result<IndexedPgnRecord, Error> {
    let budget = &replay_config.parse_options.budget;
    validate_attributes_representable(&record.game, &record.attributes)?;

    let start_board = record.game.start.board()?;
    let mut total_moves = 0usize;
    validate_line_recursive(
        &record.game.line,
        start_board,
        0,
        &mut total_moves,
        budget,
        replay_config.parse_options.nag_policy,
        replay_config.null_move_policy,
    )?;

    // Validate tags and scalar facts before mutating any state.
    // Standard Edwards 1994 PGN cannot distinguish `Fact::Missing` from `Score::Unfinished` (`*`)
    // without emitting an illegal `[Result "?"]` tag; reject durable commit explicitly rather
    // than silently inventing `Score::Unfinished` or failing reopen parity.
    if record.game.header.result == Fact::Missing {
        return Err(Error::Unsupported(
            "Fact::Missing result cannot be losslessly distinguished from Score::Unfinished (*) on durable PGN write; set Fact::Value(Score::Unfinished) explicitly",
        ));
    }
    let (_res_tag, _res_term, term_enum) = result_strings(record.game.header.result)?;
    let _ = format_partial_date(record.game.header.date)?;
    for (field, ent_id) in [
        ("White", record.game.header.white.id),
        ("Black", record.game.header.black.id),
        ("Event", record.game.header.event.id),
        ("Site", record.game.header.site.id),
    ] {
        if ent_id.is_some() {
            return Err(Error::Unsupported(match field {
                "White" => "White entity id cannot be losslessly represented in PGN",
                "Black" => "Black entity id cannot be losslessly represented in PGN",
                "Event" => "Event entity id cannot be losslessly represented in PGN",
                _ => "Site entity id cannot be losslessly represented in PGN",
            }));
        }
    }

    for (field, opt) in [
        ("Event", record.game.header.event.name.as_deref()),
        ("Site", record.game.header.site.name.as_deref()),
        ("Round", record.game.header.round.as_deref()),
        ("White", record.game.header.white.name.as_deref()),
        ("Black", record.game.header.black.name.as_deref()),
    ] {
        if let Some(val) = opt {
            if val.is_empty() || val == "?" {
                return Err(Error::Invalid(format!(
                    "STR tag `{field}` value `{val}` collides with PGN unknown/absent sentinel; use None instead"
                )));
            }
            let _ = escape_pgn_tag_value(val)?;
        }
    }
    for (field, opt) in [
        ("ECO", record.game.header.eco.as_deref()),
        ("Annotator", record.attributes.annotator.as_deref()),
        ("Source", record.attributes.source.as_deref()),
    ] {
        if let Some(val) = opt {
            if val.is_empty() {
                return Err(Error::Invalid(format!(
                    "optional tag `{field}` value cannot be empty (maps to None on reopen); use None instead"
                )));
            }
            let _ = escape_pgn_tag_value(val)?;
        }
    }

    match record.game.header.white_elo {
        Fact::Value(0) => {
            return Err(Error::Invalid(
                "WhiteElo 0 collides with PGN absent rating sentinel; use Fact::Missing instead"
                    .into(),
            ));
        }
        Fact::Undecodable | Fact::Unsupported => {
            return Err(Error::Invalid(
                "undecodable or unsupported WhiteElo fact cannot be serialized to PGN".into(),
            ));
        }
        Fact::Value(_) | Fact::Missing => {}
    }
    match record.game.header.black_elo {
        Fact::Value(0) => {
            return Err(Error::Invalid(
                "BlackElo 0 collides with PGN absent rating sentinel; use Fact::Missing instead"
                    .into(),
            ));
        }
        Fact::Undecodable | Fact::Unsupported => {
            return Err(Error::Invalid(
                "undecodable or unsupported BlackElo fact cannot be serialized to PGN".into(),
            ));
        }
        Fact::Value(_) | Fact::Missing => {}
    }

    for (k, v) in &record.game.header.tags {
        validate_tag_name(k)?;
        if MANAGED_TAGS.contains(&k.as_str()) {
            return Err(Error::Invalid(format!(
                "extra tag `{k}` duplicates managed PGN header field"
            )));
        }
        let _ = escape_pgn_tag_value(v)?;
    }

    let mainline_words: Vec<u16> = record.game.line.moves.iter().map(|n| n.word).collect();

    let mut game_copy = Game {
        header: chessdb::record::Header {
            id,
            mainline_plies: mainline_words.len() as u32,
            ..record.game.header.clone()
        },
        start: record.game.start.clone(),
        line: record.game.line.clone(),
    };
    // Canonicalize Start::Board96 to Start::Fen for PGN parity, validate FEN/Variant tag
    // consistency, and materialize implicit Chess960 Variant tag on the live record so the
    // committed snapshot matches reopened PGN verbatim.
    if let Start::Board96(_) = &game_copy.start {
        game_copy.start = Start::Fen {
            fen: start_board.to_fen(),
            chess960: start_board.is_chess960(),
        };
    }
    if let Start::Fen { fen, chess960 } = &game_copy.start {
        let _ = escape_pgn_tag_value(fen)?;
        let is_960 = *chess960 || start_board.is_chess960();
        let variant_tag_is_960 = game_copy.header.tags.get("Variant").map(|v| {
            let lower = v.to_ascii_lowercase();
            lower.contains("960") || lower.contains("fischer")
        });
        if is_960 {
            if let Some(false) = variant_tag_is_960 {
                return Err(Error::Invalid(
                    "Variant tag conflicts with Chess960 start position".into(),
                ));
            }
            if !fen_implies_chess960(fen) && !game_copy.header.tags.contains_key("Variant") {
                game_copy
                    .header
                    .tags
                    .insert("Variant".into(), "Chess960".into());
            }
        } else if fen_implies_chess960(fen) || variant_tag_is_960 == Some(true) {
            return Err(Error::Invalid(
                "Chess960 FEN/Variant tag conflicts with Standard start position".into(),
            ));
        }
    }

    let mut variations = Vec::new();
    let mut annotations = Vec::new();
    let mut path = Vec::new();
    flatten_line_variations(
        &game_copy.line,
        &mut path,
        &mut variations,
        &mut annotations,
    );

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

    let playable = PlayableRecord {
        game: game_copy,
        attributes: record.attributes.clone(),
    };

    // Enforce the active reopen budget (including escaped tag values, tag names, tag count,
    // comment bytes, RAV depth, moves per record, and serialized record size) AND verify the
    // exact serialized PGN reopens under `replay_config` BEFORE publishing any manifest or
    // issuing any receipt.
    let serialized = format_playable_record_pgn(&playable, CanonicalWriterConfig::default())?;
    if serialized.len() > budget.max_working_memory_bytes {
        return Err(Error::ResourceLimit);
    }
    let (reopen_part, reopen_scan_rep) = scan_partition(&serialized, &replay_config.parse_options);
    if reopen_scan_rep
        .diagnostics
        .iter()
        .any(|d| matches!(d.kind, DiagnosticKind::BudgetExceeded(_)))
    {
        return Err(Error::ResourceLimit);
    }
    if !reopen_scan_rep.decoder_verified || reopen_part.records.len() != 1 {
        return Err(Error::Invalid(format!(
            "committed record fails reopen scan under active ParseOptions: {:?}",
            reopen_scan_rep.diagnostics
        )));
    }
    let reopen_span = reopen_part.records[0];
    let reopen_slice = &serialized
        [reopen_span.trimmed_range.start as usize..reopen_span.trimmed_range.end as usize];
    let mut reopened = build_indexed_record(reopen_slice, reopen_span, replay_config)?;
    reopened.playable.game.header.id = id;
    if reopened.playable != playable {
        return Err(Error::Invalid(
            "committed record does not round-trip identically under active ReplayConfig".into(),
        ));
    }

    Ok(IndexedPgnRecord {
        id,
        span: RecordSpan {
            id: RecordId(id.0),
            preceding_gap: ByteSpan::new(0, 0),
            trimmed_range: ByteSpan::new(0, 0),
            coverage: CoverageLevel::FullTreeLegal,
            status: RecordStatus::Terminated(term_enum),
        },
        playable,
        start_board,
        mainline_words,
        variations,
        annotations,
        coverage,
        line_materialized: true,
    })
}

/// Serialize a [`PlayableRecord`] into complete, valid, canonical Edwards 1994 PGN bytes.
fn fen_implies_chess960(fen: &str) -> bool {
    fen.split_whitespace().nth(2).is_some_and(|castling| {
        castling.bytes().any(|b| {
            matches!(b, b'A'..=b'H' | b'a'..=b'h') && !matches!(b, b'K' | b'Q' | b'k' | b'q')
        })
    })
}

pub(crate) fn format_playable_record_pgn(
    record: &PlayableRecord,
    config: CanonicalWriterConfig,
) -> Result<Vec<u8>, Error> {
    validate_attributes_representable(&record.game, &record.attributes)?;

    let start_board = record.game.start.board()?;
    let nl = config.line_ending.as_str().as_bytes();
    let h = &record.game.header;
    let date = format_partial_date(h.date)?;
    let (res_tag, res_movetext, _term) = result_strings(h.result)?;

    let mut out = Vec::with_capacity(512);
    let push_tag = |out: &mut Vec<u8>, k: &str, v: &str| -> Result<(), Error> {
        push_canonical_tag_bytes(out, k, v, nl).map_err(|e| Error::Invalid(e.to_string()))
    };

    push_tag(
        &mut out,
        STR_TAG_ORDER[0],
        h.event.name.as_deref().unwrap_or("?"),
    )?;
    push_tag(
        &mut out,
        STR_TAG_ORDER[1],
        h.site.name.as_deref().unwrap_or("?"),
    )?;
    push_tag(&mut out, STR_TAG_ORDER[2], &date)?;
    push_tag(
        &mut out,
        STR_TAG_ORDER[3],
        h.round.as_deref().unwrap_or("?"),
    )?;
    push_tag(
        &mut out,
        STR_TAG_ORDER[4],
        h.white.name.as_deref().unwrap_or("?"),
    )?;
    push_tag(
        &mut out,
        STR_TAG_ORDER[5],
        h.black.name.as_deref().unwrap_or("?"),
    )?;
    push_tag(&mut out, STR_TAG_ORDER[6], res_tag)?;

    match h.white_elo {
        Fact::Value(elo) => {
            let mut buf = [0u8; 10];
            let s = format_u32_buf(elo, &mut buf);
            push_tag(&mut out, "WhiteElo", s)?;
        }
        Fact::Missing => {}
        Fact::Undecodable | Fact::Unsupported => {
            return Err(Error::Invalid("unrepresentable WhiteElo fact".into()));
        }
    }
    match h.black_elo {
        Fact::Value(elo) => {
            let mut buf = [0u8; 10];
            let s = format_u32_buf(elo, &mut buf);
            push_tag(&mut out, "BlackElo", s)?;
        }
        Fact::Missing => {}
        Fact::Undecodable | Fact::Unsupported => {
            return Err(Error::Invalid("unrepresentable BlackElo fact".into()));
        }
    }
    if let Some(ref eco) = h.eco {
        push_tag(&mut out, "ECO", eco)?;
    }
    if let Some(ref annotator) = record.attributes.annotator {
        push_tag(&mut out, "Annotator", annotator)?;
    }
    if let Some(ref source) = record.attributes.source {
        push_tag(&mut out, "Source", source)?;
    }

    match &record.game.start {
        Start::Standard => {}
        Start::Fen { fen, chess960 } => {
            push_tag(&mut out, "SetUp", "1")?;
            push_tag(&mut out, "FEN", fen)?;
            if (*chess960 || start_board.is_chess960())
                && !fen_implies_chess960(fen)
                && !h.tags.contains_key("Variant")
            {
                push_tag(&mut out, "Variant", "Chess960")?;
            }
        }
        Start::Board96(_) => {
            let fen_str = start_board.to_fen();
            push_tag(&mut out, "SetUp", "1")?;
            push_tag(&mut out, "FEN", &fen_str)?;
            if start_board.is_chess960()
                && !fen_implies_chess960(&fen_str)
                && !h.tags.contains_key("Variant")
            {
                push_tag(&mut out, "Variant", "Chess960")?;
            }
        }
    }

    if record.attributes.kind == RecordKind::Analysis {
        push_tag(&mut out, RECORD_KIND_TAG, "Analysis")?;
    }

    for (k, v) in &h.tags {
        validate_tag_name(k)?;
        if MANAGED_TAGS.contains(&k.as_str()) {
            return Err(Error::Invalid(format!(
                "extra tag `{k}` duplicates managed PGN header field"
            )));
        }
        push_tag(&mut out, k, v)?;
    }

    out.extend_from_slice(nl);
    let mut emitter = CanonicalMovetextEmitter::new(&mut out, config);
    emit_line_streaming(
        &record.game.line,
        start_board,
        &mut emitter,
        config.nag_policy,
    )?;
    emitter.finish(res_movetext);
    Ok(out)
}

#[inline]
fn format_u32_buf(mut n: u32, buf: &mut [u8; 10]) -> &str {
    let mut i = 10;
    loop {
        i -= 1;
        buf[i] = b'0' + (n % 10) as u8;
        n /= 10;
        if n == 0 {
            break;
        }
    }
    std::str::from_utf8(&buf[i..]).expect("ASCII digits")
}

/// Format a [`PlayableRecord`] directly into canonical Edwards 1994 PGN bytes using
/// `pgnvault-core`'s [`CanonicalWriterConfig`] without any intermediate PGN rendering or reparse.
///
/// Rejects unrepresentable content explicitly with a typed [`Error`] (`Error::Unsupported` or
/// `Error::Invalid`), never silently dropping moves, variations, comments, NAGs, or metadata.
/// Validate that a decoded ForcePly [`PlayableRecord`] is durably representable and within
/// all active `replay_config` budgets for [`crate::PgnDatabase`] batch commits without
/// performing any I/O or mutating database state.
///
/// Enforces the exact same rules as `commit_batch` / `commit_bulk_batch` (including
/// rejecting `Fact::Missing` results, `Score::BothLost`, non-PGN attributes, reserved tag
/// collisions, invalid SAN/board transitions, and budget violations).
pub fn validate_writable_record(
    record: &PlayableRecord,
    replay_config: &ReplayConfig,
) -> Result<(), Error> {
    validate_and_index_record(GameId(0), record, replay_config).map(|_| ())
}

pub fn format_playable_record_canonical(
    record: &PlayableRecord,
    config: CanonicalWriterConfig,
) -> Result<Vec<u8>, Error> {
    format_playable_record_pgn(record, config)
}

/// Format a decoded ForcePly [`Game`] with PGN-representable attributes (`annotator`, `source`,
/// `kind`) directly into canonical Edwards 1994 PGN bytes, without any intermediate PGN rendering
/// or reparse.
pub fn format_game_canonical(
    game: &Game,
    annotator: Option<String>,
    source: Option<String>,
    kind: RecordKind,
    config: CanonicalWriterConfig,
) -> Result<Vec<u8>, Error> {
    let mut attributes = RecordAttributes::authored(game)?;
    attributes.kind = kind;
    attributes.annotator = annotator;
    attributes.source = source;
    let record = PlayableRecord {
        game: game.clone(),
        attributes,
    };
    format_playable_record_pgn(&record, config)
}
