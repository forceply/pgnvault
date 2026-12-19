//! Strict Edwards 1994 SAN resolution over `gigachess =0.6.0` (`REQ-GC-01`, Option A).
//!
//! Uses `gigachess =0.6.0` bitboard & attack primitives (`KNIGHT_ATT`, `KING_ATT`,
//! `PAWN_ATT`, `bishop_attacks`, `rook_attacks`, `queen_attacks`, `is_legal`,
//! `make_move_fast`, `make_move_checkered`, `play_fast`, `play_checkered`) to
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

#[inline(always)]
fn parse_file(b: u8) -> Option<u8> {
    let f = b.wrapping_sub(b'a');
    if f < 8 { Some(f) } else { None }
}

#[inline(always)]
fn parse_rank(b: u8) -> Option<u8> {
    let r = b.wrapping_sub(b'1');
    if r < 8 { Some(r) } else { None }
}

#[inline(always)]
fn parse_square_pair(f_byte: u8, r_byte: u8) -> Option<Square> {
    let f = f_byte.wrapping_sub(b'a');
    let r = r_byte.wrapping_sub(b'1');
    if f < 8 && r < 8 {
        Some(Square::from_coords(f, r))
    } else {
        None
    }
}

#[inline(always)]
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

#[inline(always)]
fn parse_promo_role(b: u8) -> Option<Role> {
    match b {
        b'N' => Some(Role::Knight),
        b'B' => Some(Role::Bishop),
        b'R' => Some(Role::Rook),
        b'Q' => Some(Role::Queen),
        _ => None,
    }
}

