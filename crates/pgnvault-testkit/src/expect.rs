//! Deterministic `gigachess =0.6.0` expectation generators for `moves2` and `Board96`.
//!
//! All expected `moves2` wire words and `Board96` snapshots are computed directly
//! from chess rules via `gigachess =0.6.0` public primitives (never guessed from
//! bit layout and never copied from external test suites).

use gigachess::types::NO_EP;
use gigachess::{BOARD96_SIZE, Board, Board96Fields, Color, Move, Role, Square, Variant};

/// Deterministic expectation for a single replayed move.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlyExpectation {
    pub mv: Move,
    pub moves2_word: u16,
    pub moves2_le: [u8; 2],
    pub canonical_san: String,
    pub check_mate_suffix: Option<char>,
    pub raw_board96_after: [u8; BOARD96_SIZE],
    pub canonical_board96_after: [u8; BOARD96_SIZE],
    pub zobrist_canonical: u64,
    pub fen_after: String,
}

/// Deterministic expectation for an ordered sequence of moves from a starting board.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SequenceExpectation {
    pub start_board96: [u8; BOARD96_SIZE],
    pub plies: Vec<PlyExpectation>,
    pub moves2_bytes: Vec<u8>,
    pub final_board96_raw: [u8; BOARD96_SIZE],
    pub final_board96_canonical: [u8; BOARD96_SIZE],
    pub final_fen: String,
    pub final_zobrist_canonical: u64,
}

/// Normalize a `gigachess::Board` to legal-only en passant (`Erratum C4(d)`, `N05`).
///
/// If `board.en_passant()` is set but `board.legal_en_passant()` is `None`
/// (either no enemy pawn can capture or the EP capture is horizontally pinned),
/// clears `ep` to `NO_EP` and refreshes Zobrist/checkers caches via `Board::from_board96_fields`.
pub fn normalize_legal_ep(board: &Board) -> Board {
    let legal_ep = board
        .legal_en_passant()
        .map_or(NO_EP, |sq| sq.index() as u8);
    let current_ep = board.en_passant().map_or(NO_EP, |sq| sq.index() as u8);
    if legal_ep == current_ep {
        return *board;
    }

    let raw = board
        .to_board96()
        .expect("playable gigachess Board must encode to Board96");
    let mut roles = [0u64; 6];
    for (i, slot) in roles.iter_mut().enumerate() {
        *slot = u64::from_le_bytes(raw[i * 8..i * 8 + 8].try_into().unwrap());
    }
    let colors = [
        u64::from_le_bytes(raw[48..56].try_into().unwrap()),
        u64::from_le_bytes(raw[56..64].try_into().unwrap()),
    ];
    let kings = [raw[64], raw[65]];
    let castling_rooks = [raw[66], raw[67], raw[68], raw[69]];
    let fields = Board96Fields {
        roles,
        colors,
        kings,
        castling_rooks,
        turn: board.turn(),
        rights: board.castling_rights(),
        ep: legal_ep,
        halfmove: board.halfmove_clock(),
        fullmove: board.fullmove_number(),
        chess960: board.is_chess960(),
    };
    let normalized = Board::from_board96_fields(fields)
        .expect("legal-EP-normalized Board96Fields must be valid");
    assert_eq!(normalized.en_passant(), board.legal_en_passant());
    assert_eq!(normalized.legal_en_passant(), board.legal_en_passant());
    normalized
}

/// Encode a `Board` into canonical legal-EP-normalized `Board96` bytes (`N05`).
pub fn canonical_board96(board: &Board) -> [u8; BOARD96_SIZE] {
    let norm = normalize_legal_ep(board);
    let bytes = norm
        .to_board96()
        .expect("normalized Board must encode to Board96");
    let roundtrip = Board::from_board96(&bytes).expect("Board96 round-trip must succeed");
    assert_eq!(roundtrip.to_board96().unwrap(), bytes);
    bytes
}

