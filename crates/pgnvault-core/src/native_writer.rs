// Copyright (c) 2026 ForcePly / PgnVault contributors
// Selectively adapted from cbvault 0.7.0 (`crates/cbvault/src/pgn/mod.rs`,
// commit 39bddee01a6045bf4784da4d42662327d44fe536, MIT License) and its MIT-era
// ancestor oschess-cb-bridge (`ca9e8f8e4389edd6430f02a14b33ff53552bcadc`,
// `bffebfc498d52b4e4631aed32b2f8e8194d125ff`, "Copyright (c) 2026 the
// oschess-cb-bridge contributors", MIT License).
// Modified for PgnVault: standalone general-purpose native borrowed PGN writer
// over `gigachess =0.6.1` with statically dispatched profiles, fused direct
// mainline emission with zero-replay branch pivot, direct-to-Vec<u8> atomic
// output, explicit resource budgets, and streaming canonical native emission.

//! Reusable high-performance native PGN emission over borrowed decoded data.
//!
//! PgnVault exposes three distinct output contracts:
//! 1. **Original-byte passthrough** ([`crate::writer::PassthroughWriter`]) for
//!    retained PGN source bytes.
//! 2. **Canonical Edwards 1994 serialization** ([`crate::writer::CanonicalWriter`]
//!    and [`CanonicalMovetextEmitter`]) for normalized, line-wrapped, strict PGN.
//! 3. **ChessBase-compatible native serialization** ([`NativePgnWriter`]) for
//!    direct emission from GigaChess-backed native producers (such as CBVault,
//!    ScidVault, or PlyByte) without intermediate owning `Game` materialization,
//!    intermediate PGN text, or duplicate chess replay.
//!
//! ## Trusted-source precondition
//!
//! Producers driving [`FusedChessBaseSink` / `TreeChessBaseSink`] (`play` + `played`) MUST supply
//! legal, already-checked `gigachess::Board` before/after positions whose
//! cached `checkers` bitboard is maintained (e.g. via `Board::play` or
//! `Board::play_checkered`). Passing an unchecked or stale-checkers position
//! violates the SAN disambiguation and check/mate suffix invariants.
//! For producers that prefer checked replay inside the writer, see
//! [`CanonicalMovetextEmitter`].

use std::fmt;
use std::io::{self, Write};

use gigachess::san::{San, check_mate_suffix, move_to_san_body};
use gigachess::{Board, Color, Move};

use crate::chessbase_comments::{AnnotationIndexMode, NativeAnnotationArena, push_u64_bytes};
use crate::writer::CanonicalWriterConfig;

const NONE: u32 = u32::MAX;

/// Distinguishes PgnVault's three output serialization contracts.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum NativeOutputProfile {
    /// Verbatim original PGN bytes (only valid when original PGN source exists).
    OriginalPassthrough,
    /// Strict Edwards 1994 canonical PGN (STR order, `\\`/`\"` tag escaping,
    /// `$N` NAGs, strict comment validation, line wrapping).
    Canonical,
    /// ChessBase-compatible native PGN export matching pinned CBVault 0.7.0 bytes.
    ChessBaseCompatible,
}

/// Explicit per-record resource bounds for native PGN emission.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NativeEmissionBudget {
    /// Maximum move nodes allowed in a single game's move tree.
    pub max_nodes: usize,
    /// Maximum nested variation depth allowed.
    pub max_variation_depth: usize,
    /// Maximum annotation items allowed in a single game.
    pub max_annotations: usize,
    /// Maximum annotation payload bytes allowed in a single game.
    pub max_annotation_bytes: usize,
    /// Maximum serialized bytes allowed for a single PGN record.
    pub max_record_bytes: usize,
}

impl Default for NativeEmissionBudget {
    fn default() -> Self {
        Self {
            max_nodes: 2_000_000,
            max_variation_depth: 1024,
            max_annotations: 1_000_000,
            max_annotation_bytes: 64 << 20,
            max_record_bytes: 128 << 20,
        }
    }
}

/// Typed errors returned by native PGN emission.
#[derive(Debug)]
pub enum NativeEmissionError {
    /// A configured per-record resource limit was exceeded.
    BudgetExceeded(&'static str),
    /// Input violates canonical PGN representation constraints (e.g. NUL/CR/LF
    /// in tags, `}` or CRLF in comments, invalid tag name, or illegal move).
    InvalidCanonical(String),
    /// Native tag head, name, line ending, UTF-8, or value cannot be faithfully
    /// represented under the selected [`CheckedTagPolicy`].
    InvalidTag(String),
    /// Underlying I/O error when writing to a [`Write`] sink.
    Io(io::Error),
}

impl fmt::Display for NativeEmissionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::BudgetExceeded(dim) => write!(f, "native PGN emission budget exceeded: {dim}"),
            Self::InvalidCanonical(msg) => write!(f, "invalid canonical PGN content: {msg}"),
            Self::InvalidTag(msg) => write!(f, "invalid native PGN tag: {msg}"),
            Self::Io(err) => write!(f, "{err}"),
        }
    }
}

impl std::error::Error for NativeEmissionError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io(e) => Some(e),
            _ => None,
        }
    }
}

impl From<io::Error> for NativeEmissionError {
    fn from(e: io::Error) -> Self {
        Self::Io(e)
    }
}

/// Policy governing checked native PGN tag emission (`harden-native-pgn-tag-fidelity`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CheckedTagPolicy {
    /// Strict Edwards 1994 tag rules: rejects NUL, CR, LF, DEL, and all ASCII
    /// control bytes (`0x00..=0x1f`, `0x7f`); escapes `\\` and `"`.
    StrictCanonical,
    /// ChessBase-compatible checked tag emission: rejects NUL, CR, LF, DEL, and
    /// non-tab ASCII control bytes (`0x00..=0x08`, `0x0b..=0x1f`, `0x7f`);
    /// escapes `\\`, `"`, `[`, and `]` while mapping PUA figurines
    /// `U+E024..=U+E029` to `K/Q/R/B/N/P`. Escaping literal backslashes
    /// ensures interior and terminal backslashes always close the quoted tag
    /// cleanly and round-trip without producing an unclosed tag.
    ChessBaseChecked,
}

#[inline]
fn validate_tag_head(head: &[u8]) -> Result<(), NativeEmissionError> {
    if head.len() < 4 || head[0] != b'[' || !head.ends_with(b" \"") {
        return Err(NativeEmissionError::InvalidTag(
            "PGN tag head must have form `[Name \"`".into(),
        ));
    }
    let name_bytes = &head[1..head.len() - 2];
    let name = std::str::from_utf8(name_bytes)
        .map_err(|_| NativeEmissionError::InvalidTag("PGN tag head is not valid UTF-8".into()))?;
    validate_canonical_tag_name(name).map_err(|e| NativeEmissionError::InvalidTag(e.to_string()))
}

#[inline]
fn validate_line_ending(nl: &[u8]) -> Result<(), NativeEmissionError> {
    if nl == b"\n" || nl == b"\r\n" {
        Ok(())
    } else {
        Err(NativeEmissionError::InvalidTag(
            "PGN tag line ending must be LF or CRLF".into(),
        ))
    }
}

#[inline]
fn validate_checked_tag_value(
    value: &str,
    policy: CheckedTagPolicy,
) -> Result<(), NativeEmissionError> {
    let bytes = value.as_bytes();
    for (idx, &b) in bytes.iter().enumerate() {
        if b == 0 {
            return Err(NativeEmissionError::InvalidTag(format!(
                "PGN tag value contains NUL byte at offset {idx}"
            )));
        }
        if b == b'\n' || b == b'\r' {
            return Err(NativeEmissionError::InvalidTag(format!(
                "PGN tag value contains line break byte 0x{b:02x} at offset {idx}"
            )));
        }
        match policy {
            CheckedTagPolicy::StrictCanonical => {
                if b < 0x20 || b == 0x7f {
                    return Err(NativeEmissionError::InvalidTag(format!(
                        "PGN tag value contains ASCII control byte 0x{b:02x} at offset {idx}"
                    )));
                }
            }
            CheckedTagPolicy::ChessBaseChecked => {
                if (b < 0x20 && b != b'\t') || b == 0x7f {
                    return Err(NativeEmissionError::InvalidTag(format!(
                        "PGN tag value contains ASCII control byte 0x{b:02x} at offset {idx}"
                    )));
                }
            }
        }
    }
    Ok(())
}