#[inline(always)]
fn parse_strict_san_grammar_bytes(bytes: &[u8]) -> Result<(ParsedSan, Option<char>), SanError> {
    let len = bytes.len();
    if len < 2 {
        return Err(SanError::Malformed);
    }

    // Fast path for the two most common forms (~65% of all chess moves):
    // 2-byte quiet pawn push ("e4", "d5") and 3-byte quiet piece move ("Nf3", "Bc4", "O-O")
    let last = bytes[len - 1];
    let (core_bytes, parsed_suffix) = if last == b'+' {
        (&bytes[..len - 1], Some('+'))
    } else if last == b'#' {
        (&bytes[..len - 1], Some('#'))
    } else {
        (bytes, None)
    };

    let clen = core_bytes.len();
    if clen < 2 {
        return Err(SanError::Malformed);
    }

    // Reject double suffixes like "++", "+#", etc.
    let clast = core_bytes[clen - 1];
    if clast == b'+' || clast == b'#' {
        return Err(SanError::Malformed);
    }

    let first = core_bytes[0];

    // Fast path: 2-byte quiet pawn push (e.g. "e4", "d5")
    if clen == 2 {
        let to = parse_square_pair(first, clast).ok_or(SanError::Malformed)?;
        return Ok((
            ParsedSan::Normal {
                role: Role::Pawn,
                from_file: None,
                from_rank: None,
                is_capture: false,
                to,
                promotion: None,
            },
            parsed_suffix,
        ));
    }

    // Fast path: 3-byte quiet piece move or O-O
    if clen == 3 {
        if first == b'O' {
            if core_bytes == b"O-O" {
                return Ok((ParsedSan::Castle { kingside: true }, parsed_suffix));
            }
            return Err(SanError::Malformed);
        }
        if let Some(role) = parse_piece_role(first) {
            let to = parse_square_pair(core_bytes[1], core_bytes[2]).ok_or(SanError::Malformed)?;
            return Ok((
                ParsedSan::Normal {
                    role,
                    from_file: None,
                    from_rank: None,
                    is_capture: false,
                    to,
                    promotion: None,
                },
                parsed_suffix,
            ));
        }
        return Err(SanError::Malformed);
    }

    // Fast path: 4-byte capture or disambiguated piece move ("Nxf3", "exd5", "Nbd2", "R1e2")
    if clen == 4 && core_bytes[2] != b'=' {
        let second = core_bytes[1];
        if let Some(role) = parse_piece_role(first) {
            let to = parse_square_pair(core_bytes[2], core_bytes[3]).ok_or(SanError::Malformed)?;
            if second == b'x' {
                return Ok((
                    ParsedSan::Normal {
                        role,
                        from_file: None,
                        from_rank: None,
                        is_capture: true,
                        to,
                        promotion: None,
                    },
                    parsed_suffix,
                ));
            }
            if let Some(f) = parse_file(second) {
                return Ok((
                    ParsedSan::Normal {
                        role,
                        from_file: Some(f),
                        from_rank: None,
                        is_capture: false,
                        to,
                        promotion: None,
                    },
                    parsed_suffix,
                ));
            }
            if let Some(r) = parse_rank(second) {
                return Ok((
                    ParsedSan::Normal {
                        role,
                        from_file: None,
                        from_rank: Some(r),
                        is_capture: false,
                        to,
                        promotion: None,
                    },
                    parsed_suffix,
                ));
            }
            return Err(SanError::Malformed);
        }
        if second == b'x' {
            let from_file = parse_file(first).ok_or(SanError::Malformed)?;
            let to = parse_square_pair(core_bytes[2], core_bytes[3]).ok_or(SanError::Malformed)?;
            return Ok((
                ParsedSan::Normal {
                    role: Role::Pawn,
                    from_file: Some(from_file),
                    from_rank: None,
                    is_capture: true,
                    to,
                    promotion: None,
                },
                parsed_suffix,
            ));
        }
        return Err(SanError::Malformed);
    }

    // Castling O-O-O
    if first == b'O' {
        if core_bytes == b"O-O-O" {
            return Ok((ParsedSan::Castle { kingside: false }, parsed_suffix));
        }
        return Err(SanError::Malformed);
    }

    // Piece move: ^[NBRQK]([a-h])?([1-8])?(x)?([a-h][1-8])$
    if let Some(role) = parse_piece_role(first) {
        let to = parse_square_pair(core_bytes[clen - 2], core_bytes[clen - 1])
            .ok_or(SanError::Malformed)?;
        let mut prefix = &core_bytes[1..clen - 2];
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

    // Pawn move (capture and/or promotion):
    //   Quiet promo:   ^([a-h][1-8])=([NBRQ])$
    //   Capture:       ^([a-h])x([a-h][1-8])(=([NBRQ]))?$
    let (move_part, promotion) = if clen >= 4 && core_bytes[clen - 2] == b'=' {
        let promo = parse_promo_role(clast).ok_or(SanError::Malformed)?;
        (&core_bytes[..clen - 2], Some(promo))
    } else {
        (core_bytes, None)
    };

    match move_part.len() {
        2 => {
            let to = parse_square_pair(move_part[0], move_part[1]).ok_or(SanError::Malformed)?;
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
            let to = parse_square_pair(move_part[2], move_part[3]).ok_or(SanError::Malformed)?;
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

/// Candidate set produced by bitboard attack lookup before legality filtering.
#[derive(Copy, Clone, Debug)]
enum CandidateSet {
    Castle(Move),
    Normal {
        candidates: u64,
        to: Square,
        promotion: Option<Role>,
        is_ep: bool,
    },
}

/// Compute exact pseudo-legal origin bitboard for parsed strict SAN (zero full-movegen).
#[inline(always)]
fn find_candidates(board: &Board, parsed: ParsedSan) -> Result<CandidateSet, SanError> {
    let turn = board.turn();

    match parsed {
        ParsedSan::Castle { kingside } => {
            let bit = castle_right_bit(turn, kingside);
            if (board.castling_rights() & (1 << bit)) == 0 {
                return Err(SanError::Illegal);
            }
            let ksq = board.king_square(turn);
            let rsq = board.castling_rook_square(bit);
            Ok(CandidateSet::Castle(Move::quiet(ksq, rsq)))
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

            if (occ_us & to_bit) != 0 {
                return Err(SanError::Illegal);
            }

            if role == Role::Pawn {
                let to_rank = to.rank();
                let is_promo_rank = match turn {
                    Color::White => to_rank == 7,
                    Color::Black => to_rank == 0,
                };
                if is_promo_rank != promotion.is_some() {
                    return Err(SanError::Illegal);
                }

                let pawns = board.piece_bb(turn, Role::Pawn);
                let mut is_ep = false;
                let mut candidates = if is_capture {
                    if (occ_them & to_bit) != 0 {
                        PAWN_ATT[turn.other().index()][to_idx] & pawns
                    } else if board.en_passant() == Some(to) {
                        is_ep = true;
                        PAWN_ATT[turn.other().index()][to_idx] & pawns
                    } else {
                        return Err(SanError::Illegal);
                    }
                } else {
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
                if candidates == 0 {
                    return Err(SanError::Illegal);
                }
                return Ok(CandidateSet::Normal {
                    candidates,
                    to,
                    promotion,
                    is_ep,
                });
            }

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
            if candidates == 0 {
                return Err(SanError::Illegal);
            }

            Ok(CandidateSet::Normal {
                candidates,
                to,
                promotion: None,
                is_ep: false,
            })
        }
    }
}

#[inline(always)]
fn resolve_unique_legal_from_candidates(
    board: &Board,
    set: CandidateSet,
) -> Result<Move, SanError> {
    match set {
        CandidateSet::Castle(mv) => {
            if board.is_legal(mv) {
                Ok(mv)
            } else {
                Err(SanError::Illegal)
            }
        }
        CandidateSet::Normal {
            mut candidates,
            to,
            promotion,
            ..
        } => {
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
            matched.ok_or(SanError::Illegal)
        }
    }
}

#[inline(always)]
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
    let (parsed, parsed_suffix) = parse_strict_san_grammar_bytes(token.as_bytes())?;
    let set = find_candidates(board, parsed)?;
    let mv = resolve_unique_legal_from_candidates(board, set)?;

    let needs_suffix_check = suffix_policy == SuffixPolicy::RequireExact
        || (suffix_policy == SuffixPolicy::ValidatePresent && parsed_suffix.is_some());

    let actual_suffix = if needs_suffix_check {
        let mut after = *board;
        after.make_move_checkered(mv);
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

#[inline(always)]
fn resolve_san_strict_and_play_impl<const MAINTAIN_CACHES: bool>(
    board: &mut Board,
    token_bytes: &[u8],
    suffix_policy: SuffixPolicy,
) -> Result<ResolvedSan, SanError> {
    let (parsed, parsed_suffix) = parse_strict_san_grammar_bytes(token_bytes)?;
    let set = find_candidates(board, parsed)?;

    let needs_suffix_check = suffix_policy == SuffixPolicy::RequireExact
        || (suffix_policy == SuffixPolicy::ValidatePresent && parsed_suffix.is_some());

    match set {
        CandidateSet::Castle(mv) => {
            if needs_suffix_check {
                let undo = if MAINTAIN_CACHES {
                    board.play(mv).map_err(|_| SanError::Illegal)?
                } else {
                    board.play_checkered(mv).map_err(|_| SanError::Illegal)?
                };
                let actual = gigachess::san::check_mate_suffix(board);
                if let Err(err) = validate_suffix(parsed_suffix, actual, suffix_policy) {
                    board.unmake_move(mv, undo);
                    return Err(err);
                }
                Ok(ResolvedSan {
                    mv,
                    parsed_suffix,
                    actual_suffix: actual,
                })
            } else {
                if MAINTAIN_CACHES {
                    board.play(mv).map_err(|_| SanError::Illegal)?;
                } else {
                    board.play_fast(mv).map_err(|_| SanError::Illegal)?;
                }
                Ok(ResolvedSan {
                    mv,
                    parsed_suffix,
                    actual_suffix: None,
                })
            }
        }
        CandidateSet::Normal {
            candidates,
            to,
            promotion,
            is_ep,
        } => {
            // Single-candidate fast path (~96% of all chess moves): skip redundant `is_legal`
            // and `is_pseudo_legal` re-verification.
            if (candidates & (candidates - 1)) == 0 {
                let from_sq = Square::new(candidates.trailing_zeros() as u8);
                let cand = Move::new(from_sq, to, promotion);
                if is_ep {
                    if needs_suffix_check {
                        let undo = if MAINTAIN_CACHES {
                            board.play(cand).map_err(|_| SanError::Illegal)?
                        } else {
                            board.play_checkered(cand).map_err(|_| SanError::Illegal)?
                        };
                        let actual = gigachess::san::check_mate_suffix(board);
                        if let Err(err) = validate_suffix(parsed_suffix, actual, suffix_policy) {
                            board.unmake_move(cand, undo);
                            return Err(err);
                        }
                        return Ok(ResolvedSan {
                            mv: cand,
                            parsed_suffix,
                            actual_suffix: actual,
                        });
                    }
                    if MAINTAIN_CACHES {
                        board.play(cand).map_err(|_| SanError::Illegal)?;
                    } else {
                        board.play_fast(cand).map_err(|_| SanError::Illegal)?;
                    }
                    return Ok(ResolvedSan {
                        mv: cand,
                        parsed_suffix,
                        actual_suffix: None,
                    });
                }

                let mover = board.turn();
                if needs_suffix_check {
                    let undo = if MAINTAIN_CACHES {
                        board.make_move_unchecked(cand)
                    } else {
                        board.make_move_checkered(cand)
                    };
                    if board.attackers_to(
                        board.king_square(mover).index() as u8,
                        mover.other(),
                        board.occupied(),
                    ) != 0
                    {
                        board.unmake_move(cand, undo);
                        return Err(SanError::Illegal);
                    }
                    let actual = gigachess::san::check_mate_suffix(board);
                    if let Err(err) = validate_suffix(parsed_suffix, actual, suffix_policy) {
                        board.unmake_move(cand, undo);
                        return Err(err);
                    }
                    return Ok(ResolvedSan {
                        mv: cand,
                        parsed_suffix,
                        actual_suffix: actual,
                    });
                } else {
                    let undo = if MAINTAIN_CACHES {
                        board.make_move_unchecked(cand)
                    } else {
                        board.make_move_fast(cand)
                    };
                    if board.attackers_to(
                        board.king_square(mover).index() as u8,
                        mover.other(),
                        board.occupied(),
                    ) != 0
                    {
                        if MAINTAIN_CACHES {
                            board.unmake_move(cand, undo);
                        } else {
                            board.unmake_move_fast(cand, undo);
                        }
                        return Err(SanError::Illegal);
                    }
                    return Ok(ResolvedSan {
                        mv: cand,
                        parsed_suffix,
                        actual_suffix: None,
                    });
                }
            }

            // Multi-candidate path (~4% of moves): filter by legality to detect ambiguity
            // (including pinned-piece disambiguation), then apply without re-checking legality.
            let mv = resolve_unique_legal_from_candidates(
                board,
                CandidateSet::Normal {
                    candidates,
                    to,
                    promotion,
                    is_ep,
                },
            )?;

            if needs_suffix_check {
                let undo = if MAINTAIN_CACHES {
                    board.make_move_unchecked(mv)
                } else {
                    board.make_move_checkered(mv)
                };
                let actual = gigachess::san::check_mate_suffix(board);
                if let Err(err) = validate_suffix(parsed_suffix, actual, suffix_policy) {
                    board.unmake_move(mv, undo);
                    return Err(err);
                }
                Ok(ResolvedSan {
                    mv,
                    parsed_suffix,
                    actual_suffix: actual,
                })
            } else {
                if MAINTAIN_CACHES {
                    board.make_move_unchecked(mv);
                } else {
                    board.make_move_fast(mv);
                }
                Ok(ResolvedSan {
                    mv,
                    parsed_suffix,
                    actual_suffix: None,
                })
            }
        }
    }
}

/// Resolve a strict Edwards 1994 SAN byte slice and advance `board` in-place while
/// maintaining the incremental Zobrist hash (compatible with `Board::to_board96()`).
///
/// Leaves `board` unchanged on any error (including [`SanError::InvalidSuffix`]).
#[inline]
pub fn resolve_san_strict_and_play_bytes(
    board: &mut Board,
    token_bytes: &[u8],
    suffix_policy: SuffixPolicy,
) -> Result<ResolvedSan, SanError> {
    resolve_san_strict_and_play_impl::<true>(board, token_bytes, suffix_policy)
}

/// Resolve a strict Edwards 1994 SAN byte slice and advance `board` in-place using
/// hash-free `make_move_fast` / `make_move_checkered` (`play_fast` / `play_checkered`).
///
/// Faster than [`resolve_san_strict_and_play_bytes`] when callers do not need incremental
/// Zobrist hashes or `Board::to_board96()` on intermediate plies.
/// Leaves `board` unchanged on any error (including [`SanError::InvalidSuffix`]).
#[inline]
pub fn resolve_san_strict_and_play_fast_bytes(
    board: &mut Board,
    token_bytes: &[u8],
    suffix_policy: SuffixPolicy,
) -> Result<ResolvedSan, SanError> {
    resolve_san_strict_and_play_impl::<false>(board, token_bytes, suffix_policy)
}

/// Resolve a strict Edwards 1994 SAN string token and advance `board` in-place while
/// maintaining the incremental Zobrist hash.
#[inline]
pub fn resolve_san_strict_and_play(
    board: &mut Board,
    token: &str,
    suffix_policy: SuffixPolicy,
) -> Result<ResolvedSan, SanError> {
    resolve_san_strict_and_play_impl::<true>(board, token.as_bytes(), suffix_policy)
}
