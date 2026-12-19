//! Safe SWAR (`u64`) and 256-byte LUT byte-scanning primitives (`#![forbid(unsafe_code)]`).
//!
//! All multi-byte SWAR helpers are gated on little-endian targets where borrow
//! propagation cannot affect the lowest matching byte index (`trailing_zeros() >> 3`),
//! with an exact scalar fallback on big-endian targets.

const LO_U64: u64 = 0x0101_0101_0101_0101;
const HI_U64: u64 = 0x8080_8080_8080_8080;

#[inline(always)]
const fn has_zero_byte(x: u64) -> u64 {
    x.wrapping_sub(LO_U64) & !x & HI_U64
}

#[inline(always)]
const fn has_byte(x: u64, b: u8) -> u64 {
    has_zero_byte(x ^ LO_U64.wrapping_mul(b as u64))
}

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
    let mut or_acc = 0u64;

    #[cfg(target_endian = "little")]
    {
        for chunk in bytes.chunks_exact(8) {
            let w = u64::from_le_bytes(chunk.try_into().unwrap());
            let m = has_zero_byte(w) | has_byte(w, b'\n');
            if m != 0 {
                let off = (m.trailing_zeros() >> 3) as usize;
                let mut non_ascii = (or_acc & HI_U64) != 0;
                for &b in &chunk[..off] {
                    non_ascii |= b >= 0x80;
                }
                return (i + off, non_ascii);
            }
            or_acc |= w;
            i += 8;
        }
    }

    let mut non_ascii = (or_acc & HI_U64) != 0;
    while i < bytes.len() {
        let b = bytes[i];
        if b == 0 || b == b'\n' {
            return (i, non_ascii);
        }
        non_ascii |= b >= 0x80;
        i += 1;
    }
    (bytes.len(), non_ascii)
}

/// Scan for the first `0x00` or `b'}'` in `bytes`. Returns `(index, has_non_ascii_before)`.
#[inline]
pub fn find_brace_end_or_nul(bytes: &[u8]) -> (usize, bool) {
    let mut i = 0usize;
    let mut or_acc = 0u64;

    #[cfg(target_endian = "little")]
    {
        for chunk in bytes.chunks_exact(8) {
            let w = u64::from_le_bytes(chunk.try_into().unwrap());
            let m = has_zero_byte(w) | has_byte(w, b'}');
            if m != 0 {
                let off = (m.trailing_zeros() >> 3) as usize;
                let mut non_ascii = (or_acc & HI_U64) != 0;
                for &b in &chunk[..off] {
                    non_ascii |= b >= 0x80;
                }
                return (i + off, non_ascii);
            }
            or_acc |= w;
            i += 8;
        }
    }

    let mut non_ascii = (or_acc & HI_U64) != 0;
    while i < bytes.len() {
        let b = bytes[i];
        if b == 0 || b == b'}' {
            return (i, non_ascii);
        }
        non_ascii |= b >= 0x80;
        i += 1;
    }
    (bytes.len(), non_ascii)
}

/// Scan inside a quoted tag value for `0x00`, `b'"'`, `b'\\'`, or `b'\n'`.
/// Returns `(index, has_non_ascii_before)`.
#[inline]
pub fn find_tag_quote_special(bytes: &[u8]) -> (usize, bool) {
    let mut i = 0usize;
    let mut or_acc = 0u64;

    #[cfg(target_endian = "little")]
    {
        for chunk in bytes.chunks_exact(8) {
            let w = u64::from_le_bytes(chunk.try_into().unwrap());
            let m = has_zero_byte(w) | has_byte(w, b'"') | has_byte(w, b'\\') | has_byte(w, b'\n');
            if m != 0 {
                let off = (m.trailing_zeros() >> 3) as usize;
                let mut non_ascii = (or_acc & HI_U64) != 0;
                for &b in &chunk[..off] {
                    non_ascii |= b >= 0x80;
                }
                return (i + off, non_ascii);
            }
            or_acc |= w;
            i += 8;
        }
    }

    let mut non_ascii = (or_acc & HI_U64) != 0;
    while i < bytes.len() {
        let b = bytes[i];
        if b == 0 || b == b'"' || b == b'\\' || b == b'\n' {
            return (i, non_ascii);
        }
        non_ascii |= b >= 0x80;
        i += 1;
    }
    (bytes.len(), non_ascii)
}