#[inline]
fn escape_checked_value_into(
    out: &mut Vec<u8>,
    text: &str,
    policy: CheckedTagPolicy,
    legacy_fidelity: bool,
    followed_by_comma: bool,
) {
    let bytes = text.as_bytes();
    let needs_escape = match policy {
        CheckedTagPolicy::StrictCanonical => bytes.iter().any(|&b| matches!(b, b'\\' | b'"')),
        CheckedTagPolicy::ChessBaseChecked => bytes
            .iter()
            .any(|&b| matches!(b, b'\\' | b'"' | b'[' | b']') || b == 0xee),
    };
    if !needs_escape {
        out.extend_from_slice(bytes);
        return;
    }
    match policy {
        CheckedTagPolicy::StrictCanonical => {
            for &b in bytes {
                if b == b'\\' || b == b'"' {
                    out.push(b'\\');
                }
                out.push(b);
            }
        }
        CheckedTagPolicy::ChessBaseChecked if legacy_fidelity => {
            escape_legacy_fidelity_into(out, text, followed_by_comma);
        }
        CheckedTagPolicy::ChessBaseChecked => {
            let mut char_buf = [0u8; 4];
            for c in text.chars() {
                if let Some(letter) = chessbase_figurine(c) {
                    out.push(letter);
                    continue;
                }
                if matches!(c, '\\' | '"' | '[' | ']') {
                    out.push(b'\\');
                }
                out.extend_from_slice(c.encode_utf8(&mut char_buf).as_bytes());
            }
        }
    }
}

/// Emit a styled value fragment. A single backslash followed by ordinary
/// content survives the shared lexer and Edwards unescaper as a literal pair.
/// Multiple literal slashes, the closing quote, and generated style escapes
/// require doubling the literal run; the latter are then escaped separately.
/// A player surname followed by ", " has an ordinary following byte even when
/// its source fragment ends in a slash.
fn escape_legacy_fidelity_into(out: &mut Vec<u8>, text: &str, followed_by_comma: bool) {
    let bytes = text.as_bytes();
    let mut chars = text.char_indices().peekable();
    let mut copied = 0;
    while let Some((i, c)) = chars.next() {
        if c == '\\' {
            let mut end = i + 1;
            while let Some(&(j, '\\')) = chars.peek() {
                chars.next();
                end = j + 1;
            }
            let ordinary_next = match chars.peek() {
                Some(&(_, next)) => !matches!(next, '"' | '[' | ']'),
                None => followed_by_comma,
            };
            if end == i + 1 && ordinary_next {
                continue;
            }
            out.extend_from_slice(&bytes[copied..i]);
            for _ in i..end {
                out.extend_from_slice(b"\\\\");
            }
            copied = end;
        } else if matches!(c, '"' | '[' | ']') {
            out.extend_from_slice(&bytes[copied..i]);
            out.push(b'\\');
            copied = i;
        } else if let Some(letter) = chessbase_figurine(c) {
            out.extend_from_slice(&bytes[copied..i]);
            out.push(letter);
            copied = i + c.len_utf8();
        }
    }
    out.extend_from_slice(&bytes[copied..]);
}

/// Fast, zero-allocation ChessBase-compatible PGN tag writer over `&mut Vec<u8>`.
///
/// Every method appends valid UTF-8 directly into the caller's byte buffer with
/// no intermediate `String` or `core::fmt` overhead.
pub struct ChessBaseTagWriter<'a> {
    out: &'a mut Vec<u8>,
}

impl<'a> ChessBaseTagWriter<'a> {
    /// Wrap a target byte buffer for ChessBase-compatible tag emission.
    #[inline]
    pub fn new(out: &'a mut Vec<u8>) -> Self {
        Self { out }
    }

    /// Borrow the underlying byte buffer.
    #[inline]
    pub fn buffer(&mut self) -> &mut Vec<u8> {
        self.out
    }

    /// Write `[<head><value>"]\n` verbatim (`head` is e.g. `b"[Date \""`).
    #[inline]
    pub fn push_raw_tag(&mut self, head: &[u8], value: &str) {
        self.out.extend_from_slice(head);
        self.out.extend_from_slice(value.as_bytes());
        self.out.extend_from_slice(b"\"]\n");
    }

    /// Write `[<head><ascii_bytes>"]\n` verbatim for ASCII byte slices.
    #[inline]
    pub fn push_ascii_tag(&mut self, head: &[u8], value: &[u8]) {
        self.out.extend_from_slice(head);
        self.out.extend_from_slice(value);
        self.out.extend_from_slice(b"\"]\n");
    }

    /// Write `[<head><escaped_value>"]\n` with ChessBase escaping (`\"`, `\[`, `\]`,
    /// and ChessBase PUA figurines `U+E024..=U+E029` -> `K/Q/R/B/N/P`).
    #[inline]
    pub fn push_escaped_tag(&mut self, head: &[u8], value: &str) {
        self.out.extend_from_slice(head);
        escape_chessbase_tag_into(self.out, value);
        self.out.extend_from_slice(b"\"]\n");
    }

    /// Write `[<head><u32>"]\n` using inline decimal formatting.
    #[inline]
    pub fn push_u32_tag(&mut self, head: &[u8], value: u32) {
        self.out.extend_from_slice(head);
        push_u32_bytes(self.out, value);
        self.out.extend_from_slice(b"\"]\n");
    }

    /// Write `[<head><u64>"]\n` using inline decimal formatting.
    #[inline]
    pub fn push_u64_tag(&mut self, head: &[u8], value: u64) {
        self.out.extend_from_slice(head);
        push_u64_bytes(self.out, value);
        self.out.extend_from_slice(b"\"]\n");
    }

    /// Write `[<head>h:mm:ss"]\n` using inline decimal formatting.
    #[inline]
    pub fn push_clock_tag(&mut self, head: &[u8], hours: u32, minutes: u8, seconds: u8) {
        self.out.extend_from_slice(head);
        push_u32_bytes(self.out, hours);
        self.out.push(b':');
        self.out.push(b'0' + minutes / 10);
        self.out.push(b'0' + minutes % 10);
        self.out.push(b':');
        self.out.push(b'0' + seconds / 10);
        self.out.push(b'0' + seconds % 10);
        self.out.extend_from_slice(b"\"]\n");
    }

    /// Write `[Round "<round>[.<subround>]"]\n` matching ChessBase export rules.
    #[inline]
    pub fn push_round_tag(&mut self, round: i32, subround: i32) {
        self.out.extend_from_slice(b"[Round \"");
        if round > 0 {
            push_u32_bytes(self.out, round as u32);
        } else {
            self.out.push(b'?');
        }
        if subround > 0 {
            self.out.push(b'.');
            push_u32_bytes(self.out, subround as u32);
        }
        self.out.extend_from_slice(b"\"]\n");
    }

