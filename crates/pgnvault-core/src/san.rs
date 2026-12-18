//! Strict Edwards 1994 SAN resolution over `gigachess =0.6.0` (`REQ-GC-01`, Option A).
//!
//! Uses `gigachess =0.6.0` bitboard & attack primitives (`KNIGHT_ATT`, `KING_ATT`,
//! `PAWN_ATT`, `bishop_attacks`, `rook_attacks`, `queen_attacks`, `is_legal`) to
//! resolve SAN directly without full move generation, enforcing strict Edwards 1994
//! §8.2.3 grammar, exact capture flag (`x`), legal-move disambiguation (including
//! pinned pieces), standard & Chess960 castling, and check/mate [`SuffixPolicy`].

use gigachess::attacks::{bishop_attacks, queen_attacks, rook_attacks};
use gigachess::bitboard::{KING_ATT, KNIGHT_ATT, PAWN_ATT, pop_lsb};
use gigachess::types::castle_right_bit;
use gigachess::{Board, Color, Move, Role, Square};

use crate::policy::SuffixPolicy;

const FILE_A_MASK: u64 = 0x0101_0101_0101_0101;
const RANK_1_MASK: u64 = 0x0000_0000_0000_00FF;

/// Typed SAN resolution errors required by `N05` and `REQ-GC-01` (Option A).
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub enum SanError {
    /// Violates strict Edwards 1994 SAN grammar (e.g., `0-0`, `OO`, `Pe4`, `e8Q`, `X`, `--`/`Z0`, empty).
    Malformed,
    /// Syntactically valid SAN, but no legal move matches (including wrong capture flag `x`,
    /// pinned mover, blocked/attacked Chess960 castling transit, or illegal promotion).
    Illegal,
    /// Syntactically valid SAN matching two or more distinct legal moves (insufficient disambiguation).
    Ambiguous,
    /// Move is uniquely legal, but trailing `+` or `#` violates the active [`SuffixPolicy`].
    InvalidSuffix {
        found: Option<char>,
        expected: Option<char>,
    },
}

/// Result of resolving a strict Edwards 1994 SAN token against a `gigachess::Board`.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct ResolvedSan {
    pub mv: Move,
    pub parsed_suffix: Option<char>,
    pub actual_suffix: Option<char>,
}

#[derive(Copy, Clone, Debug)]
enum ParsedSan {
    Castle {
        kingside: bool,
    },
    Normal {
        role: Role,
        from_file: Option<u8>,
        from_rank: Option<u8>,
        is_capture: bool,
        to: Square,
        promotion: Option<Role>,
    },
}

#[inline]
fn parse_file(b: u8) -> Option<u8> {
    if (b'a'..=b'h').contains(&b) {
        Some(b - b'a')
    } else {
        None
    }
}

#[inline]
fn parse_rank(b: u8) -> Option<u8> {
    if (b'1'..=b'8').contains(&b) {
        Some(b - b'1')
    } else {
        None
    }
}

#[inline]
fn parse_square(bytes: &[u8]) -> Option<Square> {
    if bytes.len() != 2 {
        return None;
    }
    let f = parse_file(bytes[0])?;
    let r = parse_rank(bytes[1])?;
    Some(Square::from_coords(f, r))
}

#[inline]
fn parse_piece_role(b: u8) -> Option<Role> {
    match b {
        b'N' => Some(Role::Knight),
        b'B' => Some(Role::Bishop),
        b'R' => Some(Role::Rook),
        b'Q' => Some(Role::Queen),
        b'K' => Some(Role::King),
        _ => None,
    }
}

#[inline]
fn parse_promo_role(b: u8) -> Option<Role> {
    match b {
        b'N' => Some(Role::Knight),
        b'B' => Some(Role::Bishop),
        b'R' => Some(Role::Rook),
        b'Q' => Some(Role::Queen),
        _ => None,
    }
}