/// Scan outside quotes inside `[...]` for `0x00`, `b'"'`, `b']'`, or `b'\n'`.
#[inline]
pub fn find_tag_outer_special(bytes: &[u8]) -> usize {
    let mut i = 0usize;

    #[cfg(target_endian = "little")]
    {
        for chunk in bytes.chunks_exact(8) {
            let w = u64::from_le_bytes(chunk.try_into().unwrap());
            let m = has_zero_byte(w) | has_byte(w, b'"') | has_byte(w, b']') | has_byte(w, b'\n');
            if m != 0 {
                return i + (m.trailing_zeros() >> 3) as usize;
            }
            i += 8;
        }
    }

    while i < bytes.len() {
        let b = bytes[i];
        if b == 0 || b == b'"' || b == b']' || b == b'\n' {
            return i;
        }
        i += 1;
    }
    bytes.len()
}

/// Fast SWAR scan inside `P0` movetext at `rav_depth == 0`.
/// Stops at the first byte that can change structural state:
/// `0x00`, `>= 0x80` (catches non-leading BOM `0xEF`), `-` (catches `1-0`/`0-1`/`1/2-1/2`),
/// `*`, `[`, `{`, `;`, `(`, `)`, `%`.
#[inline]
pub fn find_p0_movetext_special_depth0(bytes: &[u8]) -> usize {
    let mut i = 0usize;

    #[cfg(target_endian = "little")]
    {
        for chunk in bytes.chunks_exact(8) {
            let w = u64::from_le_bytes(chunk.try_into().unwrap());
            let m = has_zero_byte(w)
                | (w & HI_U64)
                | has_byte(w, b'-')
                | has_byte(w, b'*')
                | has_byte(w, b'[')
                | has_byte(w, b'{')
                | has_byte(w, b';')
                | has_byte(w, b'(')
                | has_byte(w, b')')
                | has_byte(w, b'%');
            if m != 0 {
                return i + (m.trailing_zeros() >> 3) as usize;
            }
            i += 8;
        }
    }

    while i < bytes.len() {
        let b = bytes[i];
        if b == 0 || b >= 0x80 || matches!(b, b'-' | b'*' | b'[' | b'{' | b';' | b'(' | b')' | b'%')
        {
            return i;
        }
        i += 1;
    }
    bytes.len()
}

/// Fast SWAR scan inside `P0` movetext at `rav_depth > 0`.
/// Stops at `0x00`, `>= 0x80`, `{`, `;`, `(`, `)`, `%`.
#[inline]
pub fn find_p0_movetext_special_nested(bytes: &[u8]) -> usize {
    let mut i = 0usize;

    #[cfg(target_endian = "little")]
    {
        for chunk in bytes.chunks_exact(8) {
            let w = u64::from_le_bytes(chunk.try_into().unwrap());
            let m = has_zero_byte(w)
                | (w & HI_U64)
                | has_byte(w, b'{')
                | has_byte(w, b';')
                | has_byte(w, b'(')
                | has_byte(w, b')')
                | has_byte(w, b'%');
            if m != 0 {
                return i + (m.trailing_zeros() >> 3) as usize;
            }
            i += 8;
        }
    }

    while i < bytes.len() {
        let b = bytes[i];
        if b == 0 || b >= 0x80 || matches!(b, b'{' | b';' | b'(' | b')' | b'%') {
            return i;
        }
        i += 1;
    }
    bytes.len()
}

/// Scan a tag name until whitespace, `'"'`, `']'`, or `0x00`.
/// Returns `(index, has_non_ascii_before)`.
#[inline(always)]
pub fn scan_tag_name(bytes: &[u8]) -> (usize, bool) {
    let mut i = 0usize;
    let mut non_ascii = false;
    while i < bytes.len() {
        let b = bytes[i];
        if WS_LUT[b as usize] || b == b'"' || b == b']' || b == 0 {
            return (i, non_ascii);
        }
        non_ascii |= b >= 0x80;
        i += 1;
    }
    (bytes.len(), non_ascii)
}

/// Scan a movetext token until `TOKEN_STOP_LUT[b]` (delimiter or NUL).
/// Returns `(index, has_non_ascii_before)`.
#[inline(always)]
pub fn scan_token(bytes: &[u8]) -> (usize, bool) {
    let mut i = 0usize;
    let mut non_ascii = false;
    while i < bytes.len() {
        let b = bytes[i];
        if TOKEN_STOP_LUT[b as usize] {
            return (i, non_ascii);
        }
        non_ascii |= b >= 0x80;
        i += 1;
    }
    (bytes.len(), non_ascii)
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
