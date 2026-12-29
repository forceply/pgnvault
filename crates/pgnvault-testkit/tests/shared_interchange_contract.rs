#![forbid(unsafe_code)]

use std::io::{self, Read};

use chessdb::metadata::{Fact, PartialDate, Score};
use chessdb::read::{Database, RecordRead};
use chessdb::record::{Annotation, Cancel, Entity, Error, Game, Header, Line, Node, Start};
use chessdb::write::{DurableBatchWriter, Mutation};
use gigachess::san::san_to_move;
use gigachess::{Board, Move};
use pgnvault_core::{
    AnnotationPayload, AttachmentPoint, CanonicalWriterConfig, DiagnosticKind, LexMode, NagPolicy,
    NullMovePolicy, ParseMode, ParseOptions, ReplayConfig, lex_record, replay_pgn,
};
use pgnvault_driver::{
    DriverIngestConfig, PgnDatabase, PgnInterchangeConfig, read_pgn_games, read_pgn_games_bytes,
    write_pgn_game,
};

struct ChunkedReader<'a> {
    data: &'a [u8],
    pos: usize,
    chunk: usize,
}

impl Read for ChunkedReader<'_> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if self.pos >= self.data.len() {
            return Ok(0);
        }
        let n = (self.data.len() - self.pos).min(self.chunk).min(buf.len());
        buf[..n].copy_from_slice(&self.data[self.pos..self.pos + n]);
        self.pos += n;
        Ok(n)
    }
}

fn parse_plybyte_strict(input: &str) -> Result<Vec<Game>, Error> {
    let cfg = PgnInterchangeConfig::strict_canonical_interchange();
    let mut games = Vec::new();
    read_pgn_games(input.as_bytes(), &cfg, &Cancel::default(), |g| {
        games.push(g);
        Ok(())
    })?;
    Ok(games)
}

#[test]
fn gap1_u16_nags_preserve_extended_range_and_reject_overflow_without_truncation() {
    let pgn = b"[Event \"NagTest\"]\n[Result \"*\"]\n\n1. e4 $0 $255 $256 $300 $65535 e5 *\n";

    // Core lexer + replay under default ExtendedU16
    let lexed = lex_record(pgn, 0, None, LexMode::Normalized, &ParseOptions::default()).unwrap();
    let codes: Vec<u16> = lexed
        .events
        .iter()
        .filter_map(|e| match e {
            pgnvault_core::LexEvent::Nag { code, .. } => Some(*code),
            _ => None,
        })
        .collect();
    assert_eq!(codes, vec![0, 255, 256, 300, 65535]);

    let (replayed, rep) = replay_pgn(pgn, &ReplayConfig::interchange());
    assert_eq!(rep.error_records, 0);
    let r_nags: Vec<u16> = replayed[0]
        .annotations
        .iter()
        .filter_map(|a| match a.kind {
            AnnotationPayload::Nag(c) => Some(c),
            _ => None,
        })
        .collect();
    assert_eq!(r_nags, vec![0, 255, 256, 300, 65535]);

    // Streaming interchange roundtrip
    let games = parse_plybyte_strict(std::str::from_utf8(pgn).unwrap()).unwrap();
    assert_eq!(
        games[0].line.moves[0].annotation.nags,
        vec![0, 255, 256, 300, 65535]
    );
    let mut emitted = Vec::new();
    write_pgn_game(
        &games[0],
        &mut emitted,
        &CanonicalWriterConfig::default(),
        NullMovePolicy::AllowAnalysis,
        &Cancel::default(),
    )
    .unwrap();
    let emitted_str = String::from_utf8(emitted).unwrap();
    assert!(
        emitted_str.contains("$0 $255 $256 $300 $65535"),
        "{emitted_str}"
    );
    assert_eq!(games, parse_plybyte_strict(&emitted_str).unwrap());

    // Overflow ($65536 and $999999) rejected explicitly without truncation
    for bad in [
        "[Result \"*\"]\n\n1. e4 $65536 *\n",
        "[Result \"*\"]\n\n1. e4 $999999 *\n",
        "[Result \"*\"]\n\n1. e4 $ *\n",
    ] {
        let lex_err = lex_record(
            bad.as_bytes(),
            0,
            None,
            LexMode::Normalized,
            &ParseOptions::default(),
        )
        .expect_err(&format!("expected lex overflow for {bad}"));
        assert!(
            lex_err
                .iter()
                .any(|d| d.kind == DiagnosticKind::NagOverflow)
        );
        assert!(parse_plybyte_strict(bad).is_err(), "{bad}");
    }

    // StandardU8 opt-in policy rejects $256 explicitly on read and write
    let std_opts = ParseOptions {
        nag_policy: NagPolicy::StandardU8,
        ..ParseOptions::default()
    };
    let err_u8 = lex_record(pgn, 0, None, LexMode::Normalized, &std_opts).unwrap_err();
    assert!(err_u8.iter().any(|d| d.kind == DiagnosticKind::NagOverflow));
    let std_w = CanonicalWriterConfig {
        nag_policy: NagPolicy::StandardU8,
        ..CanonicalWriterConfig::default()
    };
    assert!(
        write_pgn_game(
            &games[0],
            &mut Vec::new(),
            &std_w,
            NullMovePolicy::AllowAnalysis,
            &Cancel::default()
        )
        .is_err()
    );
}