#[inline]
fn parse_strict_san_grammar(token: &str) -> Result<(ParsedSan, Option<char>), SanError> {
    let bytes = token.as_bytes();
    if bytes.is_empty() {
        return Err(SanError::Malformed);
    }

    // Optional single trailing '+' or '#'
    let (core_bytes, parsed_suffix) = match *bytes.last().unwrap() {
        b'+' => (&bytes[..bytes.len() - 1], Some('+')),
        b'#' => (&bytes[..bytes.len() - 1], Some('#')),
        _ => (bytes, None),
    };

    if core_bytes.is_empty() {
        return Err(SanError::Malformed);
    }

    // Reject double suffixes like "++", "+#", etc.
    if matches!(core_bytes.last(), Some(b'+' | b'#')) {
        return Err(SanError::Malformed);
    }

    // Castling: strict Edwards 1994 uppercase 'O' only.
    if core_bytes == b"O-O" {
        return Ok((ParsedSan::Castle { kingside: true }, parsed_suffix));
    }
    if core_bytes == b"O-O-O" {
        return Ok((ParsedSan::Castle { kingside: false }, parsed_suffix));
    }

    // Piece move: ^[NBRQK]([a-h])?([1-8])?(x)?([a-h][1-8])$
    if let Some(role) = parse_piece_role(core_bytes[0]) {
        let rest = &core_bytes[1..];
        if rest.len() < 2 {
            return Err(SanError::Malformed);
        }
        let to = parse_square(&rest[rest.len() - 2..]).ok_or(SanError::Malformed)?;
        let mut prefix = &rest[..rest.len() - 2];
        let is_capture = if prefix.last() == Some(&b'x') {
            prefix = &prefix[..prefix.len() - 1];
            true
        } else {
            false
        };
        let (from_file, from_rank) = match prefix.len() {
            0 => (None, None),
            1 => {
                if let Some(f) = parse_file(prefix[0]) {
                    (Some(f), None)
                } else if let Some(r) = parse_rank(prefix[0]) {
                    (None, Some(r))
                } else {
                    return Err(SanError::Malformed);
                }
            }
            2 => {
                let f = parse_file(prefix[0]).ok_or(SanError::Malformed)?;
                let r = parse_rank(prefix[1]).ok_or(SanError::Malformed)?;
                (Some(f), Some(r))
            }
            _ => return Err(SanError::Malformed),
        };
        return Ok((
            ParsedSan::Normal {
                role,
                from_file,
                from_rank,
                is_capture,
                to,
                promotion: None,
            },
            parsed_suffix,
        ));
    }

    // Pawn move:
    //   Quiet:   ^([a-h][1-8])(=([NBRQ]))?$
    //   Capture: ^([a-h])x([a-h][1-8])(=([NBRQ]))?$
    let (move_part, promotion) =
        if core_bytes.len() >= 2 && core_bytes[core_bytes.len() - 2] == b'=' {
            let promo = parse_promo_role(*core_bytes.last().unwrap()).ok_or(SanError::Malformed)?;
            (&core_bytes[..core_bytes.len() - 2], Some(promo))
        } else {
            (core_bytes, None)
        };

    match move_part.len() {
        2 => {
            let to = parse_square(move_part).ok_or(SanError::Malformed)?;
            Ok((
                ParsedSan::Normal {
                    role: Role::Pawn,
                    from_file: None,
                    from_rank: None,
                    is_capture: false,
                    to,
                    promotion,
                },
                parsed_suffix,
            ))
        }
        4 => {
            let from_file = parse_file(move_part[0]).ok_or(SanError::Malformed)?;
            if move_part[1] != b'x' {
                return Err(SanError::Malformed);
            }
            let to = parse_square(&move_part[2..4]).ok_or(SanError::Malformed)?;
            Ok((
                ParsedSan::Normal {
                    role: Role::Pawn,
                    from_file: Some(from_file),
                    from_rank: None,
                    is_capture: true,
                    to,
                    promotion,
                },
                parsed_suffix,
            ))
        }
        _ => Err(SanError::Malformed),
    }
}

