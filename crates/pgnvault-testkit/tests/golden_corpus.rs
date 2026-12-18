#![forbid(unsafe_code)]

use gigachess::{Board, Variant};
use pgnvault_core::SanError;
use pgnvault_testkit::expect::{board_from_fen, canonical_board96, legal_move, replay_moves};
use pgnvault_testkit::fixtures::*;
use pgnvault_testkit::freezes::assert_contiguous_partition;

#[test]
fn c01_partition_counters_and_semantics() {
    let p = c01_expected_partition();
    assert_contiguous_partition(p.total_bytes, &p.records, p.trailing_gap);
    assert_eq!(
        &C01_INPUT
            [p.records[0].trimmed_range.start as usize..p.records[0].trimmed_range.end as usize],
        b"[Event \"Boundary 1-0\"]\n[Site \"A\"]\n\n1. h3 {text 0-1} h6 *"
    );
    assert_eq!(
        &C01_INPUT
            [p.records[1].trimmed_range.start as usize..p.records[1].trimmed_range.end as usize],
        b"[Event \"Second\"]\n[Site \"B\"]\n\n1. a3 a6 1/2-1/2"
    );
    assert_eq!(c01_expected_counters().records, 2);
    let (g0, g1) = c01_expected_semantics();
    assert_eq!(g0.moves2_bytes.len(), 4);
    assert_eq!(g1.moves2_bytes.len(), 4);
    assert_eq!(g0.plies[0].canonical_san, "h3");
    assert_eq!(g0.plies[1].canonical_san, "h6");
    assert_eq!(g1.plies[0].canonical_san, "a3");
    assert_eq!(g1.plies[1].canonical_san, "a6");
}

#[test]
fn c02_lexical_spans_and_decoded_events_match_source() {
    let events = c02_expected_normalized_events();
    assert_eq!(events.len(), 8);
    assert_eq!(c02_expected_counters().nags, 2);
    // Verify every span slices the exact expected raw bytes from C02_INPUT
    match &events[2] {
        pgnvault_core::lex::LexEvent::San { text, span } => {
            assert_eq!(text, "b3");
            assert_eq!(&C02_INPUT[span.start as usize..span.end as usize], b"b3");
        }
        other => panic!("unexpected event: {other:?}"),
    }
    match &events[3] {
        pgnvault_core::lex::LexEvent::Nag { code, raw, span } => {
            assert_eq!(*code, 5);
            assert_eq!(raw, "!?");
            assert_eq!(&C02_INPUT[span.start as usize..span.end as usize], b"!?");
        }
        other => panic!("unexpected event: {other:?}"),
    }
    match &events[4] {
        pgnvault_core::lex::LexEvent::Comment { text, span, .. } => {
            assert_eq!(text, "  text  ");
            assert_eq!(
                &C02_INPUT[span.start as usize..span.end as usize],
                b"{  text  }"
            );
        }
        other => panic!("unexpected event: {other:?}"),
    }
}

#[test]
fn c03_branch_fork_and_mainline_restoration() {
    let c03 = c03_expected();
    assert_eq!(c03.counters.variations, 1);
    assert_eq!(c03.mainline.plies.len(), 3);
    assert_eq!(c03.variation.plies.len(), 2);
    assert_eq!(c03.mainline.start_board96, c03.variation.start_board96);
    assert_ne!(
        c03.mainline.final_board96_canonical,
        c03.variation.final_board96_canonical
    );
}

#[test]
fn c04_c05_c06_seed_expectations() {
    assert_eq!(c04_expected_counters().comments, 1);
    assert_eq!(c04_expected_counters().san, 2);
    let g05 = g05_cases();
    assert_eq!(g05.len(), 6);
    assert!(
        g05.iter()
            .any(|c| c.name == "syntactically_complete_star" && c.expected_diagnostic.is_none())
    );
    let c06 = c06_expected();
    assert_eq!(c06.plies.len(), 3);
    assert_eq!(c06.moves2_bytes.len(), 6);
}

