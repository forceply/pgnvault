// Copyright (c) 2026 ForcePly / PgnVault contributors
// Selectively adapted from cbvault 0.7.0 (`crates/cbvault/src/pgn/comments.rs`,
// commit 39bddee01a6045bf4784da4d42662327d44fe536, MIT License) and its MIT-era
// ancestor oschess-cb-bridge (`ca9e8f8e4389edd6430f02a14b33ff53552bcadc`,
// `bffebfc498d52b4e4631aed32b2f8e8194d125ff`, "Copyright (c) 2026 the
// oschess-cb-bridge contributors", MIT License).
// Modified for PgnVault: decoupled from CBH/2CBH binary decoding into a
// standalone single-pass annotation arena with O(1) position lookup,
// bitmask-gated emission, zero per-game allocations after warm-up, and bulk
// byte-slice formatting.

//! ChessBase-compatible PGN comment, NAG, graphic, timing, medal, quotation,
//! and training-directive (`[%tqu]`) formatting over producer-supplied data.
//!
//! This module owns PGN text presentation only; binary format decoding stays in
//! the producer. Producers feed decoded borrowed items into [`NativeAnnotationArena`]
//! in a single pass, and the writer emits exact ChessBase-compatible PGN bytes
//! with O(1) per-move lookup and zero per-game heap allocations after warm-up.

/// Position sentinel for game-level annotations (emitted before the first move).
pub const GAME_POSITION: i32 = -1;

/// ChessBase "any language" sentinel used for language ordering in comments.
pub const LANGUAGE_ANY: u16 = 7;

/// ChessBase English language code.
pub const LANGUAGE_ENGLISH: u16 = 0;

/// Bitmask flags for before-move annotations at a position.
const BEFORE_TEXT: u8 = 1 << 0;
const BEFORE_TRAINING: u8 = 1 << 1;

/// Bitmask flags for after-move annotations at a position.
const AFTER_SYMBOLS: u16 = 1 << 0;
const AFTER_EVAL: u16 = 1 << 1;
const AFTER_TIME: u16 = 1 << 2;
const AFTER_SQUARES: u16 = 1 << 3;
const AFTER_ARROWS: u16 = 1 << 4;
const AFTER_MEDAL: u16 = 1 << 5;
const AFTER_TEXT: u16 = 1 << 6;
const AFTER_QUOTATION: u16 = 1 << 7;
const AFTER_TRAINING: u16 = 1 << 8;

const GROUP_NONE: u32 = u32::MAX;
const QUOTATION_KEY: i32 = i32::MIN;

/// The character ChessBase stores for a diagram in CP1252-decoded text.
const DIAGRAM: char = '\u{017e}';

/// Windows-1252 high-byte table (`0x80..=0xFF`, public standard).
const CP1252: [u16; 128] = [
    0x20AC, 0xFFFD, 0x201A, 0x0192, 0x201E, 0x2026, 0x2020, 0x2021, // 80..87
    0x02C6, 0x2030, 0x0160, 0x2039, 0x0152, 0xFFFD, 0x017D, 0xFFFD, // 88..8F
    0xFFFD, 0x2018, 0x2019, 0x201C, 0x201D, 0x2022, 0x2013, 0x2014, // 90..97
    0x02DC, 0x2122, 0x0161, 0x203A, 0x0153, 0xFFFD, 0x017E, 0x0178, // 98..9F
    0x00A0, 0x00A1, 0x00A2, 0x00A3, 0x00A4, 0x00A5, 0x00A6, 0x00A7, // A0..A7
    0x00A8, 0x00A9, 0x00AA, 0x00AB, 0x00AC, 0x00AD, 0x00AE, 0x00AF, // A8..AF
    0x00B0, 0x00B1, 0x00B2, 0x00B3, 0x00B4, 0x00B5, 0x00B6, 0x00B7, // B0..B7
    0x00B8, 0x00B9, 0x00BA, 0x00BB, 0x00BC, 0x00BD, 0x00BE, 0x00BF, // B8..BF
    0x00C0, 0x00C1, 0x00C2, 0x00C3, 0x00C4, 0x00C5, 0x00C6, 0x00C7, // C0..C7
    0x00C8, 0x00C9, 0x00CA, 0x00CB, 0x00CC, 0x00CD, 0x00CE, 0x00CF, // C8..CF
    0x00D0, 0x00D1, 0x00D2, 0x00D3, 0x00D4, 0x00D5, 0x00D6, 0x00D7, // D0..D7
    0x00D8, 0x00D9, 0x00DA, 0x00DB, 0x00DC, 0x00DD, 0x00DE, 0x00DF, // D8..DF
    0x00E0, 0x00E1, 0x00E2, 0x00E3, 0x00E4, 0x00E5, 0x00E6, 0x00E7, // E0..E7
    0x00E8, 0x00E9, 0x00EA, 0x00EB, 0x00EC, 0x00ED, 0x00EE, 0x00EF, // E8..EF
    0x00F0, 0x00F1, 0x00F2, 0x00F3, 0x00F4, 0x00F5, 0x00F6, 0x00F7, // F0..F7
    0x00F8, 0x00F9, 0x00FA, 0x00FB, 0x00FC, 0x00FD, 0x00FE, 0x00FF, // F8..FF
];

#[inline]
fn cp1252_char(b: u8) -> char {
    if b < 0x80 {
        char::from(b)
    } else {
        char::from_u32(u32::from(CP1252[usize::from(b - 0x80)]))
            .unwrap_or(char::REPLACEMENT_CHARACTER)
    }
}

/// How annotation positions correspond to move traversal order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum AnnotationIndexMode {
    /// Positions count moves in depth-first stored order (mainline first at each
    /// branch, 0-based). Used by classic `.cbh`/`.cba` records.
    #[default]
    StoredOrder,
    /// Positions count moves in PGN emission order (0-based). Used by `.2cbh`/`.2cba`
    /// records and standard PGN tree walks.
    EmissionOrder,
}

/// Borrowed localized text item for `[%tqu ...]` formatting.
#[derive(Clone, Copy, Debug)]
pub struct NativeLocalizedText<'a> {
    pub language: u16,
    pub text: &'a str,
}

/// Borrowed training solution item for `[%tqu ...]` formatting.
#[derive(Clone, Copy, Debug)]
pub struct NativeTrainingSolution<'a> {
    /// Multiple-choice localized text alternatives (used when `is_multiple_choice == true`).
    pub choices: &'a [NativeLocalizedText<'a>],
    /// Pre-formatted move coordinate text (e.g. `"e2e4"` / `"e7e8q"`, used when not multiple-choice).
    pub move_uci: &'a str,
    /// Localized feedback strings.
    pub feedback: &'a [NativeLocalizedText<'a>],
    /// Solution score points.
    pub points: u32,
}

/// Borrowed training question specification for `[%tqu ...]` formatting.
#[derive(Clone, Copy, Debug)]
pub struct NativeTrainingSpec<'a> {
    pub is_multiple_choice: bool,
    pub questions: &'a [NativeLocalizedText<'a>],
    pub hints1: &'a [NativeLocalizedText<'a>],
    pub hints2: &'a [NativeLocalizedText<'a>],
    pub solutions: &'a [NativeTrainingSolution<'a>],
}