#[test]
fn gap2_null_moves_preserve_gigachess_semantics_and_reject_invalid_contexts() {
    // 1. Default strict Edwards 1994 mode still rejects `--` and `Z0`
    let (_, rep_reject) = replay_pgn(b"1. e4 -- 2. Nf3 *", &ReplayConfig::default());
    assert_eq!(rep_reject.error_records, 1);

    // 2. Explicit AllowAnalysis accepts `--` and `Z0` in mainline, variations, and custom FEN
    let pgn = "[Event \"NullTest\"]\n[Result \"*\"]\n\n1. e4 -- (1... e5 2. -- Nf6) 2. Nf3 d5 *\n";
    let (replayed, rep) = replay_pgn(pgn.as_bytes(), &ReplayConfig::interchange());
    assert_eq!(rep.error_records, 0);
    assert_eq!(replayed[0].mainline.len(), 4);
    assert_eq!(replayed[0].mainline[1].mv, Move::NULL);

    let games = parse_plybyte_strict(pgn).unwrap();
    assert_eq!(games[0].line.moves[1].word, Move::NULL.word());
    assert_eq!(
        games[0].line.moves[1].alternatives[0].moves[1].word,
        Move::NULL.word()
    );

    // Round-trip null move emission
    let mut out = Vec::new();
    write_pgn_game(
        &games[0],
        &mut out,
        &CanonicalWriterConfig::default(),
        NullMovePolicy::AllowAnalysis,
        &Cancel::default(),
    )
    .unwrap();
    let out_str = String::from_utf8(out).unwrap();
    assert!(out_str.contains("--"), "{out_str}");
    assert_eq!(games, parse_plybyte_strict(&out_str).unwrap());

    // Writing null move with NullMovePolicy::Reject fails explicitly
    assert!(matches!(
        write_pgn_game(
            &games[0],
            &mut Vec::new(),
            &CanonicalWriterConfig::default(),
            NullMovePolicy::Reject,
            &Cancel::default()
        ),
        Err(Error::Unsupported(_))
    ));

    // 3. Null move while in check is illegal (GigaChess pass_is_legal == false)
    let in_check =
        "[SetUp \"1\"]\n[FEN \"4k3/8/8/8/8/8/4R3/4K3 b - - 0 1\"]\n[Result \"*\"]\n\n1... -- *\n";
    assert!(parse_plybyte_strict(in_check).is_err());
    let (_, rep_chk) = replay_pgn(in_check.as_bytes(), &ReplayConfig::interchange());
    assert_eq!(rep_chk.error_records, 1);

    // 4. Null move clears en passant target (cannot capture ep after `--`)
    let illegal_ep_after_null = "[Result \"*\"]\n\n1. e4 a6 2. e5 d5 3. -- a5 4. exd6 *\n";
    assert!(parse_plybyte_strict(illegal_ep_after_null).is_err());
}

#[test]
fn gap3_branch_local_move_indicators_strict_and_tolerant_diagnostics() {
    for valid in [
        "1.e4 1...e5 2. Nf3 *",
        "1. e4 -- 2. Nf3 *",
        "1. e4 (1. d4 1... Nf6 (1... d5)) 1... e5 *",
        "[SetUp \"1\"]\n[FEN \"4k3/8/8/8/8/8/4P3/4K3 b - - 0 42\"]\n42... Kf7 43. e4 *",
    ] {
        assert!(
            parse_plybyte_strict(valid).is_ok(),
            "expected valid: {valid}"
        );
        let (_, rep) = replay_pgn(valid.as_bytes(), &ReplayConfig::interchange());
        assert_eq!(rep.error_records, 0, "expected replay valid: {valid}");
    }

    for invalid in [
        "99... e4 *",
        "1... e4 *",
        "1.. e4 *",
        "1.... e4 *",
        "2. e4 *",
        "1. 1. e4 *",
        "1. e4 2... e5 *",
        "1. e4 (2. d4) e5 *",
        "1. e4 -- 3. Nf3 *",
        "999999999999999999999999. e4 *",
        "1. e4 1... *",
        "1. $1 e4 *",
        "1. (1. d4) e4 *",
    ] {
        assert!(
            parse_plybyte_strict(invalid).is_err(),
            "expected strict interchange rejection: {invalid}"
        );
        let (_, rep_s) = replay_pgn(invalid.as_bytes(), &ReplayConfig::interchange());
        assert!(
            rep_s.error_records >= 1
                && rep_s
                    .diagnostics
                    .iter()
                    .any(|d| d.kind == DiagnosticKind::InvalidMoveIndicator),
            "expected InvalidMoveIndicator diagnostic for {invalid}, got {:?}",
            rep_s.diagnostics
        );

        // Tolerant mode reports truthful InvalidMoveIndicator diagnostic rather than silent reinterpretation
        let mut tol_cfg = ReplayConfig::interchange();
        tol_cfg.parse_options.parse_mode = ParseMode::Tolerant;
        let (_, rep_t) = replay_pgn(invalid.as_bytes(), &tol_cfg);
        assert!(
            rep_t
                .diagnostics
                .iter()
                .any(|d| d.kind == DiagnosticKind::InvalidMoveIndicator),
            "expected tolerant InvalidMoveIndicator diagnostic for {invalid}, got {:?}",
            rep_t.diagnostics
        );
    }
}

