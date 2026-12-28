//! Explicit publisher annotation policy. Admission is exact, bounded, and independent
//! of SAN validation; an unknown token is never guessed to be prose.

/// A finite opt-in annotation vocabulary. The built-in catalog is always enabled.
/// Additional words must be 3–32 lowercase ASCII letters (excluding x), with at most 32 distinct
/// entries. This grammar cannot shadow a legal SAN, a numeric NAG or a result.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PublisherDialect {
    words: Vec<String>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PublisherAnnotation {
    Nag(u16),
    Raw,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DialectError {
    TooManyWords,
    InvalidWord,
}
impl std::fmt::Display for DialectError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{self:?}")
    }
}
impl std::error::Error for DialectError {}
impl PublisherDialect {
    pub fn standard() -> Self {
        Self::default()
    }
    pub fn with_words(words: &[&str]) -> Result<Self, DialectError> {
        if words.len() > 32 {
            return Err(DialectError::TooManyWords);
        }
        let mut owned = Vec::with_capacity(words.len());
        for word in words {
            if !(3..=32).contains(&word.len())
                || !word.bytes().all(|b| b.is_ascii_lowercase() && b != b'x')
            {
                return Err(DialectError::InvalidWord);
            }
            owned.push((*word).to_owned());
        }
        owned.sort_unstable();
        owned.dedup();
        Ok(Self { words: owned })
    }
    /// Sorted vocabulary for deterministic admission fingerprints.
    pub fn words(&self) -> &[String] {
        &self.words
    }
    /// Complete standalone token classification. Numeric mapping follows the
    /// standard PGN NAG meanings 10 (equal), 13 (unclear), 14/15 (slight),
    /// 16/17 (moderate), 18/19 (decisive). Uncertain publisher marks stay raw.
    #[inline]
    pub fn classify(&self, token: &[u8]) -> Option<PublisherAnnotation> {
        use PublisherAnnotation::*;
        // Typical SAN ends in its target rank. Admission never matches digits.
        if token.last().is_some_and(u8::is_ascii_digit) {
            return None;
        }
        if token == b"," || token == b":" {
            return Some(Raw);
        }
        let trimmed = token
            .strip_suffix(b",")
            .or_else(|| token.strip_suffix(b":"))
            .unwrap_or(token);
        Some(match trimmed {
            b"=" => Nag(10),
            b"+=" | b"+/=" => Nag(14),
            b"=+" | b"=/+" => Nag(15),
            b"+/-" => Nag(16),
            b"-/+" => Nag(17),
            b"+-" => Nag(18),
            b"-+" => Nag(19),
            x if x == "∞".as_bytes() => Nag(13),
            x if x == "⩲".as_bytes() => Nag(14),
            x if x == "⩱".as_bytes() => Nag(15),
            x if x == "±".as_bytes() => Nag(16),
            x if x == "∓".as_bytes() => Nag(17),
            b"-" | b"-/" | b"~" | b"N" | b"D" | b"Z" => Raw,
            x if x == "⌓".as_bytes() || x == "□".as_bytes() => Raw,
            x if (3..=32).contains(&x.len())
                && self.words.binary_search_by(|w| w.as_bytes().cmp(x)).is_ok() =>
            {
                Raw
            }
            _ => return None,
        })
    }
}

/// Conservative per-mark accounting for owned/callback annotation payloads.
/// Unlike the SAN move budget, this includes a fixed event overhead so an
/// arbitrarily long sequence of one-byte marks cannot evade the memory limit.
pub(crate) fn charge_annotation(used: &mut usize, raw_len: usize, max: usize) -> bool {
    let Some(next) = used.checked_add(raw_len).and_then(|n| n.checked_add(64)) else {
        return false;
    };
    if next > max {
        return false;
    }
    *used = next;
    true
}
