//! Safe auto-vectorized 16-byte SIMD and 256-byte LUT byte-scanning primitives
//! (`#![forbid(unsafe_code)]`).
//!
//! Fixed-size 16-byte chunk loops with bitwise reductions compile directly into
//! SSE2/AVX2 (`pcmpeqb`/`por`/`pmovmskb`) on x86_64 and NEON (`cmeq.16b`/`orr`)
//! on ARM64 with zero `unsafe` code.

/// 256-byte lookup table: true for PGN ASCII whitespace (`' '`, `'\t'`, `'\n'`, `'\r'`, `0x0B`, `0x0C`).
pub const WS_LUT: [bool; 256] = {
    let mut t = [false; 256];
    t[b' ' as usize] = true;
    t[b'\t' as usize] = true;
    t[b'\n' as usize] = true;
    t[b'\r' as usize] = true;
    t[0x0B] = true;
    t[0x0C] = true;
    t
};

/// 256-byte lookup table: true for movetext token delimiters (matches `scan::is_token_delim`).
pub const TOKEN_DELIM_LUT: [bool; 256] = {
    let mut t = [false; 256];
    t[b' ' as usize] = true;
    t[b'\t' as usize] = true;
    t[b'\n' as usize] = true;
    t[b'\r' as usize] = true;
    t[0x0B] = true;
    t[0x0C] = true;
    t[b'[' as usize] = true;
    t[b']' as usize] = true;
    t[b'{' as usize] = true;
    t[b'}' as usize] = true;
    t[b'(' as usize] = true;
    t[b')' as usize] = true;
    t[b';' as usize] = true;
    t[b'"' as usize] = true;
    t[b'.' as usize] = true;
    t[b'*' as usize] = true;
    t
};

/// 256-byte LUT: true for `TOKEN_DELIM_LUT` OR NUL (`0x00`), used for single-check token scans.
pub const TOKEN_STOP_LUT: [bool; 256] = {
    let mut t = TOKEN_DELIM_LUT;
    t[0] = true;
    t
};

/// Movetext first-byte dispatch classes for single-pass `P2`/`P3`/`P4` scanning.
pub const CLS_OTHER: u8 = 0;
pub const CLS_WS: u8 = 1;
pub const CLS_ALPHA: u8 = 2;
pub const CLS_DIGIT: u8 = 3;
pub const CLS_STAR: u8 = 4;
pub const CLS_LBRACK: u8 = 5;
pub const CLS_LBRACE: u8 = 6;
pub const CLS_SEMI: u8 = 7;
pub const CLS_LPAREN: u8 = 8;
pub const CLS_RPAREN: u8 = 9;
pub const CLS_DOLLAR: u8 = 10;
pub const CLS_DOT: u8 = 11;
pub const CLS_PERCENT: u8 = 12;
pub const CLS_SYM_NAG: u8 = 13;
pub const CLS_NUL: u8 = 14;
pub const CLS_NON_ASCII: u8 = 15;

pub const MOVETEXT_CLASS: [u8; 256] = {
    let mut t = [CLS_OTHER; 256];
    let mut i = 0usize;
    while i < 256 {
        if i == 0 {
            t[i] = CLS_NUL;
        } else if i >= 0x80 {
            t[i] = CLS_NON_ASCII;
        } else if WS_LUT[i] {
            t[i] = CLS_WS;
        } else if (i >= b'a' as usize && i <= b'z' as usize)
            || (i >= b'A' as usize && i <= b'Z' as usize)
        {
            t[i] = CLS_ALPHA;
        } else if i >= b'0' as usize && i <= b'9' as usize {
            t[i] = CLS_DIGIT;
        }
        i += 1;
    }
    t[b'*' as usize] = CLS_STAR;
    t[b'[' as usize] = CLS_LBRACK;
    t[b'{' as usize] = CLS_LBRACE;
    t[b';' as usize] = CLS_SEMI;
    t[b'(' as usize] = CLS_LPAREN;
    t[b')' as usize] = CLS_RPAREN;
    t[b'$' as usize] = CLS_DOLLAR;
    t[b'.' as usize] = CLS_DOT;
    t[b'%' as usize] = CLS_PERCENT;
    t[b'!' as usize] = CLS_SYM_NAG;
    t[b'?' as usize] = CLS_SYM_NAG;
    t
};

