//! Private projection-only replay board. The exact pinned ChessDB-exec 0.5.0
//! observer and exact probe read logical occupation, rights, legal EP,
//! move labels, checkers and terminal move counts, never cached hash.
//! No Board reference, snapshot, hash or conversion API is exposed.
//! A future observer/dependency upgrade must re-audit this contract.
use chessdb::OccurrenceRef;
use chessdb::query::{MoveLabels, QueryError};
use chessdb_exec::query::{ExactPositionProbeState, ExactProbeResult, ReplayState};
use gigachess::{Board, Move};

#[derive(Clone, Copy)]
pub(crate) struct QueryBoard(Board);

impl QueryBoard {
    #[inline]
    pub(crate) fn new(start: Board) -> Self {
        Self(start)
    }
    #[inline]
    pub(crate) fn observe(
        &self,
        state: &mut ReplayState<'_>,
        labels: MoveLabels,
        endpoint: OccurrenceRef<'_>,
    ) -> Result<(), QueryError> {
        state.observe_native(&self.0, labels, endpoint)
    }
    #[inline]
    pub(crate) fn probe(&self, state: &mut ExactPositionProbeState<'_>) -> ExactProbeResult {
        state.observe_board(&self.0)
    }
    #[inline]
    pub(crate) fn advance_probe(&mut self, state: &mut ExactPositionProbeState<'_>, word: u16) {
        state.advance_move(&self.0, word);
        self.advance(word);
    }
    #[inline]
    pub(crate) fn advance(&mut self, word: u16) {
        // Admitted and validated words only; discarded Undo and stale hash
        // never leave this private wrapper.
        self.0.make_move_checkered(Move::from_word(word));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chessdb::query::ExactPosition;
    use chessdb_exec::query::ExactPositionProbe;
    use gigachess::{Variant, fen::parse_fen_with_variant, san::san_to_move};

    fn step(full: &mut Board, query: &mut QueryBoard, mv: Move) {
        full.play(mv).unwrap();
        query.advance(mv.word());
        assert_eq!(query.0.to_fen(), full.to_fen());
        assert_eq!(query.0.in_check(), full.in_check());
        assert_eq!(query.0.count_legal_moves(), full.count_legal_moves());
        assert_eq!(query.0.legal_en_passant(), full.legal_en_passant());
        let exact = ExactPosition::from_board(full);
        assert!(exact.holds(&query.0));
        let probe = ExactPositionProbe::new(&exact);
        assert_eq!(query.probe(&mut probe.state()), ExactProbeResult::Match);
        assert_eq!(full.zobrist(), full.zobrist_full());
    }

    #[test]
    fn private_projection_matches_full_state_on_special_transitions() {
        let mut full = Board::startpos();
        let mut query = QueryBoard::new(full);
        for san in ["e4", "a6", "e5", "d5", "exd6"] {
            let mv = san_to_move(&full, san).unwrap();
            step(&mut full, &mut query, mv);
        }
        assert_ne!(query.0.zobrist(), full.zobrist());
        // A null transition and copied sibling each retain independent live
        // checker state. The actual borrowed observer never sees the hash.
        step(&mut full, &mut query, Move::NULL);
        let mut sibling_full = full;
        let mut sibling = query;
        let mv = sibling_full.legal_moves().into_iter().next().unwrap();
        step(&mut sibling_full, &mut sibling, mv);
        assert_eq!(query.0.to_fen(), full.to_fen());

        for (fen, variant, san) in [
            (
                "k3r3/8/8/3pP3/8/8/8/4K3 w - d6 0 1",
                Variant::Standard,
                "Kd1",
            ),
            (
                "4k3/8/8/8/8/8/8/1R1K2R1 w BG - 0 1",
                Variant::Chess960,
                "O-O",
            ),
            (
                "4k3/P7/8/8/8/8/8/4K3 w - - 0 1",
                Variant::Standard,
                "a8=Q+",
            ),
        ] {
            let mut full = parse_fen_with_variant(fen, variant).unwrap();
            let mut query = QueryBoard::new(full);
            if fen.contains("d6") {
                assert!(full.en_passant().is_some());
                assert!(full.legal_en_passant().is_none());
            }
            let mv = san_to_move(&full, san).unwrap();
            step(&mut full, &mut query, mv);
        }
    }
}