#[test]
fn gap4_streaming_vs_resident_parity_across_arbitrary_chunk_boundaries_and_plybyte_suite() {
    // Full PlyByte annotated_nested_roundtrip fixture + extended NAG + null move
    let input = "[Event \"Test\"]\n[White \"Åsa\"]\n[Date \"2026.??.??\"]\n[Result \"*\"]\n[Custom \"a \\\"quote\\\"\"]\n\n{initial} 1. {before} e4!? $14 $300 {[%eval 0.25] עברית} (1. {alt-before} d4 $5 d5 (1... {nested-before} Nf6)) 1... {black-before} e5 2. -- Nf6 *\n";
    let cfg = PgnInterchangeConfig::strict_canonical_interchange();

    let mut resident = Vec::new();
    let n_res = read_pgn_games_bytes(input.as_bytes(), &cfg, &Cancel::default(), |g| {
        resident.push(g);
        Ok(())
    })
    .unwrap();
    assert_eq!(n_res, 1);
    let g = &resident[0];
    assert_eq!(g.line.initial_comments, ["initial"]);
    assert_eq!(g.line.moves[0].annotation.before, ["before"]);
    assert_eq!(g.line.moves[0].annotation.nags, [5, 14, 300]);
    assert_eq!(g.line.moves[0].annotation.after, ["[%eval 0.25] עברית"]);
    assert_eq!(
        g.line.moves[0].alternatives[0].moves[0].annotation.before,
        ["alt-before"]
    );
    assert_eq!(
        g.line.moves[0].alternatives[0].moves[1].alternatives[0].moves[0]
            .annotation
            .before,
        ["nested-before"]
    );
    assert_eq!(g.line.moves[1].annotation.before, ["black-before"]);
    assert_eq!(g.line.moves[2].word, Move::NULL.word());
    assert_eq!(g.header.tags["Custom"], "a \"quote\"");

    // Verify exact chunk-boundary invariance at 1, 2, 3, 5, 7, 13, 37, 64 bytes
    for chunk in [1usize, 2, 3, 5, 7, 13, 37, 64] {
        let mut streamed = Vec::new();
        let reader = ChunkedReader {
            data: input.as_bytes(),
            pos: 0,
            chunk,
        };
        let n_st = read_pgn_games(reader, &cfg, &Cancel::default(), |game| {
            streamed.push(game);
            Ok(())
        })
        .unwrap();
        assert_eq!(n_st, n_res);
        assert_eq!(
            streamed, resident,
            "chunk size {chunk} diverged from resident"
        );
    }

    // Roundtrip write -> re-parse matches resident bit-for-bit
    let mut emitted = Vec::new();
    write_pgn_game(
        g,
        &mut emitted,
        &CanonicalWriterConfig::default(),
        NullMovePolicy::AllowAnalysis,
        &Cancel::default(),
    )
    .unwrap();
    assert_eq!(
        resident,
        parse_plybyte_strict(std::str::from_utf8(&emitted).unwrap()).unwrap()
    );

    // Core replay_pgn also attaches AttachmentPoint::BeforeMove accurately
    let (replayed, rep) = replay_pgn(input.as_bytes(), &ReplayConfig::interchange());
    assert_eq!(rep.error_records, 0);
    assert!(replayed[0].annotations.iter().any(|a| {
        a.point
            == AttachmentPoint::BeforeMove {
                ply: 1,
                branch_id: 0,
            }
            && a.kind == AnnotationPayload::Comment("before".into())
    }));
    assert!(replayed[0].annotations.iter().any(|a| {
        a.point
            == AttachmentPoint::BeforeMove {
                ply: 2,
                branch_id: 0,
            }
            && a.kind == AnnotationPayload::Comment("black-before".into())
    }));
}

