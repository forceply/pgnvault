#![forbid(unsafe_code)]

use gigachess::{Board, Variant};
use pgnvault_core::nag::{SYMBOLIC_NAGS, nag_to_symbolic, symbolic_to_nag};
use pgnvault_core::policy::{ByteSpan, CoverageLevel, GameTermination, RecordId, RecordStatus};
use pgnvault_core::scan::RecordSpan;
use pgnvault_testkit::expect::{board_from_fen, canonical_board96, normalize_legal_ep};
use pgnvault_testkit::freezes::{
    EXPECTED_SYMBOLIC_NAGS, G06_LEGAL_EP_FEN, G06_PINNED_EP_FEN, G06_PINNED_KNIGHT_FEN,
    STRICT_SAN_REJECT_MALFORMED, UTF8_BOM, assert_contiguous_partition,
};

#[test]
fn erratum_c2_internal_symbolic_nag_table_complete_and_bijective() {
    assert_eq!(SYMBOLIC_NAGS.len(), 6);
    for (idx, &(spelling, code)) in EXPECTED_SYMBOLIC_NAGS.iter().enumerate() {
        assert_eq!(SYMBOLIC_NAGS[idx].spelling, spelling);
        assert_eq!(SYMBOLIC_NAGS[idx].code, code);
        assert_eq!(symbolic_to_nag(spelling), Some(code));
        assert_eq!(nag_to_symbolic(code), Some(spelling));
    }
    assert_eq!(symbolic_to_nag("!!!"), None);
    assert_eq!(symbolic_to_nag(""), None);
    assert_eq!(nag_to_symbolic(0), None);
    assert_eq!(nag_to_symbolic(7), None);
}

#[test]
fn erratum_c3_pinned_knight_fen_geometry_verified_by_gigachess() {
    let board = board_from_fen(G06_PINNED_KNIGHT_FEN, Variant::Standard);
    // Bb5 pins Nd3 to Kf1 -> only Nc2 can legally move to b4 or e1
    let mut b4_movers = Vec::new();
    let mut e1_movers = Vec::new();
    for mv in board.legal_moves() {
        let is_knight = board
            .piece_at(mv.from())
            .is_some_and(|p| p.role == gigachess::Role::Knight);
        if !is_knight {
            continue;
        }
        if mv.to().to_string() == "b4" {
            b4_movers.push(mv);
        }
        if mv.to().to_string() == "e1" {
            e1_movers.push(mv);
        }
    }
    assert_eq!(b4_movers.len(), 1, "Nb4 must be uniquely legal");
    assert_eq!(b4_movers[0].from().to_string(), "c2");
    assert_eq!(
        gigachess::san::move_to_san(&board, b4_movers[0])
            .unwrap()
            .as_str(),
        "Nb4"
    );
    assert_eq!(e1_movers.len(), 1, "Ne1 must be uniquely legal");
    assert_eq!(e1_movers[0].from().to_string(), "c2");
    assert_eq!(
        gigachess::san::move_to_san(&board, e1_movers[0])
            .unwrap()
            .as_str(),
        "Ne1"
    );
}