    /// Write `[<head>Last, First[.]"]\n` matching ChessBase player name and
    /// uppercase-initials dot rules.
    #[inline]
    pub fn push_player_tag(&mut self, head: &[u8], player: Option<(&str, &str)>) {
        self.out.extend_from_slice(head);
        match player {
            Some((last, first)) => {
                escape_chessbase_tag_into(self.out, last);
                if !first.is_empty() {
                    self.out.extend_from_slice(b", ");
                    escape_chessbase_tag_into(self.out, first);
                    let trimmed = first.trim();
                    if (1..=2).contains(&first.len())
                        && !trimmed.is_empty()
                        && trimmed
                            .bytes()
                            .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit())
                    {
                        self.out.push(b'.');
                    }
                } else if last.is_empty() {
                    self.out.push(b'?');
                }
            }
            None => self.out.push(b'?'),
        }
        self.out.extend_from_slice(b"\"]\n");
    }

    /// Write the blank line terminating the tag section.
    #[inline]
    pub fn finish_tags(&mut self) {
        self.out.push(b'\n');
    }

    /// Checked variant of [`Self::push_raw_tag`] with atomic rollback on error.
    ///
    /// Validates `head`, rejects control bytes per `policy`, and rejects raw
    /// `"` or `\\` bytes that would break the quoted tag boundary without escaping.
    pub fn try_push_raw_tag(
        &mut self,
        head: &[u8],
        value: &str,
        policy: CheckedTagPolicy,
    ) -> Result<(), NativeEmissionError> {
        let start_len = self.out.len();
        let res = (|| {
            validate_tag_head(head)?;
            validate_checked_tag_value(value, policy)?;
            if value.as_bytes().iter().any(|&b| b == b'"' || b == b'\\') {
                return Err(NativeEmissionError::InvalidTag(
                    "raw tag value contains unescaped quote or backslash; use try_push_escaped_tag"
                        .into(),
                ));
            }
            self.out.extend_from_slice(head);
            self.out.extend_from_slice(value.as_bytes());
            self.out.extend_from_slice(b"\"]\n");
            Ok(())
        })();
        if res.is_err() {
            self.out.truncate(start_len);
        }
        res
    }

    /// Checked variant of [`Self::push_ascii_tag`] with atomic rollback on error.
    pub fn try_push_ascii_tag(
        &mut self,
        head: &[u8],
        value: &[u8],
        policy: CheckedTagPolicy,
    ) -> Result<(), NativeEmissionError> {
        let start_len = self.out.len();
        let res = (|| {
            validate_tag_head(head)?;
            let text = std::str::from_utf8(value).map_err(|_| {
                NativeEmissionError::InvalidTag("ASCII tag value is not valid UTF-8".into())
            })?;
            if !value.is_ascii() {
                return Err(NativeEmissionError::InvalidTag(
                    "ASCII tag value contains non-ASCII byte".into(),
                ));
            }
            validate_checked_tag_value(text, policy)?;
            if value.iter().any(|&b| b == b'"' || b == b'\\') {
                return Err(NativeEmissionError::InvalidTag(
                    "ASCII tag value contains unescaped quote or backslash".into(),
                ));
            }
            self.out.extend_from_slice(head);
            self.out.extend_from_slice(value);
            self.out.extend_from_slice(b"\"]\n");
            Ok(())
        })();
        if res.is_err() {
            self.out.truncate(start_len);
        }
        res
    }

    /// Checked variant of [`Self::push_escaped_tag`] with atomic rollback on error.
    pub fn try_push_escaped_tag(
        &mut self,
        head: &[u8],
        value: &str,
        policy: CheckedTagPolicy,
    ) -> Result<(), NativeEmissionError> {
        self.try_push_escaped_tag_impl(head, value, policy, false)
    }

    /// Checked historical styled tag value that preserves valid historical ChessBase bytes.
    /// Repairs malformed/lossy literal backslash sequences; bracket escapes
    /// and PUA-to-letter styling remain intentional. Uses ChessBase control rules.
    #[inline]
    pub fn try_push_legacy_escaped_tag(
        &mut self,
        head: &[u8],
        value: &str,
    ) -> Result<(), NativeEmissionError> {
        self.try_push_escaped_tag_impl(head, value, CheckedTagPolicy::ChessBaseChecked, true)
    }

    #[inline]
    fn try_push_escaped_tag_impl(
        &mut self,
        head: &[u8],
        value: &str,
        policy: CheckedTagPolicy,
        legacy_fidelity: bool,
    ) -> Result<(), NativeEmissionError> {
        let start_len = self.out.len();
        let res = (|| {
            validate_tag_head(head)?;
            validate_checked_tag_value(value, policy)?;
            self.out.extend_from_slice(head);
            escape_checked_value_into(self.out, value, policy, legacy_fidelity, false);
            self.out.extend_from_slice(b"\"]\n");
            Ok(())
        })();
        if res.is_err() {
            self.out.truncate(start_len);
        }
        res
    }

    /// Checked variant of [`Self::push_player_tag`] with atomic rollback on error.
    pub fn try_push_player_tag(
        &mut self,
        head: &[u8],
        player: Option<(&str, &str)>,
        policy: CheckedTagPolicy,
    ) -> Result<(), NativeEmissionError> {
        self.try_push_player_tag_impl(head, player, policy, false)
    }

    /// Checked historical styled player name that preserves valid historical ChessBase bytes.
    /// Repairs malformed/lossy literal backslash sequences; bracket escapes
    /// and PUA-to-letter styling remain intentional. Uses ChessBase control rules.
    #[inline]
    pub fn try_push_legacy_player_tag(
        &mut self,
        head: &[u8],
        player: Option<(&str, &str)>,
    ) -> Result<(), NativeEmissionError> {
        self.try_push_player_tag_impl(head, player, CheckedTagPolicy::ChessBaseChecked, true)
    }

    #[inline]
    fn try_push_player_tag_impl(
        &mut self,
        head: &[u8],
        player: Option<(&str, &str)>,
        policy: CheckedTagPolicy,
        legacy_fidelity: bool,
    ) -> Result<(), NativeEmissionError> {
        let start_len = self.out.len();
        let res = (|| {
            validate_tag_head(head)?;
            if let Some((last, first)) = player {
                validate_checked_tag_value(last, policy)?;
                validate_checked_tag_value(first, policy)?;
            }
            self.out.extend_from_slice(head);
            match player {
                Some((last, first)) => {
                    escape_checked_value_into(
                        self.out,
                        last,
                        policy,
                        legacy_fidelity,
                        !first.is_empty(),
                    );
                    if !first.is_empty() {
                        self.out.extend_from_slice(b", ");
                        escape_checked_value_into(self.out, first, policy, legacy_fidelity, false);
                        let trimmed = first.trim();
                        if (1..=2).contains(&first.len())
                            && !trimmed.is_empty()
                            && trimmed
                                .bytes()
                                .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit())
                        {
                            self.out.push(b'.');
                        }
                    } else if last.is_empty() {
                        self.out.push(b'?');
                    }
                }
                None => self.out.push(b'?'),
            }
            self.out.extend_from_slice(b"\"]\n");
            Ok(())
        })();
        if res.is_err() {
            self.out.truncate(start_len);
        }
        res
    }

    /// Checked tag emission from untrusted tag name, value, and line ending (`\n` or `\r\n`)
    /// with atomic rollback on error.
    pub fn try_push_tag_checked(
        &mut self,
        name: &str,
        value: &str,
        nl: &[u8],
        policy: CheckedTagPolicy,
    ) -> Result<(), NativeEmissionError> {
        self.try_push_tag_checked_impl(name, value, nl, policy, false)
    }

    /// Checked historical styled named tag that preserves valid historical ChessBase bytes.
    /// Repairs malformed/lossy literal backslash sequences; bracket escapes
    /// and PUA-to-letter styling remain intentional. Uses ChessBase control rules.
    #[inline]
    pub fn try_push_legacy_tag_checked(
        &mut self,
        name: &str,
        value: &str,
        nl: &[u8],
    ) -> Result<(), NativeEmissionError> {
        self.try_push_tag_checked_impl(name, value, nl, CheckedTagPolicy::ChessBaseChecked, true)
    }

    #[inline]
    fn try_push_tag_checked_impl(
        &mut self,
        name: &str,
        value: &str,
        nl: &[u8],
        policy: CheckedTagPolicy,
        legacy_fidelity: bool,
    ) -> Result<(), NativeEmissionError> {
        let start_len = self.out.len();
        let res = (|| {
            validate_canonical_tag_name(name)
                .map_err(|e| NativeEmissionError::InvalidTag(e.to_string()))?;
            validate_line_ending(nl)?;
            validate_checked_tag_value(value, policy)?;
            self.out.push(b'[');
            self.out.extend_from_slice(name.as_bytes());
            self.out.extend_from_slice(b" \"");
            escape_checked_value_into(self.out, value, policy, legacy_fidelity, false);
            self.out.extend_from_slice(b"\"]");
            self.out.extend_from_slice(nl);
            Ok(())
        })();
        if res.is_err() {
            self.out.truncate(start_len);
        }
        res
    }

    /// Checked tag emission from untrusted raw value bytes (validates UTF-8 first)
    /// with atomic rollback on error.
    pub fn try_push_tag_bytes_checked(
        &mut self,
        name: &str,
        raw_value: &[u8],
        nl: &[u8],
        policy: CheckedTagPolicy,
    ) -> Result<(), NativeEmissionError> {
        self.try_push_tag_bytes_checked_impl(name, raw_value, nl, policy, false)
    }

    /// UTF-8 validated byte input for historical styled checked tag emission.
    #[inline]
    pub fn try_push_legacy_tag_bytes_checked(
        &mut self,
        name: &str,
        raw_value: &[u8],
        nl: &[u8],
    ) -> Result<(), NativeEmissionError> {
        self.try_push_tag_bytes_checked_impl(
            name,
            raw_value,
            nl,
            CheckedTagPolicy::ChessBaseChecked,
            true,
        )
    }

    #[inline]
    fn try_push_tag_bytes_checked_impl(
        &mut self,
        name: &str,
        raw_value: &[u8],
        nl: &[u8],
        policy: CheckedTagPolicy,
        legacy_fidelity: bool,
    ) -> Result<(), NativeEmissionError> {
        let value = std::str::from_utf8(raw_value).map_err(|e| {
            NativeEmissionError::InvalidTag(format!(
                "PGN tag value is not valid UTF-8 at byte {}",
                e.valid_up_to()
            ))
        })?;
        self.try_push_tag_checked_impl(name, value, nl, policy, legacy_fidelity)
    }
}