/// Bitboard-targeted legal move lookup for parsed strict SAN (zero full-movegen).
#[inline]
fn resolve_parsed_move(board: &Board, parsed: ParsedSan) -> Result<Move, SanError> {
    let turn = board.turn();

    match parsed {
        ParsedSan::Castle { kingside } => {
            let bit = castle_right_bit(turn, kingside);
            if (board.castling_rights() & (1 << bit)) == 0 {
                return Err(SanError::Illegal);
            }
            let ksq = board.king_square(turn);
            let rsq = board.castling_rook_square(bit);
            let candidate = Move::quiet(ksq, rsq);
            if !board.is_legal(candidate) {
                return Err(SanError::Illegal);
            }
            Ok(candidate)
        }
        ParsedSan::Normal {
            role,
            from_file,
            from_rank,
            is_capture,
            to,
            promotion,
        } => {
            let to_idx = to.index();
            let to_bit = to.bit();
            let occ_us = board.occ_color(turn);
            let occ_them = board.occ_color(turn.other());

            // Cannot land on own piece (castling is handled separately via ParsedSan::Castle).
            if (occ_us & to_bit) != 0 {
                return Err(SanError::Illegal);
            }

            if role == Role::Pawn {
                // Promotion rank check
                let to_rank = to.rank();
                let is_promo_rank = match turn {
                    Color::White => to_rank == 7,
                    Color::Black => to_rank == 0,
                };
                if is_promo_rank != promotion.is_some() {
                    return Err(SanError::Illegal);
                }

                let pawns = board.piece_bb(turn, Role::Pawn);
                let mut candidates = if is_capture {
                    // Must capture enemy piece on `to`, or legal en passant on `to`
                    let target_ok = (occ_them & to_bit) != 0 || board.en_passant() == Some(to);
                    if !target_ok {
                        return Err(SanError::Illegal);
                    }
                    // Pawns of `turn` attacking `to` are on squares attacked from `to` by `turn.other()`
                    PAWN_ATT[turn.other().index()][to_idx] & pawns
                } else {
                    // Quiet pawn push: destination must be empty
                    if (occ_them & to_bit) != 0 {
                        return Err(SanError::Illegal);
                    }
                    let occ = occ_us | occ_them;
                    match turn {
                        Color::White => {
                            if to_rank < 2 {
                                return Err(SanError::Illegal);
                            }
                            let one_back = to_idx - 8;
                            if (pawns & (1u64 << one_back)) != 0 {
                                1u64 << one_back
                            } else if to_rank == 3 && (occ & (1u64 << one_back)) == 0 {
                                let two_back = to_idx - 16;
                                pawns & (1u64 << two_back)
                            } else {
                                0
                            }
                        }
                        Color::Black => {
                            if to_rank > 5 {
                                return Err(SanError::Illegal);
                            }
                            let one_back = to_idx + 8;
                            if (pawns & (1u64 << one_back)) != 0 {
                                1u64 << one_back
                            } else if to_rank == 4 && (occ & (1u64 << one_back)) == 0 {
                                let two_back = to_idx + 16;
                                pawns & (1u64 << two_back)
                            } else {
                                0
                            }
                        }
                    }
                };

                if let Some(f) = from_file {
                    candidates &= FILE_A_MASK << f;
                }
                if let Some(r) = from_rank {
                    candidates &= RANK_1_MASK << (r * 8);
                }

                let mut matched: Option<Move> = None;
                while candidates != 0 {
                    let from_sq = Square::new(pop_lsb(&mut candidates));
                    let cand = Move::new(from_sq, to, promotion);
                    if board.is_legal(cand) {
                        if matched.is_some() {
                            return Err(SanError::Ambiguous);
                        }
                        matched = Some(cand);
                    }
                }
                return matched.ok_or(SanError::Illegal);
            }

            // Non-pawn piece: capture flag `x` must match occupancy of `to`
            let target_is_enemy = (occ_them & to_bit) != 0;
            if target_is_enemy != is_capture {
                return Err(SanError::Illegal);
            }

            let pieces = board.piece_bb(turn, role);
            if pieces == 0 {
                return Err(SanError::Illegal);
            }

            let occ = occ_us | occ_them;
            let mut candidates = match role {
                Role::Knight => KNIGHT_ATT[to_idx] & pieces,
                Role::King => KING_ATT[to_idx] & pieces,
                Role::Bishop => bishop_attacks(to_idx as u8, occ) & pieces,
                Role::Rook => rook_attacks(to_idx as u8, occ) & pieces,
                Role::Queen => queen_attacks(to_idx as u8, occ) & pieces,
                Role::Pawn => unreachable!(),
            };

            if let Some(f) = from_file {
                candidates &= FILE_A_MASK << f;
            }
            if let Some(r) = from_rank {
                candidates &= RANK_1_MASK << (r * 8);
            }

            let mut matched: Option<Move> = None;
            while candidates != 0 {
                let from_sq = Square::new(pop_lsb(&mut candidates));
                let cand = Move::quiet(from_sq, to);
                if board.is_legal(cand) {
                    if matched.is_some() {
                        return Err(SanError::Ambiguous);
                    }
                    matched = Some(cand);
                }
            }

            matched.ok_or(SanError::Illegal)
        }
    }
}

