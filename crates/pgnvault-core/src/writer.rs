//! Strictly separated passthrough and canonical PGN writers (`N07`, profile `P6`).

use std::io::{self, Write};

use gigachess::{Board, Variant};

use crate::lex::{LexEvent, lex_record_for_canonical};
use crate::native_writer::canonical_comment_is_semicolon;
use crate::policy::{GameTermination, NagPolicy, ParseMode, RecordId, VariantMode};
use crate::publisher::PublisherDialect;
use crate::replay::ReplayConfig;
use crate::san::resolve_san_with_castling_notation;
use crate::scan::{OwnedTag, PartitionSummary, select_tag_value};

/// Edwards 1994 §9 Seven Tag Roster (STR) canonical tag order.
pub const STR_TAG_ORDER: [&str; 7] = ["Event", "Site", "Date", "Round", "White", "Black", "Result"];

/// Line-ending convention for `CanonicalWriter` (`N07`).
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash, Default)]
pub enum LineEnding {
    #[default]
    Lf,
    CrLf,
}

impl LineEnding {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Lf => "\n",
            Self::CrLf => "\r\n",
        }
    }
}

/// Configuration for `CanonicalWriter` (Edwards 1994 §9 STR order, canonical SAN, numeric `$N`, wrap).
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub struct CanonicalWriterConfig {
    pub line_ending: LineEnding,
    pub max_line_width: usize,
    pub nag_policy: NagPolicy,
}

impl Default for CanonicalWriterConfig {
    fn default() -> Self {
        Self {
            line_ending: LineEnding::Lf,
            max_line_width: 80,
            nag_policy: NagPolicy::ExtendedU16,
        }
    }
}

/// Lossless byte-identical passthrough writer (`N07`, profile `P6`).
///
/// Reconstructs the exact original bytes from a [`PartitionSummary`] without reformatting,
/// preserving BOM, `%` escape lines, comments, CRLF, and inter-record gaps verbatim.
pub struct PassthroughWriter;

impl PassthroughWriter {
    /// Write the full lossless partition back to `out`.
    pub fn write_partition<W: Write>(
        source: &[u8],
        partition: &PartitionSummary,
        out: &mut W,
    ) -> io::Result<()> {
        for rec in &partition.records {
            out.write_all(
                &source[rec.preceding_gap.start as usize..rec.preceding_gap.end as usize],
            )?;
            out.write_all(
                &source[rec.trimmed_range.start as usize..rec.trimmed_range.end as usize],
            )?;
        }
        out.write_all(
            &source[partition.trailing_gap.start as usize..partition.trailing_gap.end as usize],
        )?;
        Ok(())
    }

    /// Convenience helper returning the reconstructed byte vector.
    pub fn reconstruct_partition(source: &[u8], partition: &PartitionSummary) -> Vec<u8> {
        let mut buf = Vec::with_capacity(source.len());
        Self::write_partition(source, partition, &mut buf).expect("writing to Vec<u8> cannot fail");
        buf
    }
}

fn escape_tag_value(val: &str) -> String {
    let mut out = String::with_capacity(val.len());
    for ch in val.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            c => out.push(c),
        }
    }
    out
}

fn termination_str(t: GameTermination) -> &'static str {
    match t {
        GameTermination::WhiteWins => "1-0",
        GameTermination::BlackWins => "0-1",
        GameTermination::Draw => "1/2-1/2",
        GameTermination::Star => "*",
    }
}