/// ChessBase PGN tag escaping directly into a byte buffer: escapes `"`, `[`, `]`,
/// and converts ChessBase PUA figurines `U+E024..=U+E029` to `K/Q/R/B/N/P`.
#[inline]
pub fn escape_chessbase_tag_into(out: &mut Vec<u8>, text: &str) {
    let bytes = text.as_bytes();
    if !bytes
        .iter()
        .any(|&b| b == b'"' || b == b'[' || b == b']' || b == 0xee)
    {
        out.extend_from_slice(bytes);
        return;
    }
    let mut char_buf = [0u8; 4];
    for c in text.chars() {
        if let Some(letter) = chessbase_figurine(c) {
            out.push(letter);
            continue;
        }
        if c == '"' || c == '[' || c == ']' {
            out.push(b'\\');
        }
        out.extend_from_slice(c.encode_utf8(&mut char_buf).as_bytes());
    }
}

#[inline]
fn chessbase_figurine(c: char) -> Option<u8> {
    match c {
        '\u{e024}' => Some(b'K'),
        '\u{e025}' => Some(b'Q'),
        '\u{e026}' => Some(b'R'),
        '\u{e027}' => Some(b'B'),
        '\u{e028}' => Some(b'N'),
        '\u{e029}' => Some(b'P'),
        _ => None,
    }
}