#[test]
fn plybyte_full_conformance_suite_setup_chess960_malformed_ratings_and_cancel() {
    // setup_promotion_and_chess960
    let g = parse_plybyte_strict(
        "[SetUp \"1\"]\n[FEN \"4k3/P7/8/8/8/8/8/4K3 w - - 0 1\"]\n\n1. a8=N *",
    )
    .unwrap();
    assert_eq!(g[0].line.moves[0].word >> 12, 1);
    let g = parse_plybyte_strict(
        "[SetUp \"1\"]\n[FEN \"4k3/8/8/8/8/8/8/RK5R w AH - 0 1\"]\n[Variant \"Chess960\"]\n\n1. O-O *",
    )
    .unwrap();
    assert!(g[0].start.board().unwrap().is_chess960());
    let mut out = Vec::new();
    write_pgn_game(
        &g[0],
        &mut out,
        &CanonicalWriterConfig::default(),
        NullMovePolicy::AllowAnalysis,
        &Cancel::default(),
    )
    .unwrap();
    assert_eq!(
        g,
        parse_plybyte_strict(std::str::from_utf8(&out).unwrap()).unwrap()
    );

    // malformed_input_and_cancel
    for bad in [
        "1. e5 *",
        "1. e4 (1. d4 *",
        "1. e4 {broken",
        "1. e4",
        "[Result \"1-0\"]\n1. e4 *",
        "[Event \"a\"][Event \"b\"] *",
        "1. e4 $999999 *",
    ] {
        assert!(parse_plybyte_strict(bad).is_err(), "should fail: {bad}");
    }
    let c = Cancel::default();
    c.cancel();
    assert_eq!(
        read_pgn_games(
            "*".as_bytes(),
            &PgnInterchangeConfig::strict_canonical_interchange(),
            &c,
            |_| Ok(())
        ),
        Err(Error::Cancelled)
    );

    // multiple_records_and_unknown_values
    let g = parse_plybyte_strict(
        "[White \"?\"]\n[Date \"????.??.??\"]\n[WhiteElo \"?\"]\n\n1.e4 *\n\n[Result \"1/2-1/2\"]\n1.d4 1/2-1/2",
    )
    .unwrap();
    assert_eq!(g.len(), 2);
    assert_eq!(g[1].header.id, chessdb::GameId(2));
    assert_eq!(g[0].header.white.name, None);
    assert_eq!(g[0].header.date, PartialDate::default());

    // canonical_rating_facts_preserve_width_and_reject_lossy_export
    let games =
        parse_plybyte_strict("[WhiteElo \"65536\"]\n[BlackElo \"4294967295\"]\n\n1. e4 *").unwrap();
    assert_eq!(games[0].header.white_elo, Fact::Value(65_536));
    assert_eq!(games[0].header.black_elo, Fact::Value(u32::MAX));
    let mut out = Vec::new();
    write_pgn_game(
        &games[0],
        &mut out,
        &CanonicalWriterConfig::default(),
        NullMovePolicy::AllowAnalysis,
        &Cancel::default(),
    )
    .unwrap();
    assert_eq!(
        games,
        parse_plybyte_strict(std::str::from_utf8(&out).unwrap()).unwrap()
    );
    for marker in ["", "?", "-", "0", "00"] {
        let input = format!("[WhiteElo \"{marker}\"]\n\n1. e4 *");
        assert_eq!(
            parse_plybyte_strict(&input).unwrap()[0].header.white_elo,
            Fact::Missing
        );
    }
    assert!(parse_plybyte_strict("[WhiteElo \"4294967296\"]\n\n1. e4 *").is_err());
    for fact in [Fact::Undecodable, Fact::Unsupported, Fact::Value(0)] {
        let mut game = games[0].clone();
        game.header.white_elo = fact;
        assert!(
            write_pgn_game(
                &game,
                &mut Vec::new(),
                &CanonicalWriterConfig::default(),
                NullMovePolicy::AllowAnalysis,
                &Cancel::default()
            )
            .is_err()
        );
    }
}