#[inline]
fn validate_suffix(
    parsed_suffix: Option<char>,
    actual_suffix: Option<char>,
    suffix_policy: SuffixPolicy,
) -> Result<(), SanError> {
    match suffix_policy {
        SuffixPolicy::Ignore => Ok(()),
        SuffixPolicy::ValidatePresent => {
            if parsed_suffix.is_some() && parsed_suffix != actual_suffix {
                Err(SanError::InvalidSuffix {
                    found: parsed_suffix,
                    expected: actual_suffix,
                })
            } else {
                Ok(())
            }
        }
        SuffixPolicy::RequireExact => {
            if parsed_suffix != actual_suffix {
                Err(SanError::InvalidSuffix {
                    found: parsed_suffix,
                    expected: actual_suffix,
                })
            } else {
                Ok(())
            }
        }
    }
}

/// Resolve a strict Edwards 1994 SAN token directly over `gigachess =0.6.0` bitboard primitives.
pub fn resolve_san_strict(
    board: &Board,
    token: &str,
    suffix_policy: SuffixPolicy,
) -> Result<ResolvedSan, SanError> {
    let (parsed, parsed_suffix) = parse_strict_san_grammar(token)?;
    let mv = resolve_parsed_move(board, parsed)?;

    let needs_suffix_check = suffix_policy == SuffixPolicy::RequireExact
        || (suffix_policy == SuffixPolicy::ValidatePresent && parsed_suffix.is_some());

    let actual_suffix = if needs_suffix_check {
        let mut after = *board;
        after.play(mv).map_err(|_| SanError::Illegal)?;
        let actual = gigachess::san::check_mate_suffix(&after);
        validate_suffix(parsed_suffix, actual, suffix_policy)?;
        actual
    } else {
        None
    };

    Ok(ResolvedSan {
        mv,
        parsed_suffix,
        actual_suffix,
    })
}

/// Resolve a strict Edwards 1994 SAN token and advance `board` in-place in a single `play()`.
///
/// If suffix validation fails, `board` is restored to its pre-move state before returning `Err`.
pub fn resolve_san_strict_and_play(
    board: &mut Board,
    token: &str,
    suffix_policy: SuffixPolicy,
) -> Result<ResolvedSan, SanError> {
    let (parsed, parsed_suffix) = parse_strict_san_grammar(token)?;
    let mv = resolve_parsed_move(board, parsed)?;

    let needs_suffix_check = suffix_policy == SuffixPolicy::RequireExact
        || (suffix_policy == SuffixPolicy::ValidatePresent && parsed_suffix.is_some());

    let pre = if needs_suffix_check {
        Some(*board)
    } else {
        None
    };
    board.play(mv).map_err(|_| SanError::Illegal)?;

    let actual_suffix = if needs_suffix_check {
        let actual = gigachess::san::check_mate_suffix(board);
        if let Err(err) = validate_suffix(parsed_suffix, actual, suffix_policy) {
            if let Some(saved) = pre {
                *board = saved;
            }
            return Err(err);
        }
        actual
    } else {
        None
    };

    Ok(ResolvedSan {
        mv,
        parsed_suffix,
        actual_suffix,
    })
}
