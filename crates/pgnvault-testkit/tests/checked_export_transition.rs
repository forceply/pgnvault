#![forbid(unsafe_code)]

use chessdb::record::{Cancel, Error, Game, Line, Start};
use gigachess::{Move, Variant};
use pgnvault_core::{CanonicalWriterConfig, NullMovePolicy};
use pgnvault_driver::{
    PgnInterchangeConfig, read_pgn_games_bytes, write_pgn_game, write_pgn_movetext,
};

fn parse(pgn: &str) -> Game {
    let mut game = None;
    let n = read_pgn_games_bytes(
        pgn.as_bytes(),
        &PgnInterchangeConfig::strict_canonical_interchange(),
        &Cancel::default(),
        |g| {
            game = Some(g);
            Ok(())
        },
    )
    .unwrap();
    assert_eq!(n, 1);
    game.unwrap()
}

// Exercise every wire word, not just generated legal moves. Both APIs must
// agree even for malformed promotion nibbles, null, castling, and arbitrary
// source/destination bits. On failure play must leave all observable state
// unchanged. The old exporter relied on the predicate before checked play.
#[test]
fn checked_play_agrees_with_old_admission_for_all_words() {
    let cases = [
        (
            "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1",
            Variant::Standard,
        ),
        ("r3k2r/8/8/8/8/8/8/R3K2R w KQkq - 0 1", Variant::Standard),
        ("r3k2r/8/8/8/8/8/8/R3K2R b KQkq - 0 1", Variant::Standard),
        ("r1k4r/8/8/8/8/8/8/R1K4R w AHah - 0 1", Variant::Chess960),
        ("4k3/8/8/8/8/8/8/4K1R1 w G - 0 1", Variant::Chess960),
        ("4k3/8/8/8/8/8/8/R1K5 w A - 0 1", Variant::Chess960),
        ("4k3/8/8/3pP3/8/8/8/4K3 w - d6 0 15", Variant::Standard),
        ("k3r3/8/8/3pP3/8/8/8/4K3 w - d6 0 15", Variant::Standard),
        ("4k3/P7/8/8/8/8/7p/4K3 w - - 0 1", Variant::Standard),
        ("4k3/8/8/8/8/8/4R3/4K3 b - - 0 1", Variant::Standard),
        (
            "r3k2r/p1ppqpb1/bn2pnp1/3PN3/1p2P3/2N2Q1p/PPPBBPPP/R3K2R w KQkq - 0 1",
            Variant::Standard,
        ),
    ];
    for (fen, variant) in cases {
        let board = gigachess::fen::parse_fen_with_variant(fen, variant).unwrap();
        for word in 0..=u16::MAX {
            let mv = Move::from_word(word);
            let legal = board.is_legal(mv);
            let mut actual = board;
            let result = actual.play(mv);
            assert_eq!(legal, result.is_ok(), "{fen}, {word:#06x}");
            if result.is_err() {
                assert_eq!(actual, board);
                assert_eq!(actual.zobrist(), board.zobrist());
                assert_eq!(actual.checkers_bb(), board.checkers_bb());
            }
        }
    }
}

fn assert_error(game: &Game, policy: NullMovePolicy, cancel: &Cancel, expected: Error) {
    let config = CanonicalWriterConfig::default();
    let mut output = b"prefix".to_vec();
    assert_eq!(
        write_pgn_game(game, &mut output, &config, policy, cancel),
        Err(expected.clone())
    );
    assert_eq!(output, b"prefix");
    for include_result in [false, true] {
        assert_eq!(
            write_pgn_movetext(game, &mut output, &config, policy, include_result, cancel),
            Err(expected.clone())
        );
        assert_eq!(output, b"prefix");
    }
}

#[test]
fn writer_errors_and_atomic_output_are_unchanged() {
    let valid = parse("1. e4 (1. d4 d5 (1... Nf6)) e5 2. Nf3 *");
    let invalid = Error::Invalid("invalid move in PGN export".into());
    let allow = NullMovePolicy::AllowAnalysis;
    let cancel = Cancel::default();
    let mut game = valid.clone();
    game.line.moves[2].word = 0;
    assert_error(&game, allow, &cancel, invalid.clone());
    game = valid.clone();
    game.line.moves[0].alternatives[0].moves[1].alternatives[0].moves[0].word = 0xfffe;
    assert_error(&game, allow, &cancel, invalid.clone());
    game = valid.clone();
    game.line.moves[0].alternatives.push(Line::default());
    assert_error(
        &game,
        allow,
        &cancel,
        Error::Invalid("empty variation".into()),
    );
    game = parse("1. e4 -- 2. Nf3 *");
    assert_error(
        &game,
        NullMovePolicy::Reject,
        &cancel,
        Error::Unsupported("null move (--) requires NullMovePolicy::AllowAnalysis"),
    );
    game = parse("1. e4 *");
    game.start = Start::Fen {
        fen: "4k3/8/8/8/8/8/4R3/4K3 b - - 0 1".into(),
        chess960: false,
    };
    game.line.moves[0].word = Move::NULL.word();
    assert_error(&game, allow, &cancel, invalid);
    cancel.cancel();
    assert_error(&valid, allow, &cancel, Error::Cancelled);
}