#[inline(always)]
pub(crate) fn push_u32_bytes(out: &mut Vec<u8>, mut n: u32) {
    if n < 10 {
        out.push(b'0' + n as u8);
        return;
    }
    if n < 100 {
        out.push(b'0' + (n / 10) as u8);
        out.push(b'0' + (n % 10) as u8);
        return;
    }
    let mut digits = [0u8; 10];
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
fn push_move_number_bytes(out: &mut Vec<u8>, fullmove: u16, white: bool) {
    if fullmove < 10 {
        out.push(b'0' + fullmove as u8);
    } else if fullmove < 100 {
        out.push(b'0' + (fullmove / 10) as u8);
        out.push(b'0' + (fullmove % 10) as u8);
    } else {
        push_u32_bytes(out, u32::from(fullmove));
    }
    if white {
        out.extend_from_slice(b". ");
    } else {
        out.extend_from_slice(b"... ");
    }
}

/// Compact move-tree node for games with variations or move-level annotations.
#[derive(Debug)]
struct Node {
    first_child: u32,
    last_child: u32,
    next_sibling: u32,
    fullmove: u16,
    san: San,
    white: bool,
}

#[derive(Debug)]
enum EmitStep {
    Line { node: u32, force_number: bool },
    Alternatives { main: u32, alt: u32 },
    Close,
}

#[derive(Debug)]
struct MoveTree {
    nodes: Vec<Node>,
    cur: u32,
    parent_of_last: u32,
    branches: Vec<u32>,
    steps: Vec<EmitStep>,
    suffix_pending: bool,
    root_is_game_start: bool,
    budget_exceeded: Option<&'static str>,
}

impl Default for MoveTree {
    fn default() -> Self {
        Self::new()
    }
}

impl MoveTree {
    fn new() -> Self {
        Self {
            nodes: vec![Node {
                first_child: NONE,
                last_child: NONE,
                next_sibling: NONE,
                fullmove: 0,
                san: San::new(),
                white: true,
            }],
            cur: 0,
            parent_of_last: 0,
            branches: Vec::new(),
            steps: Vec::new(),
            suffix_pending: false,
            root_is_game_start: true,
            budget_exceeded: None,
        }
    }

    #[inline]
    fn clear(&mut self) {
        self.nodes.truncate(1);
        self.nodes[0].first_child = NONE;
        self.nodes[0].last_child = NONE;
        self.nodes[0].next_sibling = NONE;
        self.nodes[0].fullmove = 0;
        self.nodes[0].white = true;
        self.cur = 0;
        self.parent_of_last = 0;
        self.branches.clear();
        self.suffix_pending = false;
        self.root_is_game_start = true;
        self.budget_exceeded = None;
    }

    /// Seed the tree when transitioning from fused direct mainline emission at the
    /// game's first `branch()` without replaying any already-emitted move.
    #[inline]
    fn init_pivot(
        &mut self,
        root_is_game_start: bool,
        prev_fullmove: u16,
        prev_white: bool,
        cur_fullmove: u16,
        cur_white: bool,
    ) {
        self.nodes.truncate(1);
        self.nodes[0].fullmove = prev_fullmove;
        self.nodes[0].white = prev_white;
        self.nodes[0].first_child = 1;
        self.nodes[0].last_child = 1;
        self.nodes[0].next_sibling = NONE;
        self.nodes.push(Node {
            first_child: NONE,
            last_child: NONE,
            next_sibling: NONE,
            fullmove: cur_fullmove,
            san: San::new(),
            white: cur_white,
        });
        self.cur = 1;
        self.parent_of_last = 0;
        self.branches.clear();
        self.branches.push(0);
        self.suffix_pending = false;
        self.root_is_game_start = root_is_game_start;
        self.budget_exceeded = None;
    }

    #[inline]
    fn capacity(&self) -> usize {
        self.nodes.capacity() * std::mem::size_of::<Node>()
            + self.branches.capacity() * std::mem::size_of::<u32>()
            + self.steps.capacity() * std::mem::size_of::<EmitStep>()
    }

    #[inline]
    fn main_line_last(&self) -> Option<u32> {
        let mut n = self.nodes.first()?.first_child;
        while n != NONE {
            let node = self.nodes.get(n as usize)?;
            if node.first_child == NONE {
                return Some(n - 1);
            }
            n = node.first_child;
        }
        None
    }

    #[inline(always)]
    fn play(&mut self, before: &Board, mv: Move, max_nodes: usize) {
        if self.budget_exceeded.is_some() {
            return;
        }
        if self.nodes.len() > max_nodes {
            self.budget_exceeded = Some("max_nodes");
            return;
        }
        let mut san = San::new();
        self.suffix_pending = false;
        match move_to_san_body(before, mv) {
            Some(body) => {
                san = body;
                self.suffix_pending = !mv.is_null();
            }
            None => san.push_str("??"),
        }
        let white = before.turn() == Color::White;
        let parent = &self.nodes[self.cur as usize];
        let fullmove = if self.cur == 0 && self.root_is_game_start {
            before.fullmove_number()
        } else if white {
            parent.fullmove.saturating_add(u16::from(!parent.white))
        } else {
            parent.fullmove
        };
        let id = self.nodes.len() as u32;
        self.nodes.push(Node {
            first_child: NONE,
            last_child: NONE,
            next_sibling: NONE,
            fullmove,
            san,
            white,
        });
        let cur = self.cur as usize;
        match self.nodes[cur].last_child {
            NONE => self.nodes[cur].first_child = id,
            last => self.nodes[last as usize].next_sibling = id,
        }
        self.nodes[cur].last_child = id;
        self.parent_of_last = self.cur;
        self.cur = id;
    }

    #[inline(always)]
    fn played(&mut self, after: &Board) {
        if self.suffix_pending
            && after.in_check()
            && let Some(c) = check_mate_suffix(after)
        {
            let cur = self.cur as usize;
            self.nodes[cur].san.push(c);
        }
    }

    #[inline(always)]
    fn branch(&mut self, max_depth: usize) {
        if self.branches.len() >= max_depth {
            self.budget_exceeded = Some("max_variation_depth");
            return;
        }
        self.branches.push(self.parent_of_last);
    }

    #[inline(always)]
    fn resume(&mut self) {
        self.cur = self.branches.pop().unwrap_or(0);
    }

    #[inline(always)]
    fn write_move_bare(out: &mut Vec<u8>, node: &Node, force_number: bool) {
        if node.white || force_number {
            push_move_number_bytes(out, node.fullmove, node.white);
        }
        out.extend_from_slice(node.san.as_bytes());
    }

    /// Emit the unannotated tree starting either from root (0) or from a fused branch
    /// pivot (`from_pivot == true`, where node 1 was already written to `out`).
    fn emit_bare(&mut self, out: &mut Vec<u8>, from_pivot: bool) {
        use EmitStep::*;
        let nodes = &self.nodes;
        let steps = &mut self.steps;
        steps.clear();
        if from_pivot {
            let alt = nodes[1].next_sibling;
            if alt != NONE {
                steps.push(Alternatives { main: 1, alt });
            } else {
                steps.push(Line {
                    node: 1,
                    force_number: true,
                });
            }
        } else {
            steps.push(Line {
                node: 0,
                force_number: true,
            });
        }
        while let Some(step) = steps.pop() {
            match step {
                Line {
                    mut node,
                    mut force_number,
                } => loop {
                    let main = nodes[node as usize].first_child;
                    if main == NONE {
                        break;
                    }
                    Self::write_move_bare(out, &nodes[main as usize], force_number);
                    out.push(b' ');
                    let alt = nodes[main as usize].next_sibling;
                    if alt != NONE {
                        steps.push(Alternatives { main, alt });
                        break;
                    }
                    node = main;
                    force_number = false;
                },
                Alternatives { main, alt } => {
                    if alt == NONE {
                        steps.push(Line {
                            node: main,
                            force_number: true,
                        });
                    } else {
                        steps.push(Alternatives {
                            main,
                            alt: nodes[alt as usize].next_sibling,
                        });
                        steps.push(Close);
                        out.push(b'(');
                        Self::write_move_bare(out, &nodes[alt as usize], true);
                        out.push(b' ');
                        steps.push(Line {
                            node: alt,
                            force_number: false,
                        });
                    }
                }
                Close => {
                    if out.last() == Some(&b' ') {
                        out.pop();
                    }
                    out.extend_from_slice(b") ");
                }
            }
        }
    }

    /// Emit an annotated tree using O(1) lookup into `annotations`.
    fn emit_annotated(&mut self, annotations: &mut NativeAnnotationArena, out: &mut Vec<u8>) {
        use EmitStep::*;
        let last_main = self.main_line_last();
        let nodes = &self.nodes;
        let steps = &mut self.steps;
        let mut pgn_order = 0u32;

        #[inline(always)]
        fn write_one(
            nodes: &[Node],
            annotations: &mut NativeAnnotationArena,
            out: &mut Vec<u8>,
            n: u32,
            force_number: bool,
            last_main: Option<u32>,
            pgn_order: &mut u32,
        ) {
            let stored = n - 1;
            let pgn = *pgn_order;
            *pgn_order += 1;
            let gidx = annotations.group_for(stored, pgn);
            if let Some(gi) = gidx {
                annotations.emit_before(gi, out);
            }
            MoveTree::write_move_bare(out, &nodes[n as usize], force_number);
            let include_past = last_main == Some(stored);
            if gidx.is_some() || include_past {
                annotations.emit_after(gidx, include_past, out);
            }
            out.push(b' ');
        }

        steps.clear();
        steps.push(Line {
            node: 0,
            force_number: true,
        });
        while let Some(step) = steps.pop() {
            match step {
                Line {
                    mut node,
                    mut force_number,
                } => loop {
                    let main = nodes[node as usize].first_child;
                    if main == NONE {
                        break;
                    }
                    write_one(
                        nodes,
                        annotations,
                        out,
                        main,
                        force_number,
                        last_main,
                        &mut pgn_order,
                    );
                    let alt = nodes[main as usize].next_sibling;
                    if alt != NONE {
                        steps.push(Alternatives { main, alt });
                        break;
                    }
                    node = main;
                    force_number = false;
                },
                Alternatives { main, alt } => {
                    if alt == NONE {
                        steps.push(Line {
                            node: main,
                            force_number: true,
                        });
                    } else {
                        steps.push(Alternatives {
                            main,
                            alt: nodes[alt as usize].next_sibling,
                        });
                        steps.push(Close);
                        out.push(b'(');
                        write_one(
                            nodes,
                            annotations,
                            out,
                            alt,
                            true,
                            last_main,
                            &mut pgn_order,
                        );
                        steps.push(Line {
                            node: alt,
                            force_number: false,
                        });
                    }
                }
                Close => {
                    if out.last() == Some(&b' ') {
                        out.pop();
                    }
                    out.extend_from_slice(b") ");
                }
            }
        }
    }
}

/// Reusable per-worker native PGN writer supporting ChessBase-compatible emission.
///
/// Holds all per-game scratch buffers (`MoveTree`, `NativeAnnotationArena`,
/// reusable movetext and game output buffers). One `NativePgnWriter` per worker
/// thread guarantees bounded memory and zero per-game heap allocations after warm-up.
#[derive(Debug)]
pub struct NativePgnWriter {
    tree: MoveTree,
    annotations: NativeAnnotationArena,
    movetext_scratch: Vec<u8>,
    game_scratch: Vec<u8>,
    budget: NativeEmissionBudget,
}

impl Default for NativePgnWriter {
    fn default() -> Self {
        Self::new()
    }
}

impl NativePgnWriter {
    /// Create a new reusable writer with default per-record budgets.
    pub fn new() -> Self {
        Self::with_budget(NativeEmissionBudget::default())
    }

    /// Create a new reusable writer with explicit resource limits.
    pub fn with_budget(budget: NativeEmissionBudget) -> Self {
        Self {
            tree: MoveTree::new(),
            annotations: NativeAnnotationArena::new(),
            movetext_scratch: Vec::new(),
            game_scratch: Vec::new(),
            budget,
        }
    }

    /// Active per-record resource limits.
    #[inline]
    pub fn budget(&self) -> NativeEmissionBudget {
        self.budget
    }

    /// High-water memory footprint in bytes retained for reuse across games.
    pub fn capacity(&self) -> usize {
        self.tree.capacity()
            + self.annotations.capacity()
            + self.movetext_scratch.capacity()
            + self.game_scratch.capacity()
    }

    /// Clear and borrow the reusable [`NativeAnnotationArena`] for staging the
    /// next game's decoded annotations in a single pass.
    #[inline]
    pub fn clear_annotations(&mut self) -> &mut NativeAnnotationArena {
        self.annotations.clear(
            self.budget.max_annotations,
            self.budget.max_annotation_bytes,
        );
        &mut self.annotations
    }

    /// Borrow the currently staged [`NativeAnnotationArena`].
    #[inline]
    pub fn annotations(&self) -> &NativeAnnotationArena {
        &self.annotations
    }

    /// Mutably borrow the currently staged [`NativeAnnotationArena`].
    #[inline]
    pub fn annotations_mut(&mut self) -> &mut NativeAnnotationArena {
        &mut self.annotations
    }

    /// Borrow the internal reusable `game_scratch` buffer (cleared first) for
    /// callers writing to an `io::Write` sink rather than a `Vec<u8>`.
    #[inline]
    pub fn clear_game_scratch(&mut self) -> &mut Vec<u8> {
        self.game_scratch.clear();
        &mut self.game_scratch
    }

    /// Begin a fused direct mainline movetext emission directly into `out`.
    ///
    /// Use this fast path whenever `self.annotations().has_move_annotations() == false`.
    /// Every mainline move is formatted directly into `out` during the walk with
    /// zero intermediate `Node` construction and zero second-pass traversal; if a
    /// variation occurs (`on_branch`), it seamlessly pivots to the internal `MoveTree`
    /// without replaying any move.
    #[inline]
    pub fn begin_fused_movetext<'w, 'o>(
        &'w mut self,
        out: &'o mut Vec<u8>,
    ) -> FusedChessBaseSink<'w, 'o> {
        let start_len = out.len();
        FusedChessBaseSink {
            tree: &mut self.tree,
            out,
            start_len,
            budget: self.budget,
            prev_fullmove: 0,
            prev_white: true,
            cur_fullmove: 0,
            cur_white: true,
            plies: 0,
            suffix_pending: false,
            in_tree: false,
            budget_exceeded: None,
        }
    }

    /// Begin a fused direct mainline movetext emission into `self.movetext_scratch`
    /// (for games where tags depend on `total_plies`, e.g. `gui_tags == true` or
    /// non-standard starts with `total_plies == 0`, while still avoiding `MoveTree`
    /// construction on unannotated mainline-only games).
    #[inline]
    pub fn begin_fused_into_scratch(&mut self) -> FusedChessBaseSink<'_, '_> {
        self.movetext_scratch.clear();
        let start_len = 0;
        FusedChessBaseSink {
            tree: &mut self.tree,
            out: &mut self.movetext_scratch,
            start_len,
            budget: self.budget,
            prev_fullmove: 0,
            prev_white: true,
            cur_fullmove: 0,
            cur_white: true,
            plies: 0,
            suffix_pending: false,
            in_tree: false,
            budget_exceeded: None,
        }
    }

    /// Access the movetext rendered by [`Self::begin_fused_into_scratch`].
    #[inline]
    pub fn movetext_scratch(&self) -> &[u8] {
        &self.movetext_scratch
    }

    /// Begin a full-tree capture sink for games that have move-level annotations.
    #[inline]
    pub fn begin_tree_capture(&mut self) -> TreeChessBaseSink<'_> {
        self.tree.clear();
        TreeChessBaseSink {
            tree: &mut self.tree,
            budget: self.budget,
            plies: 0,
        }
    }

    /// Emit the captured move tree together with staged annotations directly into `out`.
    pub fn emit_captured_tree(
        &mut self,
        out: &mut Vec<u8>,
        total_plies: u32,
        mode: AnnotationIndexMode,
    ) -> Result<(), NativeEmissionError> {
        if let Some(dim) = self.tree.budget_exceeded {
            return Err(NativeEmissionError::BudgetExceeded(dim));
        }
        if self.annotations.is_budget_exceeded() {
            return Err(NativeEmissionError::BudgetExceeded("max_annotations"));
        }
        let start_len = out.len();
        if self.annotations.is_empty() {
            self.tree.emit_bare(out, false);
        } else {
            self.annotations.finalize(total_plies, mode);
            self.annotations.emit_game_comment(out);
            self.tree.emit_annotated(&mut self.annotations, out);
        }
        if out.len() - start_len > self.budget.max_record_bytes {
            out.truncate(start_len);
            return Err(NativeEmissionError::BudgetExceeded("max_record_bytes"));
        }
        Ok(())
    }

    /// Append the result token and terminating blank line (`\n\n`) directly to `out`.
    #[inline]
    pub fn finish_result_bytes(out: &mut Vec<u8>, result_str: &str) {
        out.extend_from_slice(result_str.as_bytes());
        out.extend_from_slice(b"\n\n");
    }

    /// Splice `[PlyCount "0"]\n` immediately before the tag-section blank line at
    /// `blank_line_idx` (where `out[blank_line_idx] == b'\n'`) when a zero-ply
    /// game wrote standard tags directly before walking.
    #[inline]
    pub fn patch_zero_ply_tag(out: &mut Vec<u8>, blank_line_idx: usize) {
        const PLY_ZERO: &[u8] = b"[PlyCount \"0\"]\n";
        let old_len = out.len();
        out.resize(old_len + PLY_ZERO.len(), 0);
        out.copy_within(blank_line_idx..old_len, blank_line_idx + PLY_ZERO.len());
        out[blank_line_idx..blank_line_idx + PLY_ZERO.len()].copy_from_slice(PLY_ZERO);
    }

    /// Convenience helper: render a game via closure into `self.game_scratch` and
    /// flush once to `out: &mut impl Write` (zero partial bytes on error).
    pub fn write_atomic_to<W: Write, E>(
        &mut self,
        out: &mut W,
        render: impl FnOnce(&mut NativePgnWriter, &mut Vec<u8>) -> Result<(), E>,
    ) -> Result<(), E>
    where
        E: From<io::Error>,
    {
        let mut buf = std::mem::take(&mut self.game_scratch);
        buf.clear();
        let res = render(self, &mut buf);
        let write_res = if res.is_ok() {
            out.write_all(&buf).map_err(E::from)
        } else {
            Ok(())
        };
        self.game_scratch = buf;
        res?;
        write_res
    }
}

