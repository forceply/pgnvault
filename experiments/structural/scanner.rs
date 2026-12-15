// Original exploratory boundary scanner, derived from public PGN import grammar.
// No external parser code; this is not a full lexer, semantic validator or public API.
use std::ops::Range;

#[derive(Debug, PartialEq, Eq)]
pub struct Fault {
    pub offset: usize,
    pub kind: &'static str,
}

#[inline]
fn whitespace(b: u8) -> bool {
    b.is_ascii_whitespace()
}

#[inline]
fn delimiter(b: u8) -> bool {
    whitespace(b) || matches!(b, b'[' | b']' | b'(' | b')' | b'{' | b'}' | b';' | b'"' | b'*' | b'.' | b'$' | b'<' | b'>')
}

// Portable byte-search experiment. Exact verification follows the word prefilter;
// no unaligned or unsafe reads and no platform-specific instructions.
#[inline]
fn seek<const WORD: bool>(b: &[u8], mut i: usize, a: u8, c: u8) -> usize {
    if WORD {
        const ONES: u64 = 0x0101010101010101;
        const HIGH: u64 = 0x8080808080808080;
        let aa = ONES * u64::from(a);
        let cc = ONES * u64::from(c);
        while let Some(chunk) = b.get(i..).and_then(|r| r.first_chunk::<8>()) {
            let v = u64::from_ne_bytes(*chunk);
            let x = v ^ aa;
            let y = v ^ cc;
            if (((x.wrapping_sub(ONES) & !x) | (y.wrapping_sub(ONES) & !y)) & HIGH) != 0 {
                break;
            }
            i += 8;
        }
    }
    while i < b.len() && b[i] != a && b[i] != c {
        i += 1;
    }
    i
}

#[inline]
fn fault(offset: usize, kind: &'static str) -> Fault {
    Fault { offset, kind }
}

/// Ranges from first nontrivia byte to top-level result token inclusive.
/// Leading/intergame trivia (whitespace, comments, percent escape lines) is not
/// included. Byte-preserving gaps can be recovered from the original input.
/// Reject unmatched structural delimiters and missing termination; this does
/// not validate tag names, SAN, NAG values, game results vs tags, or UTF-8.
pub fn ranges<const WORD: bool>(b: &[u8]) -> Result<Vec<Range<usize>>, Fault> {
    ranges_impl::<WORD, false>(b)
}

pub fn ranges_bulk(b: &[u8]) -> Result<Vec<Range<usize>>, Fault> {
    ranges_impl::<true, true>(b)
}

// Move through ordinary movetext without splitting each SAN token. A candidate
// result must be an entire token; all structural punctuation returns to the
// common state machine. No chess semantics are duplicated here.
#[inline]
fn movetext_run(b: &[u8], mut i: usize, top: bool) -> (usize, bool) {
    while i < b.len() {
        match b[i] {
            b'[' | b']' | b'(' | b')' | b'{' | b'}' | b';' | b'"' | b'*' => break,
            b'%' if i == 0 || matches!(b[i-1], b'\r' | b'\n') => break,
            b'0' | b'1' if top => {
                if matches!(b.get(i+1), Some(b'-' | b'/')) &&
                    (i == 0 || delimiter(b[i-1])) {
                    let rest = &b[i..];
                    let n = if rest.starts_with(b"1-0") || rest.starts_with(b"0-1") { 3 }
                            else if rest.starts_with(b"1/2-1/2") { 7 } else { 0 };
                    if n != 0 && (rest.len() == n || delimiter(rest[n])) {
                        return (i+n, true);
                    }
                }
            }
            _ => {}
        }
        i += 1;
    }
    (i, false)
}

fn ranges_impl<const WORD: bool, const BULK: bool>(b: &[u8]) -> Result<Vec<Range<usize>>, Fault> {
    let mut out = Vec::new();
    let mut i = 0;
    let mut start = None;
    let mut depth = 0usize;
    let mut in_moves = false;
    while i < b.len() {
        let x = b[i];
        if whitespace(x) {
            i += 1;
            continue;
        }
        if x == b'%' && (i == 0 || b[i-1] == b'\n' || b[i-1] == b'\r') {
            i = seek::<WORD>(b, i + 1, b'\n', b'\r');
            continue;
        }
        if x == b';' {
            i = seek::<WORD>(b, i + 1, b'\n', b'\r');
            continue;
        }
        if x == b'{' {
            let open = i;
            i = seek::<WORD>(b, i + 1, b'}', b'}');
            if i == b.len() {
                return Err(fault(open, "unclosed comment"));
            }
            i += 1;
            continue;
        }
        let s = *start.get_or_insert(i);
        match x {
            b'[' => {
                if in_moves || depth != 0 {
                    return Err(fault(i, "tag after movetext"));
                }
                let open = i;
                i += 1;
                loop {
                    if i == b.len() {
                        return Err(fault(open, "unclosed tag"));
                    }
                    match b[i] {
                        b']' => { i += 1; break; }
                        b'[' => return Err(fault(i, "nested tag")),
                        b'"' => {
                            let quote = i;
                            i += 1;
                            loop {
                                i = seek::<WORD>(b, i, b'"', b'\\');
                                if i == b.len() {
                                    return Err(fault(quote, "unclosed string"));
                                }
                                if b[i] == b'"' {
                                    i += 1;
                                    break;
                                }
                                if i+1 == b.len() {
                                    return Err(fault(i, "incomplete escape"));
                                }
                                i += 2;
                            }
                        }
                        _ => i += 1,
                    }
                }
            }
            b'(' => {
                in_moves = true;
                depth = depth.checked_add(1).ok_or_else(||fault(i,"variation depth overflow"))?;
                i += 1;
            }
            b')' => {
                depth = depth.checked_sub(1).ok_or_else(||fault(i,"unmatched variation close"))?;
                i += 1;
            }
            b']' | b'}' | b'"' => return Err(fault(i,"unexpected delimiter")),
            b'*' => {
                in_moves = true;
                i += 1;
                if depth == 0 {
                    out.push(s..i);
                    start = None;
                    in_moves = false;
                }
            }
            b'.' | b'$' | b'<' | b'>' => {
                in_moves = true;
                i += 1;
            }
            _ => {
                in_moves = true;
                if BULK {
                    let (end, terminated) = movetext_run(b, i, depth == 0);
                    // A percent byte at column one is handled before dispatch.
                    debug_assert!(end > i);
                    i = end;
                    if terminated {
                        out.push(s..i);
                        start = None;
                        in_moves = false;
                    }
                    continue;
                }
                let t = i;
                i += 1;
                while i < b.len() && !delimiter(b[i]) {
                    i += 1;
                }
                if depth == 0 && matches!(&b[t..i], b"1-0" | b"0-1" | b"1/2-1/2") {
                    out.push(s..i);
                    start = None;
                    in_moves = false;
                }
            }
        }
    }
    if depth != 0 {
        return Err(fault(b.len(), "unclosed variation"));
    }
    if start.is_some() {
        return Err(fault(b.len(),"missing game termination"));
    }
    Ok(out)
}