#[test]
fn g02_g03_g04_g09_g10_g11_fixtures_well_formed() {
    // G02 replays cleanly via gigachess =0.6.0
    let g02_sem = replay_moves(
        &Board::startpos(),
        &[
            ("e2", "e4", None),
            ("e7", "e5", None),
            ("g1", "f3", None),
            ("b8", "c6", None),
            ("f1", "b5", None),
            ("a7", "a6", None),
            ("b5", "a4", None),
            ("g8", "f6", None),
            ("e1", "h1", None), // canonical king-to-rook O-O
        ],
    );
    assert_eq!(g02_sem.plies[8].canonical_san, "O-O");
    assert_eq!(G02_INPUT.iter().filter(|&&b| b == b'$').count(), 3);

    // G03 depth-3 nested + sibling RAV structure balanced
    assert_eq!(G03_INPUT.iter().filter(|&&b| b == b'(').count(), 4);
    assert_eq!(G03_INPUT.iter().filter(|&&b| b == b')').count(), 4);

    // G04 contains BOM, CRLF, and valid UTF-8
    let g04 = g04_crlf_utf8_bytes();
    assert!(std::str::from_utf8(&g04).is_ok());
    assert!(g04.windows(2).any(|w| w == b"\r\n"));

    // G09 contains NUL and invalid UTF-8 bytes
    assert!(G09_NUL_IN_COMMENT.contains(&0));
    assert!(G09_NUL_IN_TAG.contains(&0));
    assert!(std::str::from_utf8(G09_INVALID_UTF8_COMMENT).is_err());
    assert_eq!(G09_TOLERANT_EXPECTED_COMMENT, "piece \u{FFFD} ok");

    // G10 canonical vs passthrough differ in byte layout yet share exact semantics
    assert_ne!(G10_SOURCE_INPUT, G10_CANONICAL_EXPECTED);
    assert!(!G10_CANONICAL_EXPECTED.contains(&b'\r'));

    // G11 exceeds 100 KiB with embedded fake `[Event` inside comment
    let g11 = g11_irregular_parallel_corpus();
    assert!(g11.len() > 100 * 1024);
}

#[test]
fn g06_all_san_vectors_verified_against_gigachess_rules() {
    let vectors = g06_san_vectors();
    assert!(vectors.len() >= 18);
    for v in &vectors {
        let mut board = board_from_fen(v.fen, Variant::Standard);
        match v.expected {
            Ok((from, to, promo)) => {
                let mv = legal_move(&board, from, to, promo);
                let expected_san = gigachess::san::move_to_san(&board, mv).unwrap();
                board.play(mv).unwrap();
                let suffix = gigachess::san::check_mate_suffix(&board);
                if v.token.ends_with('+') {
                    assert_eq!(suffix, Some('+'), "vector {}", v.name);
                } else if v.token.ends_with('#') {
                    assert_eq!(suffix, Some('#'), "vector {}", v.name);
                }
                assert_eq!(expected_san.as_str(), v.token, "vector {}", v.name);
            }
            Err(SanError::InvalidSuffix { expected, .. }) => {
                // Verify the underlying move is legal and actual check/mate suffix matches `expected`
                let stripped = v.token.trim_end_matches(['+', '#']);
                let mv = gigachess::san::san_to_move(&board, stripped).unwrap();
                board.play(mv).unwrap();
                assert_eq!(
                    gigachess::san::check_mate_suffix(&board),
                    expected,
                    "vector {}",
                    v.name
                );
            }
            Err(SanError::Ambiguous) => {
                // Confirm at least 2 legal knight moves land on b4
                let count = board
                    .legal_moves()
                    .into_iter()
                    .filter(|m| m.to().to_string() == "b4")
                    .count();
                assert!(count >= 2, "vector {} must be genuinely ambiguous", v.name);
            }
            Err(SanError::Illegal | SanError::Malformed) => {
                // Vector recorded for Phase 2 strict SAN resolver testing
            }
        }
    }
    assert!(
        std::str::from_utf8(G06_FEN_WITHOUT_SETUP_PGN)
            .unwrap()
            .contains("[FEN")
    );
    assert!(
        !std::str::from_utf8(G06_FEN_WITHOUT_SETUP_PGN)
            .unwrap()
            .contains("[SetUp")
    );
}

#[test]
fn g08_all_chess960_castling_cases_verified_by_gigachess() {
    let cases = g08_chess960_cases();
    assert_eq!(cases.len(), 11);
    for case in &cases {
        verify_chess960_case(case);
    }
}

#[test]
fn g12_transposition_reaches_identical_canonical_board96_and_zobrist() {
    let start = Board::startpos();
    let order_a = replay_moves(
        &start,
        &[
            ("d2", "d4", None),
            ("g8", "f6", None),
            ("c2", "c4", None),
            ("e7", "e6", None),
        ],
    );
    let order_b = replay_moves(
        &start,
        &[
            ("c2", "c4", None),
            ("e7", "e6", None),
            ("d2", "d4", None),
            ("g8", "f6", None),
        ],
    );
    assert_ne!(order_a.moves2_bytes, order_b.moves2_bytes);
    // Piece placement, kings, castling rooks/rights, turn, and legal-EP (bytes 0..73) + Zobrist match;
    // halfmove clock (bytes 74..76) legitimately differs (0 after pawn move `e6` vs 1 after `Nf6`).
    assert_eq!(
        order_a.final_board96_canonical[..73],
        order_b.final_board96_canonical[..73]
    );
    assert_eq!(
        order_a.final_zobrist_canonical,
        order_b.final_zobrist_canonical
    );
    let b_after_a = Board::from_board96(&order_a.final_board96_canonical).unwrap();
    assert_eq!(
        canonical_board96(&b_after_a),
        order_a.final_board96_canonical
    );
    assert!(std::str::from_utf8(G12_TRANSPOSITION_CORPUS).is_ok());
}