/// Map a ChessBase language number to its `[%tqu]` two-letter code.
#[inline]
pub fn cb_pgn_language_code(lang: u16) -> Option<&'static str> {
    Some(match lang {
        0 => "En",
        1 => "De",
        2 => "Fr",
        3 => "Es",
        4 => "It",
        5 => "Nl",
        6 => "Pt",
        12 => "Pl",
        18 => "Gr",
        _ => return None,
    })
}

/// Byte span inside `NativeAnnotationArena::payload_bytes`.
#[derive(Clone, Copy, Debug)]
struct PayloadSpan {
    start: u32,
    len: u32,
}

/// One decoded annotation entry stored in [`NativeAnnotationArena`].
#[derive(Clone, Copy, Debug)]
enum EntryKind {
    Text {
        before: bool,
        language: u16,
        span: PayloadSpan,
    },
    Symbols {
        prefix: u8,
        on_move: u8,
        on_position: u8,
    },
    Squares(PayloadSpan),
    Arrows(PayloadSpan),
    Eval {
        score: i32,
        depth: i32,
    },
    TimeSpent {
        hours: u32,
        minutes: u8,
        seconds: u8,
        hundredths: u8,
    },
    Medal(u32),
    Quotation(PayloadSpan),
    Training(PayloadSpan),
}

#[derive(Clone, Copy, Debug)]
struct Entry {
    position: i32,
    kind: EntryKind,
}

/// Summary for one distinct position in the sorted `entries` slice.
#[derive(Clone, Copy, Debug)]
struct PositionGroup {
    position: i32,
    start: u32,
    end: u32,
    before_mask: u8,
    after_mask: u16,
}

/// How a comment part joins with the preceding part.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Sep {
    #[default]
    None,
    Space,
    Semicolon,
}

/// One reusable comment part buffer.
#[derive(Debug, Default)]
struct Part {
    sep: Sep,
    text: Vec<u8>,
    raw: bool,
    token: bool,
}

/// Length-managed pool of comment parts whose backing buffers survive across games.
#[derive(Debug, Default)]
struct Parts {
    items: Vec<Part>,
    len: usize,
}

impl Parts {
    #[inline]
    fn clear(&mut self) {
        self.len = 0;
    }

    #[inline]
    fn as_slice(&self) -> &[Part] {
        &self.items[..self.len]
    }

    #[inline]
    fn push(&mut self, sep: Sep) -> &mut Part {
        if self.len < self.items.len() {
            let p = &mut self.items[self.len];
            p.sep = sep;
            p.text.clear();
            p.raw = false;
            p.token = false;
        } else {
            self.items.push(Part {
                sep,
                text: Vec::new(),
                raw: false,
                token: false,
            });
        }
        self.len += 1;
        &mut self.items[self.len - 1]
    }

    #[inline]
    fn remove(&mut self, at: usize) {
        let last = self.len - 1;
        if at != last {
            self.items.swap(at, last);
        }
        self.len = last;
    }

    #[inline]
    fn get_mut(&mut self, at: usize) -> &mut Part {
        &mut self.items[at]
    }

    fn capacity(&self) -> usize {
        self.items.capacity() * std::mem::size_of::<Part>()
            + self.items.iter().map(|p| p.text.capacity()).sum::<usize>()
    }
}

/// Reusable `'static` annotation arena held inside a per-worker writer.
///
/// All backing vectors (`entries`, `payload_bytes`, `evp`, `groups`, `pos_map`,
/// `parts`, and temporary formatting scratch) are reused across games with zero
/// per-game heap allocations after warm-up and bounded by explicit resource limits.
#[derive(Debug, Default)]
pub struct NativeAnnotationArena {
    entries: Vec<Entry>,
    payload_bytes: Vec<u8>,
    evp: Vec<u8>,
    groups: Vec<PositionGroup>,
    pos_map: Vec<u32>,
    touched_pos: Vec<u32>,
    parts: Parts,
    text_order_scratch: Vec<(i32, u32)>,
    decode_scratch: String,
    quote_scratch: String,
    tqu_langs: Vec<(u16, &'static str)>,

    ascending: bool,
    prev_pos: i32,
    has_move_annotations: bool,
    has_game_annotations: bool,
    past_group_start: u32,
    game_group_idx: u32,
    mode: AnnotationIndexMode,
    max_annotations: usize,
    max_payload_bytes: usize,
    budget_exceeded: bool,
}

impl NativeAnnotationArena {
    /// Create a new empty arena.
    pub fn new() -> Self {
        Self {
            ascending: true,
            prev_pos: i32::MIN,
            game_group_idx: GROUP_NONE,
            max_annotations: usize::MAX,
            max_payload_bytes: usize::MAX,
            ..Default::default()
        }
    }

    /// High-water memory footprint in bytes kept for reuse across games.
    pub fn capacity(&self) -> usize {
        self.entries.capacity() * std::mem::size_of::<Entry>()
            + self.payload_bytes.capacity()
            + self.evp.capacity()
            + self.groups.capacity() * std::mem::size_of::<PositionGroup>()
            + self.pos_map.capacity() * std::mem::size_of::<u32>()
            + self.touched_pos.capacity() * std::mem::size_of::<u32>()
            + self.parts.capacity()
            + self.text_order_scratch.capacity() * std::mem::size_of::<(i32, u32)>()
            + self.decode_scratch.capacity()
            + self.quote_scratch.capacity()
            + self.tqu_langs.capacity() * std::mem::size_of::<(u16, &'static str)>()
    }

    /// Reset for a new game, preserving all backing buffer capacities.
    #[inline]
    pub fn clear(&mut self, max_annotations: usize, max_payload_bytes: usize) {
        self.entries.clear();
        self.payload_bytes.clear();
        self.evp.clear();
        self.groups.clear();
        for &pos in &self.touched_pos {
            if let Some(slot) = self.pos_map.get_mut(pos as usize) {
                *slot = GROUP_NONE;
            }
        }
        self.touched_pos.clear();
        self.ascending = true;
        self.prev_pos = i32::MIN;
        self.has_move_annotations = false;
        self.has_game_annotations = false;
        self.past_group_start = 0;
        self.game_group_idx = GROUP_NONE;
        self.max_annotations = max_annotations;
        self.max_payload_bytes = max_payload_bytes;
        self.budget_exceeded = false;
    }

    /// Whether the configured annotation or payload budget was exceeded.
    #[inline]
    pub fn is_budget_exceeded(&self) -> bool {
        self.budget_exceeded
    }

    /// Whether any move-level (`position >= 0`) emitted annotation is present.
    #[inline]
    pub fn has_move_annotations(&self) -> bool {
        self.has_move_annotations
    }

    /// Whether any game-level (`position == -1` or `[%evp]`) emitted annotation is present.
    #[inline]
    pub fn has_game_comment(&self) -> bool {
        self.has_game_annotations || !self.evp.is_empty()
    }

    /// Number of emitted annotation entries currently staged.
    #[inline]
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Whether zero emitted annotations (including `[%evp]`) are staged.
    #[inline]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty() && self.evp.is_empty()
    }