#[test]
fn driver_durable_commit_and_reopen_roundtrip_before_comments_null_moves_and_u16_nags() {
    let dir = std::env::temp_dir().join(format!(
        "pgnvault-030-interchange-dur-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let pgn_path = dir.join("base.pgn");
    std::fs::write(&pgn_path, "[Event \"Seed\"]\n[Result \"*\"]\n\n1. e4 *\n").unwrap();

    let ingest_cfg = DriverIngestConfig {
        replay: ReplayConfig::interchange(),
        ..DriverIngestConfig::default()
    };
    let db = PgnDatabase::open_path(&pgn_path, ingest_cfg.clone()).unwrap();
    let snap = db.snapshot();

    let mut b = Board::startpos();
    let e4 = san_to_move(&b, "e4").unwrap();
    b.play(e4).unwrap();
    b.play(Move::NULL).unwrap();
    let nf3 = san_to_move(&b, "Nf3").unwrap();

    let g = Game {
        header: Header {
            id: chessdb::GameId(0),
            white: Entity {
                id: None,
                name: Some("Author".into()),
            },
            black: Entity {
                id: None,
                name: Some("Analysis".into()),
            },
            event: Entity {
                id: None,
                name: Some("BlindBaseRepertoire".into()),
            },
            site: Entity::default(),
            date: PartialDate {
                year: 2026,
                month: Some(12),
                day: Some(27),
            },
            round: Some("1".into()),
            white_elo: Fact::Value(2600),
            black_elo: Fact::Missing,
            result: Fact::Value(Score::Unfinished),
            eco: Some("B00".into()),
            tags: Default::default(),
            mainline_plies: 3,
        },
        start: Start::Standard,
        line: Line {
            initial_comments: vec!["Opening note".into()],
            moves: vec![
                Node {
                    word: e4.word(),
                    annotation: Annotation {
                        before: vec!["Before e4".into()],
                        after: vec!["After e4".into()],
                        nags: vec![1, 300],
                    },
                    alternatives: vec![],
                },
                Node {
                    word: Move::NULL.word(),
                    annotation: Annotation {
                        before: vec!["Black passes".into()],
                        after: vec![],
                        nags: vec![],
                    },
                    alternatives: vec![],
                },
                Node {
                    word: nf3.word(),
                    annotation: Annotation {
                        before: vec![],
                        after: vec!["Develop".into()],
                        nags: vec![65535],
                    },
                    alternatives: vec![],
                },
            ],
        },
    };

    let receipt = db
        .commit_batch(snap, vec![Mutation::Insert(g.clone())], &Cancel::default())
        .unwrap();
    let reopened = PgnDatabase::open_path(&pgn_path, ingest_cfg).unwrap();
    assert_eq!(reopened.snapshot(), receipt.snapshot);
    assert_eq!(reopened.len(), 2);

    let loaded = reopened
        .read(&Cancel::default(), |s| {
            let mut scratch = ();
            s.read_record(chessdb::GameId(1), &mut scratch)
        })
        .unwrap();
    assert_eq!(loaded.record.game.line, g.line);
    assert_eq!(loaded.record.game.header.event.name, g.header.event.name);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn canonical_collection_frames_every_game_lf_and_crlf() {
    use pgnvault_core::writer::LineEnding;
    let games =
        parse_plybyte_strict("[Event \"First\"]\n\n1. e4 e5 *\n\n[Event \"Second\"]\n\n1. d4 d5 *")
            .unwrap();
    for (line_ending, newline) in [(LineEnding::Lf, "\n"), (LineEnding::CrLf, "\r\n")] {
        let cfg = CanonicalWriterConfig {
            line_ending,
            ..Default::default()
        };
        let mut out = Vec::new();
        for g in &games {
            write_pgn_game(
                g,
                &mut out,
                &cfg,
                NullMovePolicy::AllowAnalysis,
                &Cancel::default(),
            )
            .unwrap();
        }
        let s = std::str::from_utf8(&out).unwrap();
        assert!(
            s.contains(&format!("*{newline}{newline}[Event \"Second\"]")),
            "{s:?}"
        );
        assert!(s.ends_with(&format!("*{newline}{newline}")));
        assert_eq!(games, parse_plybyte_strict(s).unwrap());
    }
}

#[test]
fn tolerant_castling_aliases_are_legal_canonical_and_branch_local() {
    use pgnvault_core::CastlingNotation;
    use pgnvault_driver::{
        read_pgn_games_bytes_with_castling_notation, read_pgn_games_with_castling_notation,
    };

    let config = PgnInterchangeConfig::strict_canonical_interchange();
    let cancel = Cancel::default();
    for (fen, variant) in [
        ("r3k2r/8/8/8/8/8/8/R3K2R w KQkq - 0 1", "Standard"),
        ("r1k4r/8/8/8/8/8/8/R1K4R w AHah - 0 1", "Chess960"),
    ] {
        let header = format!(
            "[Event \"Castle\"]\n[Result \"*\"]\n[Variant \"{variant}\"]\n[SetUp \"1\"]\n[FEN \"{fen}\"]\n\n"
        );
        let canonical = format!("{header}1. O-O (1. O-O-O) O-O-O *");
        let alias = format!("{header}1. 0-0 (1. o-o-o) 0-0-0 *");
        let expected = parse_plybyte_strict(&canonical).unwrap();
        assert!(parse_plybyte_strict(&alias).is_err());
        let mut got = Vec::new();
        read_pgn_games_bytes_with_castling_notation(
            alias.as_bytes(),
            &config,
            CastlingNotation::Tolerant,
            &cancel,
            |g| {
                got.push(g);
                Ok(())
            },
        )
        .unwrap();
        assert_eq!(got, expected);
        for chunk in 1..=16 {
            let mut streamed = Vec::new();
            read_pgn_games_with_castling_notation(
                ChunkedReader {
                    data: alias.as_bytes(),
                    pos: 0,
                    chunk,
                },
                &config,
                CastlingNotation::Tolerant,
                &cancel,
                |g| {
                    streamed.push(g);
                    Ok(())
                },
            )
            .unwrap();
            assert_eq!(streamed, expected, "chunk {chunk}, variant {variant}");
        }
        let mut output = Vec::new();
        write_pgn_game(
            &got[0],
            &mut output,
            &CanonicalWriterConfig::default(),
            NullMovePolicy::AllowAnalysis,
            &cancel,
        )
        .unwrap();
        let output = String::from_utf8(output).unwrap();
        assert!(output.contains("O-O"));
        assert!(!output.contains("0-0") && !output.contains("o-o"));
        assert_eq!(parse_plybyte_strict(&output).unwrap(), expected);

        let mut replay_cfg = ReplayConfig::interchange();
        replay_cfg.parse_options.parse_mode = ParseMode::Tolerant;
        let (standard, report) = replay_pgn(canonical.as_bytes(), &replay_cfg);
        assert_eq!(report.committed_records, 1, "{report:?}");
        for compact in [false, true] {
            replay_cfg.materialize_ply_board96 = !compact;
            let (alias_replay, report) = replay_pgn(alias.as_bytes(), &replay_cfg);
            assert_eq!(report.committed_records, 1, "{report:?}");
            assert_eq!(alias_replay[0].moves2_mainline, standard[0].moves2_mainline);
            assert_eq!(
                alias_replay[0].final_board96_canonical,
                standard[0].final_board96_canonical
            );
        }

        for invalid in [
            "1. O-0 *",
            "1. 0-o *",
            "1. 0-0-0-0 *",
            "1. o-o# *",
            "1. 0-0 (2. o-o-o) *",
        ] {
            let input = format!("{header}{invalid}");
            assert!(
                read_pgn_games_bytes_with_castling_notation(
                    input.as_bytes(),
                    &config,
                    CastlingNotation::Tolerant,
                    &cancel,
                    |_| Ok(())
                )
                .is_err(),
                "{invalid}"
            );
        }
    }
    for (fen, token) in [
        ("5k2/8/8/8/8/8/8/4K2R w K - 0 1", "0-0+"),
        ("3k4/8/8/8/8/8/8/R3K3 w Q - 0 1", "o-o-o+"),
    ] {
        let input = format!("[SetUp \"1\"]\n[FEN \"{fen}\"]\n[Result \"*\"]\n\n1. {token} *");
        let mut exact = config.clone();
        exact.suffix_policy = pgnvault_core::SuffixPolicy::RequireExact;
        let mut got = Vec::new();
        read_pgn_games_bytes_with_castling_notation(
            input.as_bytes(),
            &exact,
            CastlingNotation::Tolerant,
            &cancel,
            |g| {
                got.push(g);
                Ok(())
            },
        )
        .unwrap();
        assert_eq!(got.len(), 1);
        assert!(
            read_pgn_games_bytes_with_castling_notation(
                input.replace('+', "#").as_bytes(),
                &exact,
                CastlingNotation::Tolerant,
                &cancel,
                |_| Ok(())
            )
            .is_err()
        );
        assert!(
            read_pgn_games_bytes_with_castling_notation(
                input.replace('+', "").as_bytes(),
                &exact,
                CastlingNotation::Tolerant,
                &cancel,
                |_| Ok(())
            )
            .is_err()
        );
    }
    assert!(
        read_pgn_games_bytes_with_castling_notation(
            b"1. 0-0 *",
            &config,
            CastlingNotation::Tolerant,
            &cancel,
            |_| Ok(())
        )
        .is_err(),
        "blocked castling must be rejected"
    );
}

#[test]
fn default_strict_specialized_replay_matches_policy_path() {
    let standard = b"[Event \"Strict fast path\"]\n[Result \"*\"]\n\n1. e4 {main} e5 2. Nf3 (2. Bc4 Nc6) Nc6 3. Bb5 Nf6 4. O-O *";
    for materialize in [false, true] {
        let strict = ReplayConfig {
            materialize_ply_board96: materialize,
            ..ReplayConfig::default()
        };
        let mut general = strict.clone();
        general.null_move_policy = NullMovePolicy::AllowAnalysis;
        let (fast, fast_report) = replay_pgn(standard, &strict);
        let (policy, policy_report) = replay_pgn(standard, &general);
        assert_eq!(fast_report.committed_records, 1);
        assert_eq!(policy_report.committed_records, 1);
        assert_eq!(fast[0].mainline, policy[0].mainline);
        assert_eq!(fast[0].variations, policy[0].variations);
        assert_eq!(fast[0].annotations, policy[0].annotations);
        assert_eq!(fast[0].moves2_mainline, policy[0].moves2_mainline);
        assert_eq!(
            fast[0].final_board96_canonical,
            policy[0].final_board96_canonical
        );
        assert_eq!(
            fast[0].final_zobrist_canonical,
            policy[0].final_zobrist_canonical
        );
        for invalid in [
            b"1. e4 -- *".as_slice(),
            b"1. e4 Z0 *".as_slice(),
            b"1. e4+ *".as_slice(),
            b"1. 0-0 *".as_slice(),
        ] {
            let (_, report) = replay_pgn(invalid, &strict);
            assert!(!report.diagnostics.is_empty(), "{invalid:?}");
            assert_eq!(report.error_records, 1, "{invalid:?}");
        }
    }
}

#[test]
fn semicolon_closing_braces_preserve_full_attachment_tree_and_framing() {
    use pgnvault_core::writer::{CanonicalWriter, LineEnding};
    use pgnvault_driver::{write_pgn_header, write_pgn_movetext};
    let input = concat!(
        "[Event \"Annotations\"]\n[Result \"*\"]\n\n",
        "; root } { [%eval 0.2] \n1. ; white before }\n",
        "e4 $14 ; white after } including ( ) 1-0\n",
        "( ; variation initial }\n1. ; alt before }\n",
        "d4 d5 (1... ; nested before }\nNf6 ; nested after }\n)",
        " ; alternative final }\n) 1... ; black before }\n",
        "e5 ; last }\n*\n"
    );
    let cancel = Cancel::default();
    let cfg = PgnInterchangeConfig::strict_canonical_interchange();
    let expected = parse_plybyte_strict(input).unwrap().remove(0);
    assert_eq!(expected.line.initial_comments, [" root } { [%eval 0.2] "]);
    assert_eq!(
        expected.line.moves[0].annotation.before,
        [" white before }"]
    );
    assert_eq!(
        expected.line.moves[0].annotation.after,
        [" white after } including ( ) 1-0"]
    );
    assert_eq!(
        expected.line.moves[1].annotation.before,
        [" black before }"]
    );
    let alt = &expected.line.moves[0].alternatives[0];
    assert_eq!(alt.initial_comments, [" variation initial }"]);
    assert_eq!(alt.moves[0].annotation.before, [" alt before }"]);
    assert_eq!(alt.moves[1].annotation.after, [" alternative final }"]);
    assert_eq!(
        alt.moves[1].alternatives[0].moves[0].annotation.after,
        [" nested after }"]
    );
    for line_ending in [LineEnding::Lf, LineEnding::CrLf] {
        for max_line_width in [1, 20, 80, 1024] {
            let w = CanonicalWriterConfig {
                line_ending,
                max_line_width,
                ..Default::default()
            };
            let mut out = Vec::new();
            write_pgn_game(
                &expected,
                &mut out,
                &w,
                NullMovePolicy::AllowAnalysis,
                &cancel,
            )
            .unwrap();
            let output = std::str::from_utf8(&out).unwrap();
            assert!(
                output.contains(&format!("; last }}{}*", line_ending.as_str())),
                "{output}"
            );
            assert_eq!(
                parse_plybyte_strict(output).unwrap(),
                vec![expected.clone()]
            );
            for chunk in 1..=17 {
                let mut records = Vec::new();
                read_pgn_games(
                    ChunkedReader {
                        data: &out,
                        pos: 0,
                        chunk,
                    },
                    &cfg,
                    &cancel,
                    |g| {
                        records.push(g);
                        Ok(())
                    },
                )
                .unwrap();
                assert_eq!(
                    records,
                    vec![expected.clone()],
                    "chunk={chunk}, width={max_line_width}"
                );
            }
            let source = CanonicalWriter::new(w)
                .format_record_bytes(
                    input.as_bytes(),
                    0,
                    pgnvault_core::RecordId(0),
                    &ReplayConfig::interchange(),
                )
                .unwrap();
            assert_eq!(
                parse_plybyte_strict(std::str::from_utf8(&source).unwrap()).unwrap(),
                vec![expected.clone()]
            );
            let mut header = Vec::new();
            write_pgn_header(&expected.header, &expected.start, &mut header, &w, &cancel).unwrap();
            assert!(out.starts_with(&header));
            let mut body = Vec::new();
            write_pgn_movetext(
                &expected,
                &mut body,
                &w,
                NullMovePolicy::AllowAnalysis,
                false,
                &cancel,
            )
            .unwrap();
            assert!(body.ends_with(line_ending.as_str().as_bytes()));
            header.extend(body);
            header.extend(b"*");
            assert_eq!(
                parse_plybyte_strict(std::str::from_utf8(&header).unwrap()).unwrap(),
                vec![expected.clone()]
            );
        }
    }
}

#[test]
fn header_only_checked_roundtrip_and_failure_atomicity() {
    use pgnvault_core::CastlingNotation;
    use pgnvault_core::writer::LineEnding;
    use pgnvault_driver::{write_pgn_header, write_pgn_movetext};
    let fen = "4k3/8/8/8/8/8/8/R3K3 w - - 0 1";
    let body = "1.Ra8+ ;literal 0-0 {comment}\n1-0";
    let input = format!(
        "[SetUp \"1\"]\n[FEN \"{fen}\"]\n[White \"Åsa\\\\\\\"\"]\n[Custom \"path\\\\name\"]\n[Result \"1-0\"]\n\n{body}"
    );
    let cancel = Cancel::default();
    let game = parse_plybyte_strict(&input).unwrap().remove(0);
    let bare = pgnvault_driver::read_movetext_game_with_dialect_and_castling_notation(
        body.as_bytes(),
        &game.start.board().unwrap(),
        &PgnInterchangeConfig::strict_canonical_interchange(),
        &pgnvault_core::PublisherDialect::default(),
        CastlingNotation::Strict,
        &cancel,
    )
    .unwrap();
    assert_eq!(bare.line, game.line);
    for line_ending in [LineEnding::Lf, LineEnding::CrLf] {
        let w = CanonicalWriterConfig {
            line_ending,
            ..Default::default()
        };
        let mut header = Vec::new();
        write_pgn_header(&game.header, &game.start, &mut header, &w, &cancel).unwrap();
        assert!(header.ends_with(format!("{0}{0}", line_ending.as_str()).as_bytes()));
        assert!(!header.windows(3).any(|w| w == b"Ra8"));
        let mut full = Vec::new();
        write_pgn_game(&game, &mut full, &w, NullMovePolicy::AllowAnalysis, &cancel).unwrap();
        assert!(full.starts_with(&header));
        assert_eq!(
            parse_plybyte_strict(std::str::from_utf8(&full).unwrap()).unwrap(),
            vec![game.clone()]
        );
        header.extend_from_slice(body.as_bytes());
        assert_eq!(
            parse_plybyte_strict(std::str::from_utf8(&header).unwrap()).unwrap(),
            vec![game.clone()]
        );
    }
    let w = CanonicalWriterConfig::default();
    let mut not_body = game.clone();
    not_body.header.mainline_plies = 999;
    assert!(write_pgn_header(&not_body.header, &not_body.start, Vec::new(), &w, &cancel).is_ok());
    assert!(
        write_pgn_game(
            &not_body,
            Vec::new(),
            &w,
            NullMovePolicy::AllowAnalysis,
            &cancel
        )
        .is_err()
    );
    for bad in ["multi }\nline", "closing }\r", "nul }\0", "ordinary\0nul"] {
        let mut invalid = game.clone();
        invalid.line.initial_comments.push(bad.into());
        let mut out = b"unchanged".to_vec();
        assert!(
            write_pgn_game(
                &invalid,
                &mut out,
                &w,
                NullMovePolicy::AllowAnalysis,
                &cancel
            )
            .is_err()
        );
        assert_eq!(out, b"unchanged");
        assert!(
            write_pgn_movetext(
                &invalid,
                &mut out,
                &w,
                NullMovePolicy::AllowAnalysis,
                true,
                &cancel
            )
            .is_err()
        );
        assert_eq!(out, b"unchanged");
    }
    let mut invalid_headers = vec![];
    let mut h = game.header.clone();
    h.white.id = Some(chessdb::record::EntityId(9));
    invalid_headers.push(h);
    for start in [
        Start::Fen {
            fen: "invalid FEN".into(),
            chess960: false,
        },
        Start::Board96(vec![0; 95]),
    ] {
        let mut out = b"unchanged".to_vec();
        assert!(write_pgn_header(&game.header, &start, &mut out, &w, &cancel).is_err());
        assert_eq!(out, b"unchanged");
    }

    let mut h = game.header.clone();
    h.tags.insert("Bad Tag".into(), "value".into());
    invalid_headers.push(h);
    let mut h = game.header.clone();
    h.tags.insert("Result".into(), "*".into());
    invalid_headers.push(h);
    let mut h = game.header.clone();
    h.tags.insert("Custom".into(), "break\nline".into());
    invalid_headers.push(h);
    let mut h = game.header.clone();
    h.result = Fact::Value(Score::BothLost);
    invalid_headers.push(h);
    let mut h = game.header.clone();
    h.white_elo = Fact::Value(0);
    invalid_headers.push(h);
    let mut h = game.header.clone();
    h.date.month = Some(13);
    invalid_headers.push(h);
    for h in invalid_headers {
        let mut out = b"unchanged".to_vec();
        assert!(write_pgn_header(&h, &game.start, &mut out, &w, &cancel).is_err());
        assert_eq!(out, b"unchanged");
        let mut invalid = game.clone();
        invalid.header = h;
        assert!(
            write_pgn_game(
                &invalid,
                &mut out,
                &w,
                NullMovePolicy::AllowAnalysis,
                &cancel
            )
            .is_err()
        );
        assert_eq!(out, b"unchanged");
    }
    let stopped = Cancel::default();
    stopped.cancel();
    let mut out = b"unchanged".to_vec();
    assert!(matches!(
        write_pgn_header(&game.header, &game.start, &mut out, &w, &stopped),
        Err(Error::Cancelled)
    ));
    assert_eq!(out, b"unchanged");
}

#[test]
fn durable_single_line_braced_semicolon_comments_remain_exact() {
    let dir = std::env::temp_dir().join(format!("pgnvault-semicolon-dur-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let pgn_path = dir.join("base.pgn");
    std::fs::write(&pgn_path, "[Result \"*\"]\n\n1. e4 *\n").unwrap();
    let ingest = DriverIngestConfig {
        replay: ReplayConfig::interchange(),
        ..Default::default()
    };
    let db = PgnDatabase::open_path(&pgn_path, ingest.clone()).unwrap();
    let cancel = Cancel::default();
    let mut game = parse_plybyte_strict("[Event \"Semicolon\"]\n[Result \"*\"]\n\n; root }\n1. ; before }\ne4 ; after }\n(1. d4 ; alt }\n) e5 *").unwrap().remove(0);
    game.header.result = Fact::Value(Score::Unfinished);
    let snap = db.snapshot();
    let receipt = db
        .commit_batch(snap, vec![Mutation::Insert(game.clone())], &cancel)
        .unwrap();
    let reopened = PgnDatabase::open_path(&pgn_path, ingest).unwrap();
    assert_eq!(reopened.snapshot(), receipt.snapshot);
    let loaded = reopened
        .read(&cancel, |s| {
            let mut scratch = ();
            s.read_record(chessdb::GameId(1), &mut scratch)
        })
        .unwrap();
    assert_eq!(loaded.record.game.line, game.line);
    let mut malformed = game;
    malformed
        .line
        .initial_comments
        .push("unrepresentable }\nsecond line".into());
    assert!(
        reopened
            .commit_batch(receipt.snapshot, vec![Mutation::Insert(malformed)], &cancel)
            .is_err()
    );
    assert_eq!(reopened.snapshot(), receipt.snapshot);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn converged_gigachess_standard_fen_with_only_black_rights_remains_standard() {
    let fen = "rnbqkb1r/ppppp1pp/3n1p2/8/1QP5/5P2/PP1PP1PP/RNBK1BNR b kq - 6 5";
    let input = format!("[SetUp \"1\"]\n[FEN \"{fen}\"]\n[Result \"*\"]\n\n*");
    let game = parse_plybyte_strict(&input).unwrap().remove(0);
    assert!(!game.start.board().unwrap().is_chess960());
    assert_eq!(game.start.board().unwrap().to_fen(), fen);
    let implicit = gigachess::fen::parse_fen(fen).unwrap();
    assert!(!implicit.is_chess960());
    let mut out = Vec::new();
    pgnvault_driver::write_pgn_header(
        &game.header,
        &game.start,
        &mut out,
        &CanonicalWriterConfig::default(),
        &Cancel::default(),
    )
    .unwrap();
    let text = std::str::from_utf8(&out).unwrap();
    assert!(!text.contains("[Variant "));
    out.extend(b"*");
    assert_eq!(
        parse_plybyte_strict(std::str::from_utf8(&out).unwrap()).unwrap(),
        vec![game]
    );
}