/// Scan for the first `0x00` or `b'\n'` in `bytes`. Returns `(index, has_non_ascii_before)`.
#[inline]
pub fn find_nl_or_nul(bytes: &[u8]) -> (usize, bool) {
    let mut i = 0usize;
    let mut hi: u8 = 0;

    for chunk in bytes.chunks_exact(16) {
        let arr: &[u8; 16] = chunk.try_into().unwrap();
        let mut hit = false;
        let mut chunk_hi = 0u8;
        for &b in arr {
            hit |= (b == b'\n') | (b == 0);
            chunk_hi |= b;
        }
        if hit {
            for (k, &b) in arr.iter().enumerate() {
                if b == b'\n' || b == 0 {
                    return (i + k, (hi & 0x80) != 0);
                }
                hi |= b;
            }
        }
        hi |= chunk_hi;
        i += 16;
    }

    while i < bytes.len() {
        let b = bytes[i];
        if b == b'\n' || b == 0 {
            return (i, (hi & 0x80) != 0);
        }
        hi |= b;
        i += 1;
    }
    (bytes.len(), (hi & 0x80) != 0)
}

/// Scan for the first `0x00` or `b'}'` in `bytes`. Returns `(index, has_non_ascii_before)`.
#[inline]
pub fn find_brace_end_or_nul(bytes: &[u8]) -> (usize, bool) {
    let mut i = 0usize;
    let mut hi: u8 = 0;

    for chunk in bytes.chunks_exact(16) {
        let arr: &[u8; 16] = chunk.try_into().unwrap();
        let mut hit = false;
        let mut chunk_hi = 0u8;
        for &b in arr {
            hit |= (b == b'}') | (b == 0);
            chunk_hi |= b;
        }
        if hit {
            for (k, &b) in arr.iter().enumerate() {
                if b == b'}' || b == 0 {
                    return (i + k, (hi & 0x80) != 0);
                }
                hi |= b;
            }
        }
        hi |= chunk_hi;
        i += 16;
    }

    while i < bytes.len() {
        let b = bytes[i];
        if b == b'}' || b == 0 {
            return (i, (hi & 0x80) != 0);
        }
        hi |= b;
        i += 1;
    }
    (bytes.len(), (hi & 0x80) != 0)
}

/// Scan inside a quoted tag value for `0x00`, `b'"'`, `b'\\'`, or `b'\n'`.
/// Returns `(index, has_non_ascii_before)`.
#[inline]
pub fn find_tag_quote_special(bytes: &[u8]) -> (usize, bool) {
    let mut i = 0usize;
    let mut hi: u8 = 0;

    for chunk in bytes.chunks_exact(16) {
        let arr: &[u8; 16] = chunk.try_into().unwrap();
        let mut hit = false;
        let mut chunk_hi = 0u8;
        for &b in arr {
            hit |= (b == b'"') | (b == b'\\') | (b == b'\n') | (b == 0);
            chunk_hi |= b;
        }
        if hit {
            for (k, &b) in arr.iter().enumerate() {
                if b == b'"' || b == b'\\' || b == b'\n' || b == 0 {
                    return (i + k, (hi & 0x80) != 0);
                }
                hi |= b;
            }
        }
        hi |= chunk_hi;
        i += 16;
    }

    while i < bytes.len() {
        let b = bytes[i];
        if b == b'"' || b == b'\\' || b == b'\n' || b == 0 {
            return (i, (hi & 0x80) != 0);
        }
        hi |= b;
        i += 1;
    }
    (bytes.len(), (hi & 0x80) != 0)
}

/// Scan outside quotes inside `[...]` for `0x00`, `b'"'`, `b']'`, or `b'\n'`.
#[inline]
pub fn find_tag_outer_special(bytes: &[u8]) -> usize {
    let mut i = 0usize;

    for chunk in bytes.chunks_exact(16) {
        let arr: &[u8; 16] = chunk.try_into().unwrap();
        let mut hit = false;
        for &b in arr {
            hit |= (b == b'"') | (b == b']') | (b == b'\n') | (b == 0);
        }
        if hit {
            for (k, &b) in arr.iter().enumerate() {
                if b == b'"' || b == b']' || b == b'\n' || b == 0 {
                    return i + k;
                }
            }
        }
        i += 16;
    }

    while i < bytes.len() {
        let b = bytes[i];
        if b == b'"' || b == b']' || b == b'\n' || b == 0 {
            return i;
        }
        i += 1;
    }
    bytes.len()
}