#[test]
fn erratum_c4a_n01_bom_and_pre_record_percent_owned_by_leading_gap() {
    let input = pgnvault_testkit::fixtures::g01_input_bytes();
    assert_eq!(&input[..3], &UTF8_BOM);
    let rec0_start = input
        .windows(b"[Event".len())
        .position(|w| w == b"[Event")
        .unwrap() as u64;
    assert!(
        rec0_start > 3,
        "leading_gap must own BOM + pre-record % line"
    );

    let rec0_end = input
        .windows(b"h6 *".len())
        .position(|w| w == b"h6 *")
        .unwrap() as u64
        + 4;
    let rec1_start = input[rec0_end as usize..]
        .windows(b"[Event".len())
        .position(|w| w == b"[Event")
        .unwrap() as u64
        + rec0_end;
    let rec1_end = input[rec1_start as usize..]
        .windows(b"1/2-1/2".len())
        .position(|w| w == b"1/2-1/2")
        .unwrap() as u64
        + rec1_start
        + 7;
    let rec2_start = input[rec1_end as usize..]
        .windows(b"1. c3".len())
        .position(|w| w == b"1. c3")
        .unwrap() as u64
        + rec1_end;
    let rec2_end = rec2_start + b"1. c3 c6 1-0".len() as u64;

    let spans = vec![
        RecordSpan {
            id: RecordId(0),
            preceding_gap: ByteSpan::new(0, rec0_start),
            trimmed_range: ByteSpan::new(rec0_start, rec0_end),
            status: RecordStatus::Terminated(GameTermination::Star),
            coverage: CoverageLevel::StructuralOnly,
        },
        RecordSpan {
            id: RecordId(1),
            preceding_gap: ByteSpan::new(rec0_end, rec1_start),
            trimmed_range: ByteSpan::new(rec1_start, rec1_end),
            status: RecordStatus::Terminated(GameTermination::Draw),
            coverage: CoverageLevel::StructuralOnly,
        },
        RecordSpan {
            id: RecordId(2),
            preceding_gap: ByteSpan::new(rec1_end, rec2_start),
            trimmed_range: ByteSpan::new(rec2_start, rec2_end),
            status: RecordStatus::Terminated(GameTermination::WhiteWins),
            coverage: CoverageLevel::StructuralOnly,
        },
    ];
    let trailing = ByteSpan::new(rec2_end, input.len() as u64);
    assert_contiguous_partition(input.len() as u64, &spans, trailing);

    // Lossless passthrough reconstruction invariant:
    let mut rebuilt = Vec::new();
    for s in &spans {
        rebuilt.extend_from_slice(
            &input[s.preceding_gap.start as usize..s.preceding_gap.end as usize],
        );
        rebuilt.extend_from_slice(
            &input[s.trimmed_range.start as usize..s.trimmed_range.end as usize],
        );
    }
    rebuilt.extend_from_slice(&input[trailing.start as usize..trailing.end as usize]);
    assert_eq!(rebuilt, input);
}

#[test]
fn erratum_c4d_n05_legal_only_ep_normalization() {
    // 1. Pinned EP: raw FEN has d6, legal_en_passant() is None -> normalized clears byte 72 to NO_EP
    let pinned = board_from_fen(G06_PINNED_EP_FEN, Variant::Standard);
    assert!(pinned.en_passant().is_some());
    assert!(pinned.legal_en_passant().is_none());
    let norm_pinned = normalize_legal_ep(&pinned);
    assert!(norm_pinned.en_passant().is_none());
    assert_eq!(canonical_board96(&pinned)[72], gigachess::types::NO_EP);

    // 2. Legal EP: d6 is legal -> preserved in canonical Board96
    let legal = board_from_fen(G06_LEGAL_EP_FEN, Variant::Standard);
    assert!(legal.legal_en_passant().is_some());
    let norm_legal = normalize_legal_ep(&legal);
    assert_eq!(norm_legal.en_passant(), legal.legal_en_passant());
    assert_ne!(canonical_board96(&legal)[72], gigachess::types::NO_EP);

    // 3. Double pawn push with no adjacent enemy pawn (1. e4): canonical Board96 clears e3
    let mut after_e4 = Board::startpos();
    let e4 = gigachess::Move::quiet(
        gigachess::Square::from_alg("e2").unwrap(),
        gigachess::Square::from_alg("e4").unwrap(),
    );
    after_e4.play(e4).unwrap();
    assert!(after_e4.en_passant().is_some());
    assert!(after_e4.legal_en_passant().is_none());
    assert_eq!(canonical_board96(&after_e4)[72], gigachess::types::NO_EP);
}

#[test]
fn req_gc_01_strict_san_malformed_corpus_defined() {
    assert_eq!(STRICT_SAN_REJECT_MALFORMED.len(), 10);
    assert!(STRICT_SAN_REJECT_MALFORMED.contains(&"0-0"));
    assert!(STRICT_SAN_REJECT_MALFORMED.contains(&"Pe4"));
    assert!(STRICT_SAN_REJECT_MALFORMED.contains(&"e8Q"));
    assert!(STRICT_SAN_REJECT_MALFORMED.contains(&"Z0"));
}
