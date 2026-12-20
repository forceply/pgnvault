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
const SWAR_7F: u64 = 0x7F7F_7F7F_7F7F_7F7F;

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

/// Hybrid 32-byte SIMD + linear-stride 64-bit SWAR quote-parity block skipper across
/// consecutive canonical ASCII tag lines (`[...]\n` or `[...]\r\n`) starting at `bytes[0] == b'['`.
///
/// Guarantees 100% exactness for `P0` structural scanning (`N01`/`N02`/`N03`/`N09`):
/// - The 32-byte lane-wise SIMD pass checks every byte in `[pos..pos+32]` in parallel
///   (auto-vectorizing to SSE2/AVX2 `pcmpeqb`+`pmovmskb` on x86_64 and NEON `cmeq` on ARM64):
///   - rejects `0x00`, `>= 0x80` (guarantees pure ASCII for the SWAR check), and `\\`;
///   - requires every `]` to be `"]\n` and every `\n` to be `]\n[` (stopping before `\n\n`).
/// - Four branchless 8-byte SWAR words verify exact quote parity (`in_q == 0`) at every `\n`
///   via prefix-XOR (`p ^= p<<8; p ^= p<<16; p ^= p<<32`), ruling out multi-line quote cancel-out.
/// - Strictly linear stride (`pos += 32`) with zero pointer chasing and zero per-line branches.
/// - Safe for streaming chunks (`!IS_EOF`): only commits lines whose terminating `\n` lies
///   strictly inside `bytes`; an exact canonical finisher handles the final 1–2 tags before
///   `\n\n`, CRLF lines, and `< 33`-byte tails.
///
/// Returns `(bytes_consumed, last_non_ws_end, tags_skipped)`.
#[inline]
pub fn skip_canonical_tag_block(bytes: &[u8], max_tags: usize) -> (usize, usize, usize) {
    const REP_Q: u64 = swar_splat(b'"');
    const REP_NL: u64 = swar_splat(b'\n');

    let len = bytes.len();
    if len < 3 || bytes[0] != b'[' || max_tags == 0 {
        return (0, 0, 0);
    }

    let mut pos = 1usize;
    let mut tags = 0usize;
    let mut prev_in_q = 0u64; // 0 or u64::MAX

    while pos + 33 <= len {
        let prev: &[u8; 32] = bytes[pos - 1..pos + 31].try_into().unwrap();
        let curr: &[u8; 32] = bytes[pos..pos + 32].try_into().unwrap();
        let next: &[u8; 32] = bytes[pos + 1..pos + 33].try_into().unwrap();

        let mut bad = 0u8;
        let mut nl_cnt = 0u8;
        for k in 0..32 {
            let p = prev[k];
            let c = curr[k];
            let n = next[k];
            let is_nl = c == b'\n';
            let is_rb = c == b']';
            let b0 = (c.wrapping_sub(1) >= 0x7F) | (c == b'\\');
            let b_nl = is_nl & ((p != b']') | (n != b'['));
            let b_rb = is_rb & ((p != b'"') | (n != b'\n'));
            bad |= u8::from(b0 | b_nl | b_rb);
            nl_cnt += u8::from(is_nl);
        }
        if bad != 0 || tags + nl_cnt as usize > max_tags {
            break;
        }

        // Exact per-newline quote-parity check across the 4 u64 words (pure ASCII guaranteed above)
        let mut bad_q = 0u64;
        let mut carry = prev_in_q;
        let mut w_off = 0usize;
        while w_off < 32 {
            let w = u64::from_le_bytes(curr[w_off..w_off + 8].try_into().unwrap());
            let z_q = !(w ^ REP_Q).wrapping_add(SWAR_7F) & SWAR_HI;
            let z_nl = !(w ^ REP_NL).wrapping_add(SWAR_7F) & SWAR_HI;
            let mut p = z_q;
            p ^= p << 8;
            p ^= p << 16;
            p ^= p << 32;
            let in_q = p ^ carry;
            bad_q |= in_q & z_nl;
            carry = ((in_q as i64) >> 63) as u64;
            w_off += 8;
        }
        if bad_q != 0 {
            break;
        }

        tags += nl_cnt as usize;
        prev_in_q = carry;
        pos += 32;
    }

    // Back up to the last committed '\n' (once per tag block, avg ~16 bytes)
    let (mut good_end, mut good_non_ws) = if tags > 0 {
        let mut back = pos;
        while back > 0 && bytes[back - 1] != b'\n' {
            back -= 1;
        }
        (back, back - 1)
    } else {
        (0, 0)
    };

    // Exact canonical ASCII finisher for the last 1–2 tags before `\n\n`, CRLF, and short tails
    while tags < max_tags && good_end < len && bytes[good_end] == b'[' {
        let mut p = good_end + 1;
        let mut in_quote = false;
        let mut rb_at = usize::MAX;
        let mut ok_line = false;
        while p < len {
            let b = bytes[p];
            if b == 0 || b == b'\\' || b >= 0x80 {
                break;
            }
            if b == b'"' {
                in_quote = !in_quote;
            } else if b == b']' {
                if in_quote || rb_at != usize::MAX {
                    break;
                }
                rb_at = p;
            } else if b == b'\n' {
                let eol = if p > good_end && bytes[p - 1] == b'\r' {
                    p - 1
                } else {
                    p
                };
                if !in_quote && rb_at != usize::MAX && rb_at + 1 == eol && eol >= good_end + 2 {
                    ok_line = true;
                    tags += 1;
                    good_end = p + 1;
                    good_non_ws = eol;
                }
                break;
            }
            p += 1;
        }
        if !ok_line {
            break;
        }
    }

    (good_end, good_non_ws, tags)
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