/// Single-pass 16-byte SIMD scan from right after `'['` for the first `b']'`, `b'\\'`, `b'\n'`,
/// or `0x00`, tracking quote (`b'"'`) parity strictly before the stop byte.
///
/// Returns `(index, quote_parity_is_odd)`: when `bytes[index] == b']'` and `!quote_parity_is_odd`,
/// the tag is guaranteed to have zero NULs, zero escapes, zero embedded newlines, and to be
/// cleanly closed at `index` (even quote count -> outside quotes).
#[inline]
pub fn find_tag_fast_end(bytes: &[u8]) -> (usize, bool) {
    let mut i = 0usize;
    let mut quotes = 0u8;

    for chunk in bytes.chunks_exact(16) {
        let arr: &[u8; 16] = chunk.try_into().unwrap();
        let mut hit = false;
        let mut chunk_q = 0u8;
        for &b in arr {
            hit |= (b == b']') | (b == b'\\') | (b == b'\n') | (b == 0);
            chunk_q ^= u8::from(b == b'"');
        }
        if hit {
            for (k, &b) in arr.iter().enumerate() {
                if b == b']' || b == b'\\' || b == b'\n' || b == 0 {
                    return (i + k, (quotes & 1) != 0);
                }
                quotes ^= u8::from(b == b'"');
            }
        }
        quotes ^= chunk_q;
        i += 16;
    }

    while i < bytes.len() {
        let b = bytes[i];
        if b == b']' || b == b'\\' || b == b'\n' || b == 0 {
            return (i, (quotes & 1) != 0);
        }
        quotes ^= u8::from(b == b'"');
        i += 1;
    }
    (bytes.len(), (quotes & 1) != 0)
}

/// Auto-vectorized 3-predicate 16-byte SIMD scan inside `P0` movetext at `rav_depth == 0`.
/// Stops at `0x00`, `>= 0x80`, `-`, `*`, `[`, `{`, `;`, `(`, `)`, `%`.
///
/// The three predicates cover all 10 stop conditions with virtually zero false positives in PGN:
/// - `b.wrapping_sub(1) >= 0x7F` captures `0x00` and `0x80..=0xFF`
/// - `(b & 0x1F) == 0x1B` captures `;`, `[`, `{` (and `0x1B`)
/// - `(b.wrapping_sub(0x25) <= 8) & (b != b'+')` captures `%`, `(`, `)`, `*`, `-`
///
/// Exact stop classification is verified via [`P0_DEPTH0_STOP_LUT`].
#[inline]
pub fn find_p0_movetext_special_depth0(bytes: &[u8]) -> usize {
    let mut i = 0usize;

    for chunk in bytes.chunks_exact(32) {
        let arr: &[u8; 32] = chunk.try_into().unwrap();
        let mut hit = 0u8;
        for &b in arr {
            let p1 = b.wrapping_sub(1) >= 0x7F;
            let p2 = (b & 0x1F) == 0x1B;
            let p3 = (b.wrapping_sub(0x25) <= 8) & (b != b'+');
            hit |= u8::from(p1 | p2 | p3);
        }
        if hit != 0 {
            for (k, &b) in arr.iter().enumerate() {
                if P0_DEPTH0_STOP_LUT[b as usize] {
                    return i + k;
                }
            }
        }
        i += 32;
    }

    while i < bytes.len() {
        if P0_DEPTH0_STOP_LUT[bytes[i] as usize] {
            return i;
        }
        i += 1;
    }
    bytes.len()
}

pub const P0_DEPTH0_STOP_LUT: [bool; 256] = {
    let mut t = [false; 256];
    let mut i = 0usize;
    while i < 256 {
        if i == 0
            || i >= 0x80
            || matches!(
                i as u8,
                b'-' | b'*' | b'[' | b'{' | b';' | b'(' | b')' | b'%'
            )
        {
            t[i] = true;
        }
        i += 1;
    }
    t
};