/// Statically dispatched fused mainline move emitter with zero-replay branch pivot.
pub struct FusedChessBaseSink<'w, 'o> {
    tree: &'w mut MoveTree,
    out: &'o mut Vec<u8>,
    start_len: usize,
    budget: NativeEmissionBudget,
    prev_fullmove: u16,
    prev_white: bool,
    cur_fullmove: u16,
    cur_white: bool,
    plies: u32,
    suffix_pending: bool,
    in_tree: bool,
    budget_exceeded: Option<&'static str>,
}

impl FusedChessBaseSink<'_, '_> {
    /// Report a legal move BEFORE making it on `before`.
    #[inline(always)]
    pub fn on_move_before(&mut self, before: &Board, mv: Move) {
        if self.in_tree {
            self.plies = self.plies.saturating_add(1);
            self.tree.play(before, mv, self.budget.max_nodes);
            return;
        }
        if self.budget_exceeded.is_some() {
            return;
        }
        if (self.plies as usize) >= self.budget.max_nodes {
            self.budget_exceeded = Some("max_nodes");
            return;
        }
        let white = before.turn() == Color::White;
        let fullmove = if self.plies == 0 {
            let fm = before.fullmove_number();
            push_move_number_bytes(self.out, fm, white);
            fm
        } else if white {
            let fm = self.cur_fullmove.saturating_add(u16::from(!self.cur_white));
            push_move_number_bytes(self.out, fm, true);
            fm
        } else {
            self.cur_fullmove
        };
        self.prev_fullmove = self.cur_fullmove;
        self.prev_white = self.cur_white;
        self.cur_fullmove = fullmove;
        self.cur_white = white;
        self.plies += 1;

        self.suffix_pending = false;
        match move_to_san_body(before, mv) {
            Some(body) => {
                self.out.extend_from_slice(body.as_bytes());
                self.suffix_pending = !mv.is_null();
            }
            None => self.out.extend_from_slice(b"??"),
        }
    }

    /// Report the checked position `after` (with maintained `checkers` cache)
    /// immediately after the move reported to [`Self::on_move_before`].
    #[inline(always)]
    pub fn on_move_after(&mut self, after: &Board) {
        if self.in_tree {
            self.tree.played(after);
            return;
        }
        if self.budget_exceeded.is_some() {
            return;
        }
        if self.suffix_pending
            && after.in_check()
            && let Some(c) = check_mate_suffix(after)
        {
            self.out.push(c as u8);
        }
        self.out.push(b' ');
    }

    /// Report that the just-played move opens a variation (alternative sibling).
    #[inline]
    pub fn on_branch(&mut self) {
        if !self.in_tree {
            self.in_tree = true;
            self.tree.init_pivot(
                self.plies == 1,
                self.prev_fullmove,
                self.prev_white,
                self.cur_fullmove,
                self.cur_white,
            );
        } else {
            self.tree.branch(self.budget.max_variation_depth);
        }
    }

