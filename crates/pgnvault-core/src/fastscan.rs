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

/// 256-byte LUT: true for pure ASCII non-delimiter token continuation bytes (`0x01..=0x7F`
/// excluding `TOKEN_DELIM_LUT`). Used by the tight depth-0 ASCII movetext fast loop.
pub const FAST_SAN_CONT_LUT: [bool; 256] = {
    let mut t = [false; 256];
    let mut i = 1usize;
    while i < 0x80 {
        if !TOKEN_DELIM_LUT[i] {
            t[i] = true;
        }
        i += 1;
    }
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

const SWAR_LO: u64 = 0x0101_0101_0101_0101;
const SWAR_HI: u64 = 0x8080_8080_8080_8080;
#[inline(always)]
const fn swar_splat(b: u8) -> u64 {
    (b as u64).wrapping_mul(SWAR_LO)
}

/// Unmasked SWAR zero-byte term (`(x - 0x01..01) & !x`).
/// When ORed across predicates and masked once with `SWAR_HI`, the lowest set bit
/// (`trailing_zeros() >> 3`) identifies the exact first matching byte lane with zero
/// false positives and zero false negatives.
#[inline(always)]
const fn swar_zero_raw(x: u64) -> u64 {
    x.wrapping_sub(SWAR_LO) & !x
}

/// Scan inside a quoted tag value for `0x00`, `b'"'`, `b'\\'`, or `b'\n'`.
/// Returns `(index, has_non_ascii_before)`.
///
/// Uses 8-byte SWAR with `trailing_zeros() >> 3` for O(1) exact lane jump (no scalar re-scan),
/// optimal for typical 5–30 byte PGN tag values on both x86_64 and ARM64.
#[inline]
pub fn find_tag_quote_special(bytes: &[u8]) -> (usize, bool) {
    const REP_Q: u64 = swar_splat(b'"');
    const REP_BS: u64 = swar_splat(b'\\');
    const REP_NL: u64 = swar_splat(b'\n');

    let mut i = 0usize;
    let mut hi_seen = 0u64;

    while i + 8 <= bytes.len() {
        let w = u64::from_le_bytes(bytes[i..i + 8].try_into().unwrap());
        let hi = w & SWAR_HI;
        let hit = (swar_zero_raw(w)
            | swar_zero_raw(w ^ REP_Q)
            | swar_zero_raw(w ^ REP_BS)
            | swar_zero_raw(w ^ REP_NL))
            & SWAR_HI;
        if hit != 0 {
            let lane = (hit.trailing_zeros() >> 3) as usize;
            let before_mask = (1u64 << (lane << 3)).wrapping_sub(1);
            return (i + lane, (hi_seen | (hi & before_mask)) != 0);
        }
        hi_seen |= hi;
        i += 8;
    }

    let mut hi = if hi_seen != 0 { 0x80u8 } else { 0u8 };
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

/// Fast 2-step 8-byte SWAR block skipper across consecutive canonical tag lines (`[... "Value"]\r?\n`)
/// starting at `bytes[0] == b'['`.
///
/// Guarantees 100% exactness for `P0` structural scanning (`N01`/`N02`/`N03`/`N09`):
/// - Step 1 scans outside quotes for the first `{0x00, '"', ']', '\n'}` and requires `'\"'`.
/// - Step 2 scans inside quotes for the first `{0x00, '"', '\\', '\n'}` and requires `'\"'`.
/// - Step 3 requires `']'` immediately followed by `\r?\n` strictly inside `bytes`
///   (100% streaming-safe for `!IS_EOF`).
/// - Any non-canonical tag (escapes, NUL, unclosed, whitespace before `]`, truncated at chunk
///   end, or budget cap) stops cleanly before that tag so the caller's exact slow path handles it.
///
/// Returns `(bytes_consumed, last_non_ws_end, tags_skipped)`.
#[inline]
pub fn skip_canonical_tag_block(bytes: &[u8], max_tags: usize) -> (usize, usize, usize) {
    const REP_Q: u64 = swar_splat(b'"');
    const REP_BS: u64 = swar_splat(b'\\');
    const REP_NL: u64 = swar_splat(b'\n');
    const REP_RB: u64 = swar_splat(b']');

    let len = bytes.len();
    let mut pos = 0usize;
    let mut tags = 0usize;
    let mut last_non_ws_end = 0usize;

    while pos + 4 <= len && bytes[pos] == b'[' && tags < max_tags {
        // Step 1: find opening '"' before any ']', '\n', or 0x00
        let mut p = pos + 1;
        let mut found_q1 = false;
        while p + 8 <= len {
            let w = u64::from_le_bytes(bytes[p..p + 8].try_into().unwrap());
            let hit = (swar_zero_raw(w)
                | swar_zero_raw(w ^ REP_Q)
                | swar_zero_raw(w ^ REP_RB)
                | swar_zero_raw(w ^ REP_NL))
                & SWAR_HI;
            if hit != 0 {
                let lane = (hit.trailing_zeros() >> 3) as usize;
                if bytes[p + lane] == b'"' {
                    p = p + lane + 1;
                    found_q1 = true;
                }
                break;
            }
            p += 8;
        }
        if !found_q1 {
            if p + 8 <= len {
                break;
            }
            while p < len {
                let b = bytes[p];
                if b == b'"' {
                    p += 1;
                    found_q1 = true;
                    break;
                }
                if b == b']' || b == b'\n' || b == 0 {
                    break;
                }
                p += 1;
            }
            if !found_q1 {
                break;
            }
        }

        // Step 2: find closing '"' before any '\\', '\n', or 0x00
        let mut found_q2 = false;
        while p + 8 <= len {
            let w = u64::from_le_bytes(bytes[p..p + 8].try_into().unwrap());
            let hit = (swar_zero_raw(w)
                | swar_zero_raw(w ^ REP_Q)
                | swar_zero_raw(w ^ REP_BS)
                | swar_zero_raw(w ^ REP_NL))
                & SWAR_HI;
            if hit != 0 {
                let lane = (hit.trailing_zeros() >> 3) as usize;
                if bytes[p + lane] == b'"' {
                    p = p + lane + 1;
                    found_q2 = true;
                }
                break;
            }
            p += 8;
        }
        if !found_q2 {
            if p + 8 <= len {
                break;
            }
            while p < len {
                let b = bytes[p];
                if b == b'"' {
                    p += 1;
                    found_q2 = true;
                    break;
                }
                if b == b'\\' || b == b'\n' || b == 0 {
                    break;
                }
                p += 1;
            }
            if !found_q2 {
                break;
            }
        }

        // Step 3: verify `]\r?\n` strictly inside `bytes`
        if p >= len || bytes[p] != b']' {
            break;
        }
        let eol = p + 1;
        p = eol;
        if p < len && bytes[p] == b'\r' {
            p += 1;
        }
        if p < len && bytes[p] == b'\n' {
            p += 1;
            tags += 1;
            last_non_ws_end = eol;
            pos = p;
        } else {
            break;
        }
    }

    (pos, last_non_ws_end, tags)
}

/// Auto-vectorized 3-predicate 32-byte SIMD scan inside `P0` movetext at `rav_depth == 0`,
/// with inline rejection of castling / non-result dashes (`O-O`, `O-O-O`).
/// Stops at `0x00`, `>= 0x80`, candidate result `-`, `*`, `[`, `{`, `;`, `(`, `)`, `%`.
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
                    let idx = i + k;
                    if b == b'-' && idx > 0 && !matches!(bytes[idx - 1], b'1' | b'0' | b'2') {
                        continue;
                    }
                    return idx;
                }
            }
        }
        i += 32;
    }

    while i < bytes.len() {
        let b = bytes[i];
        if P0_DEPTH0_STOP_LUT[b as usize] {
            if b == b'-' && i > 0 && !matches!(bytes[i - 1], b'1' | b'0' | b'2') {
                i += 1;
                continue;
            }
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
///
/// Uses 8-byte SWAR with borrow-free zero detection for O(1) jump to the terminating space.
#[inline(always)]
pub fn scan_tag_name(bytes: &[u8]) -> (usize, bool) {
    const REP_Q: u64 = swar_splat(b'"');
    const REP_RB: u64 = swar_splat(b']');
    const REP_21: u64 = swar_splat(0x21);

    let mut i = 0usize;
    let mut hi_seen = 0u64;

    while i + 8 <= bytes.len() {
        let w = u64::from_le_bytes(bytes[i..i + 8].try_into().unwrap());
        let hi = w & SWAR_HI;
        let le_sp = (w | SWAR_HI).wrapping_sub(REP_21) ^ SWAR_HI;
        let hit = (le_sp | swar_zero_raw(w ^ REP_Q) | swar_zero_raw(w ^ REP_RB)) & SWAR_HI;
        if hit != 0 {
            let lane = (hit.trailing_zeros() >> 3) as usize;
            let b = bytes[i + lane];
            if WS_LUT[b as usize] || b == b'"' || b == b']' || b == 0 {
                let before_mask = (1u64 << (lane << 3)).wrapping_sub(1);
                return (i + lane, (hi_seen | (hi & before_mask)) != 0);
            }
            break;
        }
        hi_seen |= hi;
        i += 8;
    }

    let mut hi = if hi_seen != 0 { 0x80u8 } else { 0u8 };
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