/// Auto-vectorized 3-predicate 16-byte SIMD scan inside `P0` movetext at `rav_depth > 0`.
/// Stops at `0x00`, `>= 0x80`, `{`, `;`, `(`, `)`, `%`.
#[inline]
pub fn find_p0_movetext_special_nested(bytes: &[u8]) -> usize {
    let mut i = 0usize;

    for chunk in bytes.chunks_exact(16) {
        let arr: &[u8; 16] = chunk.try_into().unwrap();
        let mut hit = false;
        for &b in arr {
            let p1 = b.wrapping_sub(1) >= 0x7F;
            let p2 = (b & 0x1F) == 0x1B;
            let p3 = b.wrapping_sub(0x25) <= 4;
            hit |= p1 | p2 | p3;
        }
        if hit {
            for (k, &b) in arr.iter().enumerate() {
                if P0_NESTED_STOP_LUT[b as usize] {
                    return i + k;
                }
            }
        }
        i += 16;
    }

    while i < bytes.len() {
        if P0_NESTED_STOP_LUT[bytes[i] as usize] {
            return i;
        }
        i += 1;
    }
    bytes.len()
}

pub const P0_NESTED_STOP_LUT: [bool; 256] = {
    let mut t = [false; 256];
    let mut i = 0usize;
    while i < 256 {
        if i == 0 || i >= 0x80 || matches!(i as u8, b'{' | b';' | b'(' | b')' | b'%') {
            t[i] = true;
        }
        i += 1;
    }
    t
};

/// Scan a tag name until whitespace, `'"'`, `']'`, or `0x00`.
/// Returns `(index, has_non_ascii_before)`.
#[inline(always)]
pub fn scan_tag_name(bytes: &[u8]) -> (usize, bool) {
    let mut i = 0usize;
    let mut hi: u8 = 0;
    while i < bytes.len() {
        let b = bytes[i];
        if WS_LUT[b as usize] || b == b'"' || b == b']' || b == 0 {
            return (i, (hi & 0x80) != 0);
        }
        hi |= b;
        i += 1;
    }
    (bytes.len(), (hi & 0x80) != 0)
}

/// Scan a movetext token until `TOKEN_STOP_LUT[b]` (delimiter or NUL).
/// Returns `(index, has_non_ascii_before)`.
#[inline(always)]
pub fn scan_token(bytes: &[u8]) -> (usize, bool) {
    let mut i = 0usize;
    let mut hi: u8 = 0;
    while i < bytes.len() {
        let b = bytes[i];
        if TOKEN_STOP_LUT[b as usize] {
            return (i, (hi & 0x80) != 0);
        }
        hi |= b;
        i += 1;
    }
    (bytes.len(), (hi & 0x80) != 0)
}

/// Byte-level split of trailing Edwards 1994 symbolic NAG (`!`, `?`, `!!`, `??`, `!?`, `?!`).
/// Zero UTF-8 overhead on the common case where the last byte is neither `!` nor `?`.
#[inline(always)]
pub fn split_symbolic_nag_bytes(tok: &[u8]) -> (&[u8], Option<u8>) {
    let len = tok.len();
    if len < 2 {
        return (tok, None);
    }
    let last = tok[len - 1];
    if last != b'!' && last != b'?' {
        return (tok, None);
    }
    if len >= 3 {
        let prev = tok[len - 2];
        if prev == b'!' || prev == b'?' {
            let code = match (prev, last) {
                (b'!', b'!') => 3,
                (b'?', b'?') => 4,
                (b'!', b'?') => 5,
                (b'?', b'!') => 6,
                _ => unreachable!(),
            };
            return (&tok[..len - 2], Some(code));
        }
    }
    let code = if last == b'!' { 1 } else { 2 };
    (&tok[..len - 1], Some(code))
}

/// Byte-level standalone symbolic NAG lookup (`!`, `?`, `!!`, `??`, `!?`, `?!`).
#[inline(always)]
pub fn symbolic_to_nag_bytes(tok: &[u8]) -> Option<u8> {
    match tok {
        b"!" => Some(1),
        b"?" => Some(2),
        b"!!" => Some(3),
        b"??" => Some(4),
        b"!?" => Some(5),
        b"?!" => Some(6),
        _ => None,
    }
}