fn detect_writer_variant(tags: &[OwnedTag], replay_config: &ReplayConfig) -> Variant {
    let policy = replay_config.parse_options.duplicate_tag_policy;
    match replay_config.variant_mode {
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

/// Canonical Edwards 1994 §9 PGN writer (`N07`, profile `P6`).
pub struct CanonicalWriter {
    config: CanonicalWriterConfig,
}

impl CanonicalWriter {
    pub fn new(config: CanonicalWriterConfig) -> Self {
        Self { config }
    }

    /// Format a single PGN record into canonical Edwards 1994 form:
    /// - STR tags first in canonical order (`Event`, `Site`, `Date`, `Round`, `White`, `Black`, `Result`),
    ///   followed by any supplemental tags in original order.
    /// - Canonical SAN rendered via `gigachess::san::move_to_san`.
    /// - Numeric `$N` NAGs (symbolic `!`..`?!` normalized to `$1`..`$6`).
    /// - Single spaces and `max_line_width` wrapping with configured `LineEnding`.
    /// - Propagates lex, FEN, and (in `ParseMode::Strict`) SAN errors explicitly without fallback.
    pub fn write_record_from_source<W: Write>(
        &self,
        record_bytes: &[u8],
        base_offset: u64,
        record_id: RecordId,
        replay_config: &ReplayConfig,
        out: &mut W,
    ) -> io::Result<()> {
        self.write_record_optional(
            record_bytes,
            base_offset,
            record_id,
            replay_config,
            None,
            out,
        )
    }
    /// Write a canonical PGN record preserving explicit publisher annotation semantics.
    pub fn write_record_from_source_with_dialect<W: Write>(
        &self,
        record_bytes: &[u8],
        base_offset: u64,
        record_id: RecordId,
        replay_config: &ReplayConfig,
        dialect: &PublisherDialect,
        out: &mut W,
    ) -> io::Result<()> {
        self.write_record_optional(
            record_bytes,
            base_offset,
            record_id,
            replay_config,
            Some(dialect),
            out,
        )
    }
    fn write_record_optional<W: Write>(
        &self,
        record_bytes: &[u8],
        base_offset: u64,
        record_id: RecordId,
        replay_config: &ReplayConfig,
        dialect: Option<&PublisherDialect>,
        out: &mut W,
    ) -> io::Result<()> {
        let lexed = lex_record_for_canonical(
            record_bytes,
            base_offset,
            Some(record_id),
            &replay_config.parse_options,
            dialect,
        )
        .map_err(|_| {
            io::Error::new(
                io::ErrorKind::InvalidData,
                "lex error during canonical write",
            )
        })?;

        let nl = self.config.line_ending.as_str();

        // Collect tags in input order
        let mut all_tags: Vec<OwnedTag> = Vec::new();
        for ev in &lexed.events {
            if let LexEvent::Tag { name, value, span } = ev {
                all_tags.push(OwnedTag {
                    name: name.clone(),
                    value: value.clone(),
                    span: *span,
                });
            }
        }

        // Order STR tags first, then non-STR tags in input order
        let mut ordered_tags: Vec<&OwnedTag> = Vec::with_capacity(all_tags.len());
        for &str_name in &STR_TAG_ORDER {
            for t in &all_tags {
                if t.name == str_name {
                    ordered_tags.push(t);
                }
            }
        }
        for t in &all_tags {
            if !STR_TAG_ORDER.contains(&t.name.as_str()) {
                ordered_tags.push(t);
            }
        }

        // Resolve starting board for canonical SAN generation before emitting output
        let policy = replay_config.parse_options.duplicate_tag_policy;
        let variant = detect_writer_variant(&all_tags, replay_config);
        let setup_val = select_tag_value(&all_tags, "SetUp", policy)
            .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "duplicate SetUp tag"))?;
        let fen_val = select_tag_value(&all_tags, "FEN", policy)
            .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "duplicate FEN tag"))?;

        let start_board = match (setup_val, fen_val) {
            (Some("1"), Some(fen)) => gigachess::fen::parse_fen_with_variant(fen, variant)
                .map_err(|e| {
                    io::Error::new(io::ErrorKind::InvalidData, format!("invalid FEN: {e}"))
                })?,
            (Some("1"), None) => {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "[SetUp \"1\"] without [FEN]",
                ));
            }
            (None | Some("0"), Some(fen)) => {
                if replay_config.parse_options.parse_mode == ParseMode::Strict {
                    return Err(io::Error::new(
                        io::ErrorKind::InvalidData,
                        "[FEN] without [SetUp \"1\"]",
                    ));
                }
                gigachess::fen::parse_fen_with_variant(fen, variant).map_err(|e| {
                    io::Error::new(io::ErrorKind::InvalidData, format!("invalid FEN: {e}"))
                })?
            }
            (_, None) => Board::startpos(),
            (Some(_), Some(fen)) => {
                if replay_config.parse_options.parse_mode == ParseMode::Strict {
                    return Err(io::Error::new(
                        io::ErrorKind::InvalidData,
                        "unexpected [SetUp] with [FEN]",
                    ));
                }
                gigachess::fen::parse_fen_with_variant(fen, variant).map_err(|e| {
                    io::Error::new(io::ErrorKind::InvalidData, format!("invalid FEN: {e}"))
                })?
            }
        };

        // Build movetext tokens before writing to `out` so failures never emit partial records
        let mut tokens: Vec<String> = Vec::new();
        // Each branch tracks whether an explicit move indicator precedes an
        // attachment. Emit the canonical indicator before its first comment,
        // rather than accidentally moving that comment onto the prior move.
        let mut stack = vec![(start_board, start_board, true, false, false)];
        let mut result_marker: Option<GameTermination> = None;

        for ev in &lexed.events {
            match ev {
                LexEvent::Tag { .. } => {}
                LexEvent::MoveNumber { .. } => {
                    stack.last_mut().unwrap().3 = true;
                }
                LexEvent::San { text, .. } => {
                    let (board, pre, need_black_num, pending_indicator, emitted_indicator) =
                        stack.last_mut().unwrap();
                    let turn = board.turn();
                    let fullmove = board.fullmove_number();
                    if !*emitted_indicator {
                        if turn == gigachess::Color::White {
                            tokens.push(format!("{fullmove}."));
                        } else if *need_black_num {
                            tokens.push(format!("{fullmove}..."));
                        }
                    }
                    *need_black_num = false;
                    *pending_indicator = false;
                    *emitted_indicator = false;

                    match resolve_san_with_castling_notation(
                        board,
                        text,
                        replay_config.suffix_policy,
                        replay_config.null_move_policy,
                        replay_config.parse_options.parse_mode.into(),
                    ) {
                        Ok(res) => {
                            let s = gigachess::san::move_to_san(board, res.mv)
                                .map(|cs| cs.to_string())
                                .ok_or_else(|| {
                                    io::Error::new(
                                        io::ErrorKind::InvalidData,
                                        format!("failed formatting SAN for `{text}`"),
                                    )
                                })?;
                            *pre = *board;
                            let _ = board.play(res.mv);
                            tokens.push(s);
                        }
                        Err(e) => {
                            if replay_config.parse_options.parse_mode == ParseMode::Strict
                                || dialect.is_some()
                            {
                                return Err(io::Error::new(
                                    io::ErrorKind::InvalidData,
                                    format!("SAN `{text}` failed during canonical write: {e:?}"),
                                ));
                            }
                            tokens.push(text.clone());
                        }
                    }
                }
                LexEvent::Nag { code, .. } => {
                    if self.config.nag_policy == NagPolicy::StandardU8 && *code > u16::from(u8::MAX)
                    {
                        return Err(io::Error::new(
                            io::ErrorKind::InvalidData,
                            format!("NAG code ${code} exceeds StandardU8 range 0..=255"),
                        ));
                    }
                    tokens.push(format!("${code}"));
                }
                LexEvent::Comment { text, .. } => {
                    let semicolon = canonical_comment_is_semicolon(text)
                        .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e.to_string()))?;
                    let (board, _, need_black, pending, emitted) = stack.last_mut().unwrap();
                    if *pending && !*emitted {
                        let fullmove = board.fullmove_number();
                        if board.turn() == gigachess::Color::White {
                            tokens.push(format!("{fullmove}."));
                        } else {
                            tokens.push(format!("{fullmove}..."));
                        }
                        *emitted = true;
                    }
                    tokens.push(if semicolon {
                        format!(";{text}")
                    } else {
                        format!("{{{text}}}")
                    });
                    if !*pending {
                        *need_black = true;
                    }
                }
                LexEvent::RavStart { .. } => {
                    let fork = stack.last().unwrap().1;
                    stack.push((fork, fork, true, false, false));
                    tokens.push("(".into());
                }
                LexEvent::RavEnd { .. } => {
                    if stack.len() > 1 {
                        stack.pop();
                    }
                    if let Some((_, _, need_black, _, _)) = stack.last_mut() {
                        *need_black = true;
                    }
                    tokens.push(")".into());
                }
                LexEvent::Result { marker, .. } => {
                    result_marker = Some(*marker);
                }
            }
        }

        if let Some(m) = result_marker {
            tokens.push(termination_str(m).into());
        }

        for t in &ordered_tags {
            write!(out, "[{} \"{}\"]{}", t.name, escape_tag_value(&t.value), nl)?;
        }
        if !ordered_tags.is_empty() {
            out.write_all(nl.as_bytes())?;
        }

        // Emit tokens with max_line_width wrapping
        let mut col = 0usize;
        let max_width = self.config.max_line_width.max(1);
        for tok in &tokens {
            if col == 0 {
                out.write_all(tok.as_bytes())?;
                col = tok.len();
            } else if col + 1 + tok.len() > max_width {
                out.write_all(nl.as_bytes())?;
                out.write_all(tok.as_bytes())?;
                col = tok.len();
            } else {
                out.write_all(b" ")?;
                out.write_all(tok.as_bytes())?;
                col += 1 + tok.len();
            }
            // Only lexed semicolon comments begin with this delimiter; their
            // body must never consume the following move, RAV close or result.
            if tok.starts_with(';') {
                out.write_all(nl.as_bytes())?;
                col = 0;
            }
        }
        if col != 0 || tokens.is_empty() {
            out.write_all(nl.as_bytes())?;
        }
        Ok(())
    }

    /// Convenience helper returning canonical bytes for a single record.
    pub fn format_record_bytes(
        &self,
        record_bytes: &[u8],
        base_offset: u64,
        record_id: RecordId,
        replay_config: &ReplayConfig,
    ) -> io::Result<Vec<u8>> {
        let mut buf = Vec::new();
        self.write_record_from_source(
            record_bytes,
            base_offset,
            record_id,
            replay_config,
            &mut buf,
        )?;
        Ok(buf)
    }
    pub fn format_record_bytes_with_dialect(
        &self,
        record_bytes: &[u8],
        base_offset: u64,
        record_id: RecordId,
        replay_config: &ReplayConfig,
        dialect: &PublisherDialect,
    ) -> io::Result<Vec<u8>> {
        let mut buf = Vec::new();
        self.write_record_from_source_with_dialect(
            record_bytes,
            base_offset,
            record_id,
            replay_config,
            dialect,
            &mut buf,
        )?;
        Ok(buf)
    }
}