    #[inline]
    fn alloc_payload(&mut self, bytes: &[u8]) -> Option<PayloadSpan> {
        let new_len = self.payload_bytes.len().saturating_add(bytes.len());
        if new_len > self.max_payload_bytes || new_len > u32::MAX as usize {
            self.budget_exceeded = true;
            return None;
        }
        let start = self.payload_bytes.len() as u32;
        self.payload_bytes.extend_from_slice(bytes);
        Some(PayloadSpan {
            start,
            len: bytes.len() as u32,
        })
    }

    #[inline]
    fn push_entry(&mut self, position: i32, kind: EntryKind) -> bool {
        if self.entries.len() >= self.max_annotations {
            self.budget_exceeded = true;
            return false;
        }
        self.ascending &= position >= self.prev_pos;
        self.prev_pos = position;
        if position == GAME_POSITION {
            self.has_game_annotations = true;
        } else if position >= 0 {
            self.has_move_annotations = true;
        }
        self.entries.push(Entry { position, kind });
        true
    }

    /// Push a text comment (`raw_bytes` may be UTF-8, Windows-1252, or mixed).
    #[inline]
    pub fn push_text(
        &mut self,
        position: i32,
        before: bool,
        language: u16,
        raw_bytes: &[u8],
    ) -> bool {
        // Trim at first NUL immediately so payload storage stays minimal and exact.
        let end = raw_bytes
            .iter()
            .position(|&b| b == 0)
            .unwrap_or(raw_bytes.len());
        let Some(span) = self.alloc_payload(&raw_bytes[..end]) else {
            return false;
        };
        self.push_entry(
            position,
            EntryKind::Text {
                before,
                language,
                span,
            },
        )
    }

    /// Push up to three NAG symbols (`prefix`, `on_move`, `on_position`; `0` = absent).
    #[inline]
    pub fn push_symbols(
        &mut self,
        position: i32,
        prefix: u8,
        on_move: u8,
        on_position: u8,
    ) -> bool {
        if prefix == 0 && on_move == 0 && on_position == 0 {
            return true;
        }
        self.push_entry(
            position,
            EntryKind::Symbols {
                prefix,
                on_move,
                on_position,
            },
        )
    }

    /// Push ChessBase coloured-square pairs (`[color, sq_1_to_64, ...]`).
    #[inline]
    pub fn push_squares(&mut self, position: i32, pairs: &[u8]) -> bool {
        if pairs.len() < 2 {
            return true;
        }
        let Some(span) = self.alloc_payload(pairs) else {
            return false;
        };
        self.push_entry(position, EntryKind::Squares(span))
    }

    /// Push ChessBase coloured-arrow triples (`[color, from_1_to_64, to_1_to_64, ...]`).
    #[inline]
    pub fn push_arrows(&mut self, position: i32, triples: &[u8]) -> bool {
        if triples.len() < 3 {
            return true;
        }
        let Some(span) = self.alloc_payload(triples) else {
            return false;
        };
        self.push_entry(position, EntryKind::Arrows(span))
    }

    /// Push an engine evaluation `[%eval score,depth]`.
    #[inline]
    pub fn push_eval(&mut self, position: i32, score: i32, depth: i32) -> bool {
        self.push_entry(position, EntryKind::Eval { score, depth })
    }

    /// Push an elapsed move time `[%emt h:mm:ss(.cc)]`.
    #[inline]
    pub fn push_time_spent(
        &mut self,
        position: i32,
        hours: u32,
        minutes: u8,
        seconds: u8,
        hundredths: u8,
    ) -> bool {
        self.push_entry(
            position,
            EntryKind::TimeSpent {
                hours,
                minutes,
                seconds,
                hundredths,
            },
        )
    }

    /// Push a medal bitmask `[%mdl bits]`.
    #[inline]
    pub fn push_medal(&mut self, position: i32, bits: u32) -> bool {
        self.push_entry(position, EntryKind::Medal(bits))
    }

    /// Push a quoted-game comment text populated into a reused buffer via `fill`.
    #[inline]
    pub fn push_quotation_with(&mut self, position: i32, fill: impl FnOnce(&mut String)) -> bool {
        if self.entries.len() >= self.max_annotations {
            self.budget_exceeded = true;
            return false;
        }
        self.quote_scratch.clear();
        fill(&mut self.quote_scratch);
        let new_len = self
            .payload_bytes
            .len()
            .saturating_add(self.quote_scratch.len());
        if new_len > self.max_payload_bytes || new_len > u32::MAX as usize {
            self.budget_exceeded = true;
            return false;
        }
        let start = self.payload_bytes.len() as u32;
        self.payload_bytes
            .extend_from_slice(self.quote_scratch.as_bytes());
        let span = PayloadSpan {
            start,
            len: self.quote_scratch.len() as u32,
        };
        self.push_entry(position, EntryKind::Quotation(span))
    }

    /// Format and push a `[%tqu ...]` training directive from borrowed fields.
    pub fn push_training(&mut self, position: i32, spec: &NativeTrainingSpec<'_>) -> bool {
        if self.entries.len() >= self.max_annotations {
            self.budget_exceeded = true;
            return false;
        }
        self.quote_scratch.clear();
        let mut langs = std::mem::take(&mut self.tqu_langs);
        write_tqu_tag(&mut self.quote_scratch, spec, &mut langs);
        self.tqu_langs = langs;
        let new_len = self
            .payload_bytes
            .len()
            .saturating_add(self.quote_scratch.len());
        if new_len > self.max_payload_bytes || new_len > u32::MAX as usize {
            self.budget_exceeded = true;
            return false;
        }
        let start = self.payload_bytes.len() as u32;
        self.payload_bytes
            .extend_from_slice(self.quote_scratch.as_bytes());
        let span = PayloadSpan {
            start,
            len: self.quote_scratch.len() as u32,
        };
        self.push_entry(position, EntryKind::Training(span))
    }

    /// Set the game-level `[%evp first,last,v0,v1,...]` evaluation profile token
    /// if none has been set yet.
    pub fn set_evp_if_empty<I>(&mut self, first: usize, last: usize, values: I)
    where
        I: IntoIterator<Item = i32>,
    {
        if !self.evp.is_empty() {
            return;
        }
        let out = &mut self.evp;
        out.extend_from_slice(b"[%evp ");
        push_u64_bytes(out, first as u64);
        out.push(b',');
        push_u64_bytes(out, last as u64);
        for v in values {
            out.push(b',');
            push_i64_bytes(out, i64::from(v));
        }
        out.push(b']');
    }

