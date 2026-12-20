//! Internal Edwards 1994 symbolic NAG table (`Erratum C2`, `N04`).
//!
//! `pgnvault-core` owns this 6-entry table internally with zero `chessdb` dependency.

/// One entry in the Edwards 1994 §10 symbolic-to-numeric NAG table.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub struct SymbolicNag {
    pub spelling: &'static str,
    pub code: u8,
}

/// Complete 6-entry Edwards 1994 symbolic NAG mapping (`!`..`?!` -> `$1`..`$6`).
pub const SYMBOLIC_NAGS: [SymbolicNag; 6] = [
    SymbolicNag {
        spelling: "!",
        code: 1,
    },
    SymbolicNag {
        spelling: "?",
        code: 2,
    },
    SymbolicNag {
        spelling: "!!",
        code: 3,
    },
    SymbolicNag {
        spelling: "??",
        code: 4,
    },
    SymbolicNag {
        spelling: "!?",
        code: 5,
    },
    SymbolicNag {
        spelling: "?!",
        code: 6,
    },
];

/// Map an exact Edwards 1994 symbolic annotation suffix to its numeric NAG code (`1..=6`).
pub fn symbolic_to_nag(spelling: &str) -> Option<u8> {
    match spelling {
        "!" => Some(1),
        "?" => Some(2),
        "!!" => Some(3),
        "??" => Some(4),
        "!?" => Some(5),
        "?!" => Some(6),
        _ => None,
    }
}

/// Map a numeric NAG code (`1..=6`) to its canonical Edwards 1994 symbolic spelling.
pub fn nag_to_symbolic(code: u8) -> Option<&'static str> {
    match code {
        1 => Some("!"),
        2 => Some("?"),
        3 => Some("!!"),
        4 => Some("??"),
        5 => Some("!?"),
        6 => Some("?!"),
        _ => None,
    }
}