/// Construct a canonical `gigachess::Move` from explicit coordinates and verify legality.
///
/// For castling (both standard and Chess960), pass king-from and rook-to squares per
/// `gigachess` canonical king-to-rook representation.
pub fn legal_move(board: &Board, from: &str, to: &str, promo: Option<Role>) -> Move {
    let f = Square::from_alg(from).unwrap_or_else(|| panic!("invalid from square: {from}"));
    let t = Square::from_alg(to).unwrap_or_else(|| panic!("invalid to square: {to}"));
    let mv = Move::new(f, t, promo);
    assert!(
        board.is_legal(mv),
        "expected legal move {from}-{to} ({promo:?}) in FEN `{}`",
        board.to_fen()
    );
    mv
}

/// Construct a `Move` from explicit coordinates and assert it is ILLEGAL on `board`.
pub fn assert_illegal_move(board: &Board, from: &str, to: &str, promo: Option<Role>) {
    let f = Square::from_alg(from).unwrap_or_else(|| panic!("invalid from square: {from}"));
    let t = Square::from_alg(to).unwrap_or_else(|| panic!("invalid to square: {to}"));
    let mv = Move::new(f, t, promo);
    assert!(
        !board.is_legal(mv),
        "expected ILLEGAL move {from}-{to} ({promo:?}) in FEN `{}`",
        board.to_fen()
    );
}

/// Parse a starting board with explicit `Variant` (`Standard` or `Chess960`).
pub fn board_from_fen(fen: &str, variant: Variant) -> Board {
    gigachess::fen::parse_fen_with_variant(fen, variant)
        .unwrap_or_else(|e| panic!("failed to parse FEN `{fen}` ({variant:?}): {e:?}"))
}

/// Replay a sequence of explicit coordinate moves using `Board::play` (which keeps
/// `checkers_bb()` valid for `check_mate_suffix`) and emit deterministic `moves2` + `Board96`.
pub fn replay_moves(start: &Board, steps: &[(&str, &str, Option<Role>)]) -> SequenceExpectation {
    let mut board = *start;
    let start_board96 = canonical_board96(&board);
    let mut plies = Vec::with_capacity(steps.len());
    let mut moves2_bytes = Vec::with_capacity(steps.len() * 2);

    for &(from, to, promo) in steps {
        let mv = legal_move(&board, from, to, promo);
        let canonical_san = gigachess::san::move_to_san(&board, mv)
            .expect("legal move must render to canonical SAN")
            .to_string();
        board
            .play(mv)
            .expect("verified legal move must play cleanly");
        let suffix = gigachess::san::check_mate_suffix(&board);
        let raw_b96 = board.to_board96().expect("Board96 encode must succeed");
        let norm = normalize_legal_ep(&board);
        let can_b96 = norm.to_board96().expect("canonical Board96 must encode");
        let le = mv.word().to_le_bytes();
        moves2_bytes.extend_from_slice(&le);

        plies.push(PlyExpectation {
            mv,
            moves2_word: mv.word(),
            moves2_le: le,
            canonical_san,
            check_mate_suffix: suffix,
            raw_board96_after: raw_b96,
            canonical_board96_after: can_b96,
            zobrist_canonical: norm.zobrist(),
            fen_after: board.to_fen(),
        });
    }

    let final_raw = board.to_board96().expect("final Board96 encode");
    let final_norm = normalize_legal_ep(&board);
    let final_can = final_norm.to_board96().expect("final canonical Board96");

    SequenceExpectation {
        start_board96,
        plies,
        moves2_bytes,
        final_board96_raw: final_raw,
        final_board96_canonical: final_can,
        final_fen: board.to_fen(),
        final_zobrist_canonical: final_norm.zobrist(),
    }
}

/// Helper: confirm a castling move (kingside or queenside) uses `gigachess` king-to-rook encoding.
pub fn castling_move(board: &Board, color: Color, kingside: bool) -> Move {
    let ksq = board.king_square(color);
    let bit = gigachess::types::castle_right_bit(color, kingside);
    assert_ne!(
        board.castling_rights() & (1 << bit),
        0,
        "castling right {color:?} kingside={kingside} missing in `{}`",
        board.to_fen()
    );
    let rsq = board.castling_rook_square(bit);
    Move::quiet(ksq, rsq)
}
