//! Strictly separated passthrough and canonical PGN writers (`N07`, profile `P6`).

use std::io::{self, Write};

use gigachess::Board;

use crate::lex::{LexEvent, lex_record};
use crate::policy::{GameTermination, LexMode, RecordId};
use crate::replay::ReplayConfig;
use crate::san::resolve_san_strict;
use crate::scan::{OwnedTag, PartitionSummary};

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
}

impl Default for CanonicalWriterConfig {
    fn default() -> Self {
        Self {
            line_ending: LineEnding::Lf,
            max_line_width: 80,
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
    pub fn write_record_from_source<W: Write>(
        &self,
        record_bytes: &[u8],
        base_offset: u64,
        record_id: RecordId,
        replay_config: &ReplayConfig,
        out: &mut W,
    ) -> io::Result<()> {
        let lexed = lex_record(
            record_bytes,
            base_offset,
            Some(record_id),
            LexMode::Normalized,
            &replay_config.parse_options,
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

        for t in &ordered_tags {
            write!(out, "[{} \"{}\"]{}", t.name, escape_tag_value(&t.value), nl)?;
        }
        if !ordered_tags.is_empty() {
            out.write_all(nl.as_bytes())?;
        }

        // Resolve starting board for canonical SAN generation
        let mut start_board = Board::startpos();
        if let Some(fen_tag) = ordered_tags.iter().find(|t| t.name == "FEN")
            && let Ok(b) =
                gigachess::fen::parse_fen_with_variant(&fen_tag.value, gigachess::Variant::Standard)
        {
            start_board = b;
        }

        // Build movetext tokens
        let mut tokens: Vec<String> = Vec::new();
        let mut stack: Vec<(Board, Board, bool)> = vec![(start_board, start_board, true)];
        let mut result_marker: Option<GameTermination> = None;

        for ev in &lexed.events {
            match ev {
                LexEvent::Tag { .. } | LexEvent::MoveNumber { .. } => {}
                LexEvent::San { text, .. } => {
                    let (board, pre, need_black_num) = stack.last_mut().unwrap();
                    let turn = board.turn();
                    let fullmove = board.fullmove_number();
                    if turn == gigachess::Color::White {
                        tokens.push(format!("{fullmove}."));
                    } else if *need_black_num {
                        tokens.push(format!("{fullmove}..."));
                    }
                    *need_black_num = false;

                    let canonical = if let Ok(res) =
                        resolve_san_strict(board, text, replay_config.suffix_policy)
                    {
                        let s = gigachess::san::move_to_san(board, res.mv)
                            .map(|cs| cs.to_string())
                            .unwrap_or_else(|| text.clone());
                        *pre = *board;
                        let _ = board.play(res.mv);
                        s
                    } else {
                        text.clone()
                    };
                    tokens.push(canonical);
                }
                LexEvent::Nag { code, .. } => {
                    tokens.push(format!("${code}"));
                }
                LexEvent::Comment { text, .. } => {
                    tokens.push(format!("{{{text}}}"));
                    if let Some((_, _, need_black)) = stack.last_mut() {
                        *need_black = true;
                    }
                }
                LexEvent::RavStart { .. } => {
                    let fork = stack.last().unwrap().1;
                    stack.push((fork, fork, true));
                    tokens.push("(".into());
                }
                LexEvent::RavEnd { .. } => {
                    if stack.len() > 1 {
                        stack.pop();
                    }
                    if let Some((_, _, need_black)) = stack.last_mut() {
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

        // Emit tokens with max_line_width wrapping
        let mut col = 0usize;
        for tok in &tokens {
            if col == 0 {
                out.write_all(tok.as_bytes())?;
                col = tok.len();
            } else if col + 1 + tok.len() > self.config.max_line_width {
                out.write_all(nl.as_bytes())?;
                out.write_all(tok.as_bytes())?;
                col = tok.len();
            } else {
                out.write_all(b" ")?;
                out.write_all(tok.as_bytes())?;
                col += 1 + tok.len();
            }
        }
        out.write_all(nl.as_bytes())?;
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
}