    /// Finalize staged annotations for O(1) lookup during movetext emission.
    pub fn finalize(&mut self, total_plies: u32, mode: AnnotationIndexMode) {
        self.mode = mode;
        if !self.ascending {
            // Stable sort preserves stored order within each position.
            self.entries.sort_by_key(|e| e.position);
            self.ascending = true;
        }
        self.groups.clear();
        self.game_group_idx = GROUP_NONE;

        let entries = &self.entries;
        let mut i = 0usize;
        while i < entries.len() {
            let pos = entries[i].position;
            let start = i as u32;
            let mut before_mask = 0u8;
            let mut after_mask = 0u16;
            while i < entries.len() && entries[i].position == pos {
                match entries[i].kind {
                    EntryKind::Text { before: true, .. } => before_mask |= BEFORE_TEXT,
                    EntryKind::Text { before: false, .. } => after_mask |= AFTER_TEXT,
                    EntryKind::Symbols { .. } => after_mask |= AFTER_SYMBOLS,
                    EntryKind::Squares(_) => after_mask |= AFTER_SQUARES,
                    EntryKind::Arrows(_) => after_mask |= AFTER_ARROWS,
                    EntryKind::Eval { .. } => after_mask |= AFTER_EVAL,
                    EntryKind::TimeSpent { .. } => after_mask |= AFTER_TIME,
                    EntryKind::Medal(_) => after_mask |= AFTER_MEDAL,
                    EntryKind::Quotation(_) => after_mask |= AFTER_QUOTATION,
                    EntryKind::Training(_) => {
                        before_mask |= BEFORE_TRAINING;
                        after_mask |= AFTER_TRAINING;
                    }
                }
                i += 1;
            }
            let gidx = self.groups.len() as u32;
            self.groups.push(PositionGroup {
                position: pos,
                start,
                end: i as u32,
                before_mask,
                after_mask,
            });
            if pos == GAME_POSITION {
                self.game_group_idx = gidx;
            }
        }

        // Partition groups into in-range (0..total_plies) and past (>= total_plies).
        let moves_i32 = i32::try_from(total_plies).unwrap_or(i32::MAX);
        let mut past_start = self.groups.len() as u32;
        if self.has_move_annotations {
            let need_len = total_plies as usize;
            if self.pos_map.len() < need_len {
                self.pos_map.resize(need_len, GROUP_NONE);
            }
            for (gidx, g) in self.groups.iter().enumerate() {
                if g.position < 0 {
                    continue;
                }
                if g.position >= moves_i32 {
                    past_start = gidx as u32;
                    break;
                }
                let idx = g.position as usize;
                self.pos_map[idx] = gidx as u32;
                self.touched_pos.push(idx as u32);
            }
        }
        self.past_group_start = past_start;
    }

    /// Emit the game-level comment (position `-1` + `[%evp]`), trailing a space if emitted.
    pub fn emit_game_comment(&mut self, out: &mut Vec<u8>) {
        if !self.has_game_comment() {
            return;
        }
        // If called without finalize() (fused fast path with game comment only):
        if self.game_group_idx == GROUP_NONE && self.has_game_annotations {
            self.finalize(0, AnnotationIndexMode::StoredOrder);
        }
        self.parts.clear();
        let g = if self.game_group_idx != GROUP_NONE {
            Some(self.groups[self.game_group_idx as usize])
        } else {
            None
        };
        if let Some(group) = g {
            let range = group.start..group.end;
            if group.after_mask & (AFTER_SQUARES | AFTER_ARROWS) != 0 {
                emit_graphics_range(
                    &mut self.parts,
                    &self.entries,
                    &self.payload_bytes,
                    [range.clone(), 0..0],
                );
            }
            if group.after_mask & AFTER_MEDAL != 0 {
                emit_medals_range(&mut self.parts, &self.entries, [range.clone(), 0..0]);
            }
        }
        if !self.evp.is_empty() {
            let part = self.parts.push(Sep::None);
            part.token = true;
            part.text.extend_from_slice(&self.evp);
        }
        if let Some(group) = g {
            let range = group.start..group.end;
            if group.before_mask & BEFORE_TRAINING != 0 {
                emit_training_range(
                    &mut self.parts,
                    &self.entries,
                    &self.payload_bytes,
                    range.clone(),
                );
            }
            if group.before_mask & BEFORE_TEXT != 0 {
                emit_texts_range(
                    &mut self.parts,
                    &self.entries,
                    &self.payload_bytes,
                    &mut self.text_order_scratch,
                    &mut self.decode_scratch,
                    range.clone(),
                    true,
                    true,
                );
            }
            if group.after_mask & (AFTER_TEXT | AFTER_QUOTATION) != 0 {
                emit_texts_range(
                    &mut self.parts,
                    &self.entries,
                    &self.payload_bytes,
                    &mut self.text_order_scratch,
                    &mut self.decode_scratch,
                    range,
                    false,
                    true,
                );
            }
        }
        emit_comment(out, &self.parts, b"", b" ");
    }

    /// Look up the group index for `(stored_idx, pgn_idx)` in O(1).
    #[inline(always)]
    pub(crate) fn group_for(&self, stored: u32, pgn: u32) -> Option<u32> {
        let idx = match self.mode {
            AnnotationIndexMode::StoredOrder => stored,
            AnnotationIndexMode::EmissionOrder => pgn,
        } as usize;
        let g = *self.pos_map.get(idx)?;
        if g == GROUP_NONE { None } else { Some(g) }
    }

    /// Whether there are any past-end annotations (`position >= total_plies`).
    #[inline(always)]
    pub(crate) fn has_past(&self) -> bool {
        (self.past_group_start as usize) < self.groups.len()
    }

    /// Emit before-move annotations for group `gidx`.
    #[inline]
    pub(crate) fn emit_before(&mut self, gidx: u32, out: &mut Vec<u8>) {
        let group = self.groups[gidx as usize];
        if group.before_mask == 0 {
            return;
        }
        self.parts.clear();
        let range = group.start..group.end;
        if group.before_mask & BEFORE_TRAINING != 0 {
            emit_training_range(
                &mut self.parts,
                &self.entries,
                &self.payload_bytes,
                range.clone(),
            );
        }
        if group.before_mask & BEFORE_TEXT != 0 {
            emit_texts_range(
                &mut self.parts,
                &self.entries,
                &self.payload_bytes,
                &mut self.text_order_scratch,
                &mut self.decode_scratch,
                range,
                true,
                false,
            );
        }
        emit_comment(out, &self.parts, b"", b" ");
    }