    /// Report that the current line ended and traversal resumes at the latest pending branch.
    #[inline]
    pub fn on_resume(&mut self) {
        if self.in_tree {
            self.tree.resume();
        }
    }

    /// Finish movetext emission (flushing any tree tail if a branch occurred).
    #[inline]
    pub fn finish(self) -> Result<u32, NativeEmissionError> {
        if let Some(dim) = self.budget_exceeded.or(self.tree.budget_exceeded) {
            self.out.truncate(self.start_len);
            return Err(NativeEmissionError::BudgetExceeded(dim));
        }
        if self.in_tree {
            self.tree.emit_bare(self.out, true);
        }
        if self.out.len() - self.start_len > self.budget.max_record_bytes {
            self.out.truncate(self.start_len);
            return Err(NativeEmissionError::BudgetExceeded("max_record_bytes"));
        }
        Ok(self.plies)
    }
}

/// Statically dispatched move-tree capture sink for annotated games.
pub struct TreeChessBaseSink<'w> {
    tree: &'w mut MoveTree,
    budget: NativeEmissionBudget,
    plies: u32,
}

impl TreeChessBaseSink<'_> {
    #[inline(always)]
    pub fn on_move_before(&mut self, before: &Board, mv: Move) {
        self.plies = self.plies.saturating_add(1);
        self.tree.play(before, mv, self.budget.max_nodes);
    }

    #[inline(always)]
    pub fn on_move_after(&mut self, after: &Board) {
        self.tree.played(after);
    }

    #[inline(always)]
    pub fn on_branch(&mut self) {
        self.tree.branch(self.budget.max_variation_depth);
    }

    #[inline(always)]
    pub fn on_resume(&mut self) {
        self.tree.resume();
    }

    #[inline]
    pub fn finish(self) -> Result<u32, NativeEmissionError> {
        if let Some(dim) = self.tree.budget_exceeded {
            return Err(NativeEmissionError::BudgetExceeded(dim));
        }
        Ok(self.plies)
    }
}

// ============================================================================
// Streaming Canonical Edwards 1994 Native Writer (zero intermediate Vec<String>)
// ============================================================================

/// Validate an Edwards 1994 PGN tag name.
pub fn validate_canonical_tag_name(name: &str) -> Result<(), NativeEmissionError> {
    let bytes = name.as_bytes();
    if bytes.is_empty() || !bytes[0].is_ascii_alphanumeric() {
        return Err(NativeEmissionError::InvalidCanonical(format!(
            "invalid PGN tag name `{name}`: must start with ASCII alphanumeric"
        )));
    }
    if !bytes
        .iter()
        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'+' | b'#' | b'=' | b':' | b'-'))
    {
        return Err(NativeEmissionError::InvalidCanonical(format!(
            "invalid PGN tag name `{name}`: contains illegal symbol character"
        )));
    }
    Ok(())
}

/// Append a validated, canonical-escaped tag `[Name "Value"]<nl>` directly into `out`.
pub fn push_canonical_tag_bytes(
    out: &mut Vec<u8>,
    name: &str,
    value: &str,
    nl: &[u8],
) -> Result<(), NativeEmissionError> {
    if value
        .as_bytes()
        .iter()
        .any(|&b| b == 0 || b == b'\n' || b == b'\r')
    {
        return Err(NativeEmissionError::InvalidCanonical(
            "PGN tag value contains NUL or line break characters".into(),
        ));
    }
    out.push(b'[');
    out.extend_from_slice(name.as_bytes());
    out.extend_from_slice(b" \"");
    let bytes = value.as_bytes();
    if !bytes.iter().any(|&b| b == b'\\' || b == b'"') {
        out.extend_from_slice(bytes);
    } else {
        for &b in bytes {
            if b == b'\\' || b == b'"' {
                out.push(b'\\');
            }
            out.push(b);
        }
    }
    out.extend_from_slice(b"\"]");
    out.extend_from_slice(nl);
    Ok(())
}

#[inline]
fn validate_comment_nul(text: &str) -> Result<(), NativeEmissionError> {
    if text.as_bytes().contains(&0) {
        return Err(NativeEmissionError::InvalidCanonical(
            "PGN comment contains NUL byte".into(),
        ));
    }
    Ok(())
}

#[inline]
fn validate_brace_comment_crlf(text: &str) -> Result<(), NativeEmissionError> {
    if text.contains("\r\n") {
        return Err(NativeEmissionError::InvalidCanonical(
            "PGN brace comment contains CRLF which normalizes to LF on reopen; normalize to LF before committing".into(),
        ));
    }
    Ok(())
}

/// Validate a strict canonical PGN brace comment (`}` / NUL / CRLF rejected).
pub fn validate_canonical_comment(text: &str) -> Result<(), NativeEmissionError> {
    validate_comment_nul(text)?;
    if text.contains('}') {
        return Err(NativeEmissionError::InvalidCanonical(
            "PGN brace comment contains unrepresentable `}` delimiter".into(),
        ));
    }
    validate_brace_comment_crlf(text)
}

/// Choose a lossless PGN comment delimiter. Ordinary comments retain brace
/// spelling; a single-line comment containing `}` instead requires semicolon
/// spelling and a mandatory line ending. Splitting multiline comments would
/// change their attachment count and text, so reject them rather than silently
/// rewriting. CR/LF are excluded in semicolon bodies (including trailing CR,
/// which the reader would otherwise discard as part of CRLF).
pub(crate) fn canonical_comment_is_semicolon(text: &str) -> Result<bool, NativeEmissionError> {
    if text.contains('}') {
        if text.bytes().any(|b| matches!(b, 0 | b'\r' | b'\n')) {
            return Err(NativeEmissionError::InvalidCanonical(
                "PGN comment with closing brace requires a single-line NUL-free semicolon body"
                    .into(),
            ));
        }
        Ok(true)
    } else {
        // The delimiter classification already proved that this is a brace
        // body with no closing brace. Reuse the remaining checks once.
        validate_comment_nul(text)?;
        validate_brace_comment_crlf(text)?;
        Ok(false)
    }
}

/// Validate a logical PGN comment, accepting losslessly representable brace or
/// semicolon spelling. The older `validate_canonical_comment` remains the
/// brace-only validator for callers explicitly requesting that delimiter.
pub fn validate_canonical_pgn_comment(text: &str) -> Result<(), NativeEmissionError> {
    canonical_comment_is_semicolon(text).map(|_| ())
}

/// Streaming line-wrapping canonical PGN movetext writer directly over `&mut Vec<u8>`.
///
/// Eliminates the `Vec<String>` token array previously allocated per game in
/// canonical serialization while producing byte-identical Edwards 1994 wrapped output.
pub struct CanonicalMovetextEmitter<'a> {
    out: &'a mut Vec<u8>,
    nl: &'static [u8],
    max_width: usize,
    col: usize,
    tok_buf: [u8; 32],
}

impl<'a> CanonicalMovetextEmitter<'a> {
    /// Start writing wrapped canonical movetext into `out`.
    #[inline]
    pub fn new(out: &'a mut Vec<u8>, config: CanonicalWriterConfig) -> Self {
        Self {
            out,
            nl: config.line_ending.as_str().as_bytes(),
            max_width: config.max_line_width.max(1),
            col: 0,
            tok_buf: [0u8; 32],
        }
    }

    #[inline]
    pub fn push_token_bytes(&mut self, tok: &[u8]) {
        if self.col == 0 {
            self.out.extend_from_slice(tok);
            self.col = tok.len();
        } else if self.col + 1 + tok.len() > self.max_width {
            self.out.extend_from_slice(self.nl);
            self.out.extend_from_slice(tok);
            self.col = tok.len();
        } else {
            self.out.push(b' ');
            self.out.extend_from_slice(tok);
            self.col += 1 + tok.len();
        }
    }

    /// Push a canonical move number token (`"1."` or `"1..."`) without allocation.
    #[inline]
    pub fn push_move_number(&mut self, fullmove: u16, white: bool) {
        let mut digits = [0u8; 5];
        let mut i = 5usize;
        let mut n = u32::from(fullmove);
        loop {
            i -= 1;
            digits[i] = b'0' + (n % 10) as u8;
            n /= 10;
            if n == 0 {
                break;
            }
        }
        let dlen = 5 - i;
        self.tok_buf[..dlen].copy_from_slice(&digits[i..]);
        let mut len = dlen;
        if white {
            self.tok_buf[len] = b'.';
            len += 1;
        } else {
            self.tok_buf[len..len + 3].copy_from_slice(b"...");
            len += 3;
        }
        let slice = self.tok_buf;
        self.push_token_bytes(&slice[..len]);
    }

    /// Push a canonical SAN token using already-checked before/after boards (zero second replay).
    #[inline]
    pub fn push_san_split(
        &mut self,
        before: &Board,
        mv: Move,
        after: &Board,
    ) -> Result<(), NativeEmissionError> {
        let mut san = move_to_san_body(before, mv).ok_or_else(|| {
            NativeEmissionError::InvalidCanonical(format!(
                "unencodable move word 0x{:04x}",
                mv.word()
            ))
        })?;
        if !mv.is_null()
            && after.in_check()
            && let Some(c) = check_mate_suffix(after)
        {
            san.push(c);
        }
        self.push_token_bytes(san.as_bytes());
        Ok(())
    }

    /// Push a numeric NAG (`$0`..`$65535`) without allocation.
    #[inline]
    pub fn push_nag(&mut self, code: u16) {
        let mut digits = [0u8; 5];
        let mut i = 5usize;
        let mut n = u32::from(code);
        loop {
            i -= 1;
            digits[i] = b'0' + (n % 10) as u8;
            n /= 10;
            if n == 0 {
                break;
            }
        }
        let dlen = 5 - i;
        self.tok_buf[0] = b'$';
        self.tok_buf[1..1 + dlen].copy_from_slice(&digits[i..]);
        let slice = self.tok_buf;
        self.push_token_bytes(&slice[..1 + dlen]);
    }

    /// Push a validated logical comment. Prefer brace spelling for ordinary
    /// content; use a semicolon plus a mandatory configured line ending when
    /// a closing brace cannot be represented losslessly in braces.
    #[inline]
    pub fn push_comment(&mut self, text: &str) -> Result<(), NativeEmissionError> {
        if canonical_comment_is_semicolon(text)? {
            let tok_len = text.len() + 1;
            if self.col != 0 {
                if self.col + 1 + tok_len > self.max_width {
                    self.out.extend_from_slice(self.nl);
                } else {
                    self.out.push(b' ');
                }
            }
            self.out.push(b';');
            self.out.extend_from_slice(text.as_bytes());
            self.out.extend_from_slice(self.nl);
            self.col = 0;
            return Ok(());
        }
        let tok_len = text.len() + 2;
        if self.col == 0 {
            self.out.push(b'{');
            self.out.extend_from_slice(text.as_bytes());
            self.out.push(b'}');
            self.col = tok_len;
        } else if self.col + 1 + tok_len > self.max_width {
            self.out.extend_from_slice(self.nl);
            self.out.push(b'{');
            self.out.extend_from_slice(text.as_bytes());
            self.out.push(b'}');
            self.col = tok_len;
        } else {
            self.out.extend_from_slice(b" {");
            self.out.extend_from_slice(text.as_bytes());
            self.out.push(b'}');
            self.col += 1 + tok_len;
        }
        Ok(())
    }

    #[inline]
    pub fn push_rav_open(&mut self) {
        self.push_token_bytes(b"(");
    }

    #[inline]
    pub fn push_rav_close(&mut self) {
        self.push_token_bytes(b")");
    }

    /// Finish the movetext line with the termination marker and trailing newline.
    #[inline]
    pub fn finish(mut self, result_token: &str) {
        self.push_token_bytes(result_token.as_bytes());
        self.out.extend_from_slice(self.nl);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gigachess::san::san_to_move;

    fn play_line(board: &mut Board, sans: &[&str], sink: &mut FusedChessBaseSink<'_, '_>) {
        for &s in sans {
            let mv = san_to_move(board, s).unwrap_or_else(|| panic!("bad san {s}"));
            sink.on_move_before(board, mv);
            board.play(mv).unwrap();
            sink.on_move_after(board);
        }
    }

    #[test]
    fn fused_mainline_and_branch_pivot_match_tree_output() {
        let mut writer = NativePgnWriter::new();
        let mut out = Vec::new();
        {
            let mut tags = ChessBaseTagWriter::new(&mut out);
            tags.push_escaped_tag(b"[Event \"", "Paris");
            tags.push_escaped_tag(b"[Site \"", "?");
            tags.push_raw_tag(b"[Date \"", "????.??.??");
            tags.push_round_tag(0, 0);
            tags.push_player_tag(b"[White \"", Some(("Morphy", "")));
            tags.push_player_tag(b"[Black \"", Some(("Anderssen", "A")));
            tags.push_raw_tag(b"[Result \"", "1-0");
            tags.finish_tags();
        }
        let mut b = Board::startpos();
        let mut sink = writer.begin_fused_movetext(&mut out);
        // 1. e4 e5 2. Nf3 (2. Bc4 Nf6) 2... Nc6
        play_line(&mut b, &["e4", "e5"], &mut sink);
        let fork = b;
        let nf3 = san_to_move(&b, "Nf3").unwrap();
        sink.on_move_before(&b, nf3);
        b.play(nf3).unwrap();
        sink.on_move_after(&b);
        sink.on_branch();
        play_line(&mut b, &["Nc6"], &mut sink);
        sink.on_resume();
        let mut alt = fork;
        play_line(&mut alt, &["Bc4", "Nf6"], &mut sink);
        let plies = sink.finish().unwrap();
        assert_eq!(plies, 6);
        NativePgnWriter::finish_result_bytes(&mut out, "1-0");
        let got = String::from_utf8(out).unwrap();
        assert!(got.contains("[Black \"Anderssen, A.\"]\n"));
        assert!(got.ends_with("\n\n1. e4 e5 2. Nf3 (2. Bc4 Nf6) 2... Nc6 1-0\n\n"));
    }

    #[test]
    fn zero_ply_patch_and_null_move_numbering() {
        let mut writer = NativePgnWriter::new();
        let mut out = Vec::new();
        {
            let mut tags = ChessBaseTagWriter::new(&mut out);
            tags.push_raw_tag(b"[Event \"", "?");
            tags.finish_tags();
        }
        let blank_idx = out.len() - 1;
        let sink = writer.begin_fused_movetext(&mut out);
        let plies = sink.finish().unwrap();
        assert_eq!(plies, 0);
        NativePgnWriter::patch_zero_ply_tag(&mut out, blank_idx);
        NativePgnWriter::finish_result_bytes(&mut out, "*");
        assert_eq!(
            String::from_utf8(out).unwrap(),
            "[Event \"?\"]\n[PlyCount \"0\"]\n\n*\n\n"
        );

        // Null move: 1. e4 e5 2. -- Nf6
        let mut out2 = Vec::new();
        let mut b = Board::startpos();
        let mut sink = writer.begin_fused_movetext(&mut out2);
        play_line(&mut b, &["e4", "e5", "--", "Nf6"], &mut sink);
        sink.finish().unwrap();
        NativePgnWriter::finish_result_bytes(&mut out2, "1-0");
        assert_eq!(
            String::from_utf8(out2).unwrap(),
            "1. e4 e5 2. -- Nf6 1-0\n\n"
        );
    }

    #[test]
    fn budget_exceeded_rolls_back_atomically() {
        let mut writer = NativePgnWriter::with_budget(NativeEmissionBudget {
            max_nodes: 2,
            ..Default::default()
        });
        let mut out = b"PREFIX".to_vec();
        let mut b = Board::startpos();
        let mut sink = writer.begin_fused_movetext(&mut out);
        play_line(&mut b, &["e4", "e5", "Nf3"], &mut sink);
        let err = sink.finish().unwrap_err();
        assert!(matches!(
            err,
            NativeEmissionError::BudgetExceeded("max_nodes")
        ));
        assert_eq!(out, b"PREFIX");
    }
}