    /// Emit after-move annotations for group `gidx` and optional past-end annotations
    /// (when this move is the mainline's last move).
    #[inline]
    pub(crate) fn emit_after(&mut self, gidx: Option<u32>, include_past: bool, out: &mut Vec<u8>) {
        let past_present = include_past && self.has_past();
        if !past_present {
            let Some(gi) = gidx else {
                return;
            };
            let group = self.groups[gi as usize];
            let mask = group.after_mask & !AFTER_TRAINING;
            if mask == 0 {
                return;
            }
            let own_range = group.start..group.end;
            // Ultra-hot fast path: NAG-only move (>70% of annotated moves).
            if mask == AFTER_SYMBOLS {
                emit_nags_slice(
                    out,
                    &self.entries[own_range.start as usize..own_range.end as usize],
                );
                return;
            }
            if mask & AFTER_SYMBOLS != 0 {
                emit_nags_slice(
                    out,
                    &self.entries[own_range.start as usize..own_range.end as usize],
                );
            }
            let comment_mask = mask & !AFTER_SYMBOLS;
            if comment_mask == 0 {
                return;
            }
            self.parts.clear();
            if comment_mask & AFTER_EVAL != 0 {
                emit_evals_range(&mut self.parts, &self.entries, [own_range.clone(), 0..0]);
            }
            if comment_mask & AFTER_TIME != 0 {
                emit_times_range(&mut self.parts, &self.entries, [own_range.clone(), 0..0]);
            }
            if comment_mask & (AFTER_SQUARES | AFTER_ARROWS) != 0 {
                emit_graphics_range(
                    &mut self.parts,
                    &self.entries,
                    &self.payload_bytes,
                    [own_range.clone(), 0..0],
                );
            }
            if comment_mask & AFTER_MEDAL != 0 {
                emit_medals_range(&mut self.parts, &self.entries, [own_range.clone(), 0..0]);
            }
            if comment_mask & (AFTER_TEXT | AFTER_QUOTATION) != 0 {
                emit_texts_range(
                    &mut self.parts,
                    &self.entries,
                    &self.payload_bytes,
                    &mut self.text_order_scratch,
                    &mut self.decode_scratch,
                    own_range,
                    false,
                    false,
                );
            }
            emit_comment(out, &self.parts, b" ", b"");
            return;
        }

        // General path merging own + past-end annotations.
        let own_range = gidx.map_or(0..0, |gi| {
            let g = self.groups[gi as usize];
            g.start..g.end
        });
        let past_start_idx = self.past_group_start as usize;
        let past_entry_range = self.groups[past_start_idx].start..self.entries.len() as u32;

        emit_nags_slice(
            out,
            &self.entries[own_range.start as usize..own_range.end as usize],
        );
        emit_nags_slice(
            out,
            &self.entries[past_entry_range.start as usize..past_entry_range.end as usize],
        );

        self.parts.clear();
        emit_evals_range(
            &mut self.parts,
            &self.entries,
            [own_range.clone(), past_entry_range.clone()],
        );
        emit_times_range(
            &mut self.parts,
            &self.entries,
            [own_range.clone(), past_entry_range.clone()],
        );
        emit_graphics_range(
            &mut self.parts,
            &self.entries,
            &self.payload_bytes,
            [own_range.clone(), past_entry_range.clone()],
        );
        emit_medals_range(
            &mut self.parts,
            &self.entries,
            [own_range.clone(), past_entry_range.clone()],
        );
        if own_range.start < own_range.end {
            emit_texts_range(
                &mut self.parts,
                &self.entries,
                &self.payload_bytes,
                &mut self.text_order_scratch,
                &mut self.decode_scratch,
                own_range,
                false,
                false,
            );
        }
        // Past-end texts per distinct position: before-texts first, then after-texts.
        let num_groups = self.groups.len();
        for gi in past_start_idx..num_groups {
            let pg = self.groups[gi];
            let pr = pg.start..pg.end;
            if pg.before_mask & BEFORE_TEXT != 0 {
                emit_texts_range(
                    &mut self.parts,
                    &self.entries,
                    &self.payload_bytes,
                    &mut self.text_order_scratch,
                    &mut self.decode_scratch,
                    pr.clone(),
                    true,
                    false,
                );
            }
            if pg.after_mask & (AFTER_TEXT | AFTER_QUOTATION) != 0 {
                emit_texts_range(
                    &mut self.parts,
                    &self.entries,
                    &self.payload_bytes,
                    &mut self.text_order_scratch,
                    &mut self.decode_scratch,
                    pr,
                    false,
                    false,
                );
            }
        }
        emit_comment(out, &self.parts, b" ", b"");

        // Any before-move training questions past the final move are emitted after it.
        let mut any_training = false;
        let mark_len = out.len();
        out.push(b' ');
        for e in &self.entries[past_entry_range.start as usize..past_entry_range.end as usize] {
            if let EntryKind::Training(span) = e.kind {
                let bytes =
                    &self.payload_bytes[span.start as usize..(span.start + span.len) as usize];
                out.push(b'{');
                out.extend_from_slice(bytes);
                out.extend_from_slice(b"} ");
                any_training = true;
            }
        }
        if !any_training {
            out.truncate(mark_len);
        }
    }
}

#[inline(always)]
fn push_u8_bytes(out: &mut Vec<u8>, n: u8) {
    if n >= 100 {
        out.push(b'0' + n / 100);
        let rem = n % 100;
        out.push(b'0' + rem / 10);
        out.push(b'0' + rem % 10);
    } else if n >= 10 {
        out.push(b'0' + n / 10);
        out.push(b'0' + n % 10);
    } else {
        out.push(b'0' + n);
    }
}

#[inline(always)]
pub(crate) fn push_u64_bytes(out: &mut Vec<u8>, mut n: u64) {
    let mut digits = [0u8; 20];
    let mut i = digits.len();
    loop {
        i -= 1;
        digits[i] = b'0' + (n % 10) as u8;
        n /= 10;
        if n == 0 {
            break;
        }
    }
    out.extend_from_slice(&digits[i..]);
}

#[inline(always)]
fn push_i64_bytes(out: &mut Vec<u8>, n: i64) {
    if n < 0 {
        out.push(b'-');
        push_u64_bytes(out, n.unsigned_abs());
    } else {
        push_u64_bytes(out, n as u64);
    }
}

#[inline(always)]
fn push_two_bytes(out: &mut Vec<u8>, n: u8) {
    out.push(b'0' + n / 10);
    out.push(b'0' + n % 10);
}

#[inline]
fn emit_nags_slice(out: &mut Vec<u8>, entries: &[Entry]) {
    for e in entries {
        if let EntryKind::Symbols {
            prefix,
            on_move,
            on_position,
        } = e.kind
        {
            // ChessBase order: prefix, on_move, on_position.
            for nag in [prefix, on_move, on_position] {
                if nag != 0 {
                    out.extend_from_slice(b" $");
                    push_u8_bytes(out, nag);
                }
            }
        }
    }
}

fn emit_evals_range(parts: &mut Parts, entries: &[Entry], ranges: [std::ops::Range<u32>; 2]) {
    for r in ranges {
        for e in &entries[r.start as usize..r.end as usize] {
            if let EntryKind::Eval { score, depth } = e.kind {
                let part = parts.push(Sep::None);
                part.token = true;
                part.text.extend_from_slice(b"[%eval ");
                push_i64_bytes(&mut part.text, i64::from(score));
                part.text.push(b',');
                push_i64_bytes(&mut part.text, i64::from(depth));
                part.text.push(b']');
            }
        }
    }
}

fn emit_times_range(parts: &mut Parts, entries: &[Entry], ranges: [std::ops::Range<u32>; 2]) {
    for r in ranges {
        for e in &entries[r.start as usize..r.end as usize] {
            if let EntryKind::TimeSpent {
                hours,
                minutes,
                seconds,
                hundredths,
            } = e.kind
            {
                let part = parts.push(Sep::Space);
                part.token = true;
                part.text.extend_from_slice(b"[%emt ");
                push_u64_bytes(&mut part.text, u64::from(hours));
                part.text.push(b':');
                push_two_bytes(&mut part.text, minutes);
                part.text.push(b':');
                push_two_bytes(&mut part.text, seconds);
                if hundredths != 0 {
                    part.text.push(b'.');
                    push_two_bytes(&mut part.text, hundredths);
                }
                part.text.push(b']');
            }
        }
    }
}

fn emit_medals_range(parts: &mut Parts, entries: &[Entry], ranges: [std::ops::Range<u32>; 2]) {
    for r in ranges {
        for e in &entries[r.start as usize..r.end as usize] {
            if let EntryKind::Medal(bits) = e.kind {
                let part = parts.push(Sep::None);
                part.token = true;
                part.text.extend_from_slice(b"[%mdl ");
                push_u64_bytes(&mut part.text, u64::from(bits));
                part.text.push(b']');
            }
        }
    }
}

#[inline]
fn colour_byte(c: u8) -> Option<u8> {
    match c {
        2 => Some(b'G'),
        3 => Some(b'Y'),
        4 => Some(b'R'),
        7 => Some(b'B'),
        8 => Some(b'C'),
        9 => Some(b'O'),
        _ => None,
    }
}

#[inline]
fn push_cb_square_name(out: &mut Vec<u8>, n: u8) {
    if !(1..=64).contains(&n) {
        return;
    }
    let idx = n - 1;
    out.push(b'a' + idx / 8);
    out.push(b'1' + idx % 8);
}

fn emit_graphics_range(
    parts: &mut Parts,
    entries: &[Entry],
    payload: &[u8],
    ranges: [std::ops::Range<u32>; 2],
) {
    let slot_at = parts.as_slice().len();
    let part = parts.push(Sep::None);
    part.token = true;
    let mut sq_marks = 0usize;
    for r in &ranges {
        for e in &entries[r.start as usize..r.end as usize] {
            if let EntryKind::Squares(span) = e.kind {
                let data = &payload[span.start as usize..(span.start + span.len) as usize];
                for pair in data.chunks_exact(2) {
                    let Some(col) = colour_byte(pair[0]) else {
                        continue;
                    };
                    let buf = &mut parts.get_mut(slot_at).text;
                    if sq_marks == 0 {
                        buf.extend_from_slice(b"[%csl ");
                    } else {
                        buf.push(b',');
                    }
                    buf.push(col);
                    push_cb_square_name(buf, pair[1]);
                    sq_marks += 1;
                }
            }
        }
    }
    if sq_marks > 0 {
        parts.get_mut(slot_at).text.push(b']');
    }

    // Append `[%cal ...]` directly into the same token slot (avoids any clone).
    let mut ar_marks = 0usize;
    for r in &ranges {
        for e in &entries[r.start as usize..r.end as usize] {
            if let EntryKind::Arrows(span) = e.kind {
                let data = &payload[span.start as usize..(span.start + span.len) as usize];
                for triple in data.chunks_exact(3) {
                    let Some(col) = colour_byte(triple[0]) else {
                        continue;
                    };
                    let buf = &mut parts.get_mut(slot_at).text;
                    if ar_marks == 0 {
                        buf.extend_from_slice(b"[%cal ");
                    } else {
                        buf.push(b',');
                    }
                    buf.push(col);
                    push_cb_square_name(buf, triple[1]);
                    push_cb_square_name(buf, triple[2]);
                    ar_marks += 1;
                }
            }
        }
    }
    if ar_marks > 0 {
        parts.get_mut(slot_at).text.push(b']');
    } else if sq_marks == 0 {
        parts.remove(slot_at);
    }
}

fn emit_training_range(
    parts: &mut Parts,
    entries: &[Entry],
    payload: &[u8],
    range: std::ops::Range<u32>,
) {
    for e in &entries[range.start as usize..range.end as usize] {
        if let EntryKind::Training(span) = e.kind {
            let part = parts.push(Sep::Space);
            part.token = true;
            part.text
                .extend_from_slice(&payload[span.start as usize..(span.start + span.len) as usize]);
        }
    }
}

fn same_words(a: &[u8], b: &[u8]) -> bool {
    let mut a = a
        .iter()
        .copied()
        .filter(|c| c.is_ascii_alphanumeric() || !c.is_ascii());
    let mut b = b
        .iter()
        .copied()
        .filter(|c| c.is_ascii_alphanumeric() || !c.is_ascii());
    loop {
        match (a.next(), b.next()) {
            (Some(x), Some(y)) if x.eq_ignore_ascii_case(&y) => {}
            (None, None) => return true,
            _ => return false,
        }
    }
}

#[inline]
fn write_key(language: u16) -> i32 {
    if language == LANGUAGE_ANY {
        -1
    } else {
        i32::from(language)
    }
}

fn raw_mixed_text(bytes: &[u8]) -> bool {
    let Err(error) = std::str::from_utf8(bytes) else {
        return false;
    };
    bytes
        .iter()
        .position(|&b| b >= 0x80)
        .is_some_and(|at| error.valid_up_to() > at)
}

#[allow(clippy::too_many_arguments)]
fn emit_texts_range(
    parts: &mut Parts,
    entries: &[Entry],
    payload: &[u8],
    order_scratch: &mut Vec<(i32, u32)>,
    decode_scratch: &mut String,
    range: std::ops::Range<u32>,
    before: bool,
    is_game: bool,
) {
    let slice = &entries[range.start as usize..range.end as usize];
    let mut count = 0usize;
    let mut ordered = true;
    let mut prev = i32::MIN;
    let mut has_any = false;
    let mut has_quote = false;
    let mut seen_languages = 0u128;
    let mut before_languages = 0u128;
    let mut after_languages = 0u128;
    let mut last_language = u16::MAX;
    let mut interleaved = false;
    let mut other = false;
    let mut any_text: Option<&[u8]> = None;
    let mut other_texts = [&[][..]; 8];
    let mut other_count = 0usize;
    let mut raw_comment = false;
    let mut group_code_page = false;

    for e in slice {
        match e.kind {
            EntryKind::Text {
                before: b,
                language,
                span,
            } => {
                let text = &payload[span.start as usize..(span.start + span.len) as usize];
                raw_comment |= raw_mixed_text(text);
                group_code_page |= std::str::from_utf8(text).is_err();
                let bit = 1u128 << (language & 127);
                if language != LANGUAGE_ANY {
                    if b == before {
                        before_languages |= bit;
                    } else {
                        after_languages |= bit;
                    }
                }
                if language != last_language {
                    interleaved |= seen_languages & bit != 0;
                    seen_languages |= bit;
                    last_language = language;
                }
                if b != before {
                    other = true;
                    continue;
                }
                let key = write_key(language);
                has_any |= key == -1;
                if language != LANGUAGE_ANY {
                    if other_count < other_texts.len() {
                        other_texts[other_count] = text;
                        other_count += 1;
                    }
                } else if any_text.is_none() {
                    any_text = Some(text);
                }
                ordered &= key >= prev;
                prev = key;
                count += 1;
            }
            EntryKind::Quotation(_) if !before => has_quote = true,
            _ => {}
        }
    }

    let duplicate = any_text.is_some_and(|any| {
        other_texts[..other_count]
            .iter()
            .any(|&t| same_words(any, t))
    });
    let record = if is_game {
        has_any
    } else {
        interleaved || (other && duplicate && before_languages & !after_languages != 0)
    };
    let any_first = has_any && !(!is_game && record && duplicate);
    let diag_04 = !raw_comment && group_code_page;

    let write_one = |parts: &mut Parts, decode_scratch: &mut String, entry: &Entry| match entry.kind
    {
        EntryKind::Text { span, .. } => {
            let text = &payload[span.start as usize..(span.start + span.len) as usize];
            let part = parts.push(Sep::Space);
            clean_into(&mut part.text, decode_scratch, text, diag_04, raw_comment);
        }
        EntryKind::Quotation(span) => {
            let qbytes = &payload[span.start as usize..(span.start + span.len) as usize];
            let part = parts.push(Sep::Semicolon);
            part.text.extend_from_slice(qbytes);
            part.raw = true;
        }
        _ => {}
    };

    let fast = count <= 1 || (record && !any_first) || (!record && ordered);
    if fast && !has_quote {
        for e in slice {
            if let EntryKind::Text { before: b, .. } = e.kind
                && b == before
            {
                write_one(parts, decode_scratch, e);
            }
        }
        return;
    }

    order_scratch.clear();
    for (idx, e) in slice.iter().enumerate() {
        match e.kind {
            EntryKind::Text {
                before: b,
                language,
                ..
            } if b == before => {
                let key = write_key(language);
                order_scratch.push((if record { key.min(0) } else { key }, idx as u32));
            }
            EntryKind::Quotation(_) if !before => {
                order_scratch.push((QUOTATION_KEY, idx as u32));
            }
            _ => {}
        }
    }
    order_scratch.sort_by_key(|&(key, _)| key);
    for &(_, idx) in order_scratch.iter() {
        write_one(parts, decode_scratch, &slice[idx as usize]);
    }
}

#[inline]
fn blank_bytes(bytes: &[u8]) -> bool {
    bytes.iter().all(|&b| matches!(b, b' ' | b'\r' | b'\n'))
}

#[inline]
fn flush_spaces(out: &mut Vec<u8>, pending: &mut usize) {
    let n = *pending;
    if n == 0 {
        return;
    }
    *pending = 0;
    let count = n.div_ceil(2);
    if count == 1 {
        out.push(b' ');
    } else {
        out.resize(out.len() + count, b' ');
    }
}

/// Emit `{parts}` between `pre` and `post` using bulk byte-slice copies for
/// non-space runs (UTF-8 safe because `0x20` never appears inside multi-byte sequences).
fn emit_comment(out: &mut Vec<u8>, parts: &Parts, pre: &[u8], post: &[u8]) -> bool {
    if parts.as_slice().iter().all(|p| blank_bytes(&p.text)) {
        return false;
    }
    let start_len = out.len();
    out.extend_from_slice(pre);
    out.push(b'{');
    let mut pending = 0usize;
    let mut emitted = false;
    let mut first = true;
    let mut prev_token = false;

    for part in parts.as_slice() {
        if blank_bytes(&part.text) {
            continue;
        }
        if !first {
            match part.sep {
                Sep::None => {}
                Sep::Space => {
                    if prev_token {
                        pending = 1;
                    } else {
                        pending += 1;
                    }
                }
                Sep::Semicolon => {
                    flush_spaces(out, &mut pending);
                    out.push(b';');
                }
            }
        }
        first = false;
        let was_token = prev_token;
        prev_token = part.token;
        if part.raw {
            flush_spaces(out, &mut pending);
            if emitted {
                out.extend_from_slice(&part.text);
            } else {
                let s = std::str::from_utf8(&part.text).unwrap_or("");
                let trimmed = s.trim_start();
                out.extend_from_slice(trimmed.as_bytes());
                emitted = !trimmed.is_empty();
            }
            pending = 0;
            continue;
        }
        let bytes = part.text.as_slice();
        let mut i = 0usize;
        if was_token {
            while i < bytes.len() && bytes[i] == b' ' {
                i += 1;
            }
        }
        while i < bytes.len() {
            if bytes[i] == b' ' {
                let s0 = i;
                while i < bytes.len() && bytes[i] == b' ' {
                    i += 1;
                }
                pending += i - s0;
                continue;
            }
            if !emitted {
                pending = 0;
                emitted = true;
            } else if pending > 0 {
                flush_spaces(out, &mut pending);
            }
            let r0 = i;
            while i < bytes.len() && bytes[i] != b' ' {
                i += 1;
            }
            out.extend_from_slice(&bytes[r0..i]);
        }
    }

    if !emitted {
        out.truncate(start_len);
        return false;
    }
    while out.last() == Some(&b' ') {
        out.pop();
    }
    out.push(b'}');
    out.extend_from_slice(post);
    true
}

fn clean_into(
    out: &mut Vec<u8>,
    decode_scratch: &mut String,
    bytes: &[u8],
    diag_04: bool,
    raw_mixed: bool,
) {
    out.clear();
    match std::str::from_utf8(bytes) {
        Ok(text) => push_clean_text(out, text, diag_04, false),
        Err(_) => {
            decode_scratch.clear();
            let mut rest = bytes;
            while !rest.is_empty() {
                match std::str::from_utf8(rest) {
                    Ok(tail) => {
                        decode_scratch.push_str(tail);
                        break;
                    }
                    Err(e) => {
                        let good = e.valid_up_to();
                        if good > 0 {
                            decode_scratch
                                .push_str(std::str::from_utf8(&rest[..good]).expect("valid UTF-8"));
                        }
                        let bad = e
                            .error_len()
                            .unwrap_or(rest.len() - good)
                            .min(rest.len() - good);
                        for &b in &rest[good..good + bad] {
                            decode_scratch.push(cp1252_char(b));
                        }
                        rest = &rest[good + bad..];
                    }
                }
            }
            let code_page = !raw_mixed;
            push_clean_text(out, decode_scratch, diag_04, code_page);
        }
    }
}

#[inline]
const fn plain_comment_byte(b: u8) -> bool {
    b > b' ' && b < 0x7f && b != b'{' && b != b'}'
}

fn push_clean_text(out: &mut Vec<u8>, text: &str, diag_04: bool, code_page: bool) {
    if blank_bytes(text.as_bytes()) {
        return;
    }
    let bytes = text.as_bytes();
    let mut at = 0usize;
    let mut char_buf = [0u8; 4];
    while at < bytes.len() {
        let run = at;
        while at < bytes.len() && plain_comment_byte(bytes[at]) {
            at += 1;
        }
        if at > run {
            out.extend_from_slice(&bytes[run..at]);
            continue;
        }
        let b = bytes[at];
        if b < 0x80 {
            at += 1;
            if diag_04 && b == 0x04 {
                out.extend_from_slice(b"[#]");
                continue;
            }
            match b {
                b'{' => out.push(b'('),
                b'}' => out.push(b')'),
                b'\t' => out.push(b'\t'),
                b' ' | b'\r' | b'\n' => out.push(b' '),
                _ => out.push(b),
            }
            continue;
        }
        let c = text[at..].chars().next().expect("valid UTF-8 boundary");
        at += c.len_utf8();
        if (code_page && c == DIAGRAM) || c == '\u{e005}' {
            out.extend_from_slice(b"[#]");
            continue;
        }
        let mapped = if code_page { export_char(c) } else { c };
        out.extend_from_slice(mapped.encode_utf8(&mut char_buf).as_bytes());
    }
}

/// ChessBase CP1252-to-PUA export character table.
#[inline]
pub fn export_char(c: char) -> char {
    match c {
        '\u{a2}' => '\u{e024}',   // ¢ king
        '\u{a3}' => '\u{e025}',   // £ queen
        '\u{a4}' => '\u{e028}',   // ¤ knight
        '\u{a5}' => '\u{e027}',   // ¥ bishop
        '\u{a6}' => '\u{e026}',   // ¦ rook
        '\u{a7}' => '\u{e029}',   // § pawn
        '\u{aa}' => '\u{e01b}',   // ª
        '\u{ab}' => '\u{e00e}',   // «
        '\u{ac}' => '\u{e01f}',   // ¬
        '\u{ad}' => '\u{e001}',   // soft hyphen
        '\u{ae}' => '\u{e002}',   // ®
        '\u{af}' => '\u{e003}',   // ¯
        '\u{b0}' => '\u{e000}',   // °
        '\u{a9}' => '\u{e000}',   // ©
        '\u{b1}' => '\u{e00a}',   // ±
        '\u{2022}' => '\u{e02a}', // •
        '\u{b2}' => '\u{e02f}',   // ²
        '\u{b3}' => '\u{e02e}',   // ³
        '\u{b5}' => '\u{e01a}',   // µ
        '\u{b9}' => '\u{e020}',   // ¹
        '\u{ba}' => '\u{e004}',   // º
        '\u{bb}' => '\u{e00f}',   // »
        '\u{de}' => '\u{e007}',   // Þ
        '\u{201a}' => '\u{e013}', // ‚
        '\u{201c}' => '\u{e01c}', // “
        '\u{201d}' => '\u{e01e}', // ”
        '\u{201e}' => '\u{e017}', // „
        '\u{2018}' => '\u{e018}', // ‘
        '\u{2019}' => '\u{e019}', // ’
        '\u{2020}' => '\u{e023}', // †
        '\u{2021}' => '\u{e01d}', // ‡
        '\u{2026}' => '\u{e00d}', // …
        '\u{2030}' => '\u{e02d}', // ‰
        '\u{2039}' => '\u{e00b}', // ‹
        '\u{203a}' => '\u{e00c}', // ›
        '\u{2122}' => '\u{e021}', // ™
        '\u{192}' => '\u{e012}',  // ƒ
        '\u{f7}' => '\u{e009}',   // ÷
        '\u{fe}' => '\u{e008}',   // þ
        other => other,
    }
}

fn push_tqu_quoted(out: &mut String, s: &str) {
    out.push('"');
    let mut pending_spaces = 0usize;
    let mut started = false;
    for ch in s.chars() {
        if ch == DIAGRAM || ch == '\u{e005}' {
            for _ in 0..pending_spaces {
                out.push(' ');
            }
            pending_spaces = 0;
            out.push_str("[#]");
            started = true;
            continue;
        }
        let ch = match ch {
            '"' => '\'',
            '{' | '[' => '(',
            '}' | ']' => ')',
            '\u{00a0}' => ' ',
            c if c.is_control() => ' ',
            other => export_char(other),
        };
        if ch == ' ' {
            if started {
                pending_spaces += 1;
            }
            continue;
        }
        for _ in 0..pending_spaces {
            out.push(' ');
        }
        pending_spaces = 0;
        out.push(ch);
        started = true;
    }
    out.push('"');
}

fn find_lang_text<'a>(entries: &'a [NativeLocalizedText<'a>], lang: u16) -> Option<&'a str> {
    entries.iter().find(|e| e.language == lang).map(|e| e.text)
}

fn push_u64_str(out: &mut String, mut n: u64) {
    let mut digits = [0u8; 20];
    let mut i = digits.len();
    loop {
        i -= 1;
        digits[i] = b'0' + (n % 10) as u8;
        n /= 10;
        if n == 0 {
            break;
        }
    }
    let s = std::str::from_utf8(&digits[i..]).expect("ASCII digits");
    out.push_str(s);
}

fn write_tqu_tag(
    out: &mut String,
    spec: &NativeTrainingSpec<'_>,
    langs: &mut Vec<(u16, &'static str)>,
) {
    langs.clear();
    let mut add_lang = |lang: u16| {
        if let Some(code) = cb_pgn_language_code(lang)
            && !langs.iter().any(|&(l, _)| l == lang)
        {
            langs.push((lang, code));
        }
    };
    for e in spec.questions {
        add_lang(e.language);
    }
    if spec.questions.is_empty() {
        for e in spec.hints1 {
            add_lang(e.language);
        }
        for e in spec.hints2 {
            add_lang(e.language);
        }
        for sol in spec.solutions {
            for e in sol.choices {
                add_lang(e.language);
            }
            for e in sol.feedback {
                add_lang(e.language);
            }
        }
    }
    if langs.is_empty() {
        langs.push((LANGUAGE_ENGLISH, "En"));
    } else {
        langs.sort_by_key(|&(l, _)| l);
    }

    out.push_str("[%tqu ");
    let mut first_field = true;
    for &(lang, code) in langs.iter() {
        if !first_field {
            out.push(',');
        }
        first_field = false;
        push_tqu_quoted(out, code);
        out.push(',');
        push_tqu_quoted(out, find_lang_text(spec.questions, lang).unwrap_or(""));
        out.push(',');
        push_tqu_quoted(out, find_lang_text(spec.hints1, lang).unwrap_or(""));
        out.push(',');
        push_tqu_quoted(out, find_lang_text(spec.hints2, lang).unwrap_or(""));
        for sol in spec.solutions {
            out.push(',');
            if spec.is_multiple_choice {
                let choice = find_lang_text(sol.choices, lang)
                    .or_else(|| sol.choices.first().map(|c| c.text))
                    .unwrap_or("");
                push_tqu_quoted(out, choice);
            } else {
                push_tqu_quoted(out, sol.move_uci);
            }
            out.push(',');
            let fb = find_lang_text(sol.feedback, lang)
                .or_else(|| {
                    sol.feedback
                        .iter()
                        .find(|f| cb_pgn_language_code(f.language).is_some())
                        .map(|f| f.text)
                })
                .unwrap_or("");
            push_tqu_quoted(out, fb);
            out.push(',');
            push_u64_str(out, u64::from(sol.points));
        }
    }
    out.push(']');
}
