#![forbid(unsafe_code)]

use chessdb::metadata::{Fact, PartialDate, Score};
use chessdb::record::records::{PlayableRecord, RecordAttributes, RecordKind};
use chessdb::record::{Annotation, Entity, Game, Header, Line, Node, Start};
use gigachess::san::san_to_move;
use gigachess::{Board, Move};
use pgnvault_core::{
    AnnotationIndexMode, CanonicalMovetextEmitter, CanonicalWriter, CanonicalWriterConfig,
    ChessBaseTagWriter, FusedChessBaseSink, GAME_POSITION, LANGUAGE_ANY, LANGUAGE_ENGLISH,
    NativeEmissionBudget, NativeEmissionError, NativeLocalizedText, NativeOutputProfile,
    NativePgnWriter, NativeTrainingSolution, NativeTrainingSpec, ParseOptions, PassthroughWriter,
    TreeChessBaseSink, push_canonical_tag_bytes, scan_partition, split_game_ranges, split_games,
};
use pgnvault_driver::format_playable_record_canonical;

#[test]
fn three_output_profiles_are_distinct_and_preserved() {
    assert_ne!(
        NativeOutputProfile::OriginalPassthrough,
        NativeOutputProfile::Canonical
    );
    assert_ne!(
        NativeOutputProfile::Canonical,
        NativeOutputProfile::ChessBaseCompatible
    );
    assert_ne!(
        NativeOutputProfile::OriginalPassthrough,
        NativeOutputProfile::ChessBaseCompatible
    );

    let src = b"% header escape\n[White \"A\"]\n[Event \"B\"]\n\n1. e4  e5  *\n";
    let (part, rep) = scan_partition(src, &ParseOptions::default());
    assert_eq!(rep.error_records, 0);
    assert_eq!(PassthroughWriter::reconstruct_partition(src, &part), src);

    let canon = CanonicalWriter::new(CanonicalWriterConfig::default())
        .format_record_bytes(
            &src[part.records[0].trimmed_range.start as usize
                ..part.records[0].trimmed_range.end as usize],
            0,
            part.records[0].id,
            &pgnvault_core::ReplayConfig::default(),
        )
        .expect("canonical");
    let canon_str = String::from_utf8(canon).unwrap();
    assert!(canon_str.starts_with("[Event \"B\"]\n[White \"A\"]\n\n1. e4 e5 *\n"));
}

#[test]
fn chessbase_tags_escaping_initials_rounds_and_clocks() {
    let mut out = Vec::new();
    let mut tags = ChessBaseTagWriter::new(&mut out);
    tags.push_escaped_tag(b"[Event \"", "Match [10 sec/move] Odds \u{e025}d1");
    tags.push_escaped_tag(b"[Site \"", "Staunton\\Owen \"Live\"");
    tags.push_raw_tag(b"[Date \"", "2026.12.25");
    tags.push_round_tag(5, 2);
    tags.push_round_tag(0, 4);
    tags.push_player_tag(b"[White \"", Some(("Delaire", "H")));
    tags.push_player_tag(b"[Black \"", Some(("Ward", "JH")));
    tags.push_player_tag(b"[Annotator \"", Some(("Keres", "Paul")));
    tags.push_player_tag(b"[Empty \"", None);
    tags.push_clock_tag(b"[WhiteClock \"", 1, 5, 9);
    tags.finish_tags();

    let got = String::from_utf8(out).unwrap();
    assert_eq!(
        got,
        concat!(
            "[Event \"Match \\[10 sec/move\\] Odds Qd1\"]\n",
            "[Site \"Staunton\\Owen \\\"Live\\\"\"]\n",
            "[Date \"2026.12.25\"]\n",
            "[Round \"5.2\"]\n",
            "[Round \"?.4\"]\n",
            "[White \"Delaire, H.\"]\n",
            "[Black \"Ward, JH.\"]\n",
            "[Annotator \"Keres, Paul\"]\n",
            "[Empty \"?\"]\n",
            "[WhiteClock \"1:05:09\"]\n",
            "\n"
        )
    );
}

#[test]
fn fused_branch_pivot_at_ply_one_and_deep_variations_match_tree_mode() {
    trait TestSink {
        fn before(&mut self, b: &Board, mv: Move);
        fn after(&mut self, b: &Board);
        fn branch(&mut self);
        fn resume(&mut self);
    }
    impl TestSink for FusedChessBaseSink<'_, '_> {
        fn before(&mut self, b: &Board, mv: Move) {
            self.on_move_before(b, mv);
        }
        fn after(&mut self, b: &Board) {
            self.on_move_after(b);
        }
        fn branch(&mut self) {
            self.on_branch();
        }
        fn resume(&mut self) {
            self.on_resume();
        }
    }
    impl TestSink for TreeChessBaseSink<'_> {
        fn before(&mut self, b: &Board, mv: Move) {
            self.on_move_before(b, mv);
        }
        fn after(&mut self, b: &Board) {
            self.on_move_after(b);
        }
        fn branch(&mut self) {
            self.on_branch();
        }
        fn resume(&mut self) {
            self.on_resume();
        }
    }
    fn play<S: TestSink>(sink: &mut S, board: &mut Board, san: &str) {
        let mv = san_to_move(board, san).unwrap_or_else(|| panic!("bad san {san}"));
        sink.before(board, mv);
        board.play(mv).unwrap();
        sink.after(board);
    }
    fn drive<S: TestSink>(sink: &mut S) {
        let mut b = Board::startpos();
        let root = b;
        play(sink, &mut b, "e4");
        sink.branch();
        play(sink, &mut b, "e5");
        play(sink, &mut b, "--");
        play(sink, &mut b, "Nf6");
        sink.resume();
        let mut alt1 = root;
        play(sink, &mut alt1, "d4");
        let after_d4 = alt1;
        play(sink, &mut alt1, "d5");
        sink.branch();
        sink.resume();
        let mut alt2 = after_d4;
        play(sink, &mut alt2, "Nf6");
    }

    let mut w = NativePgnWriter::new();
    let mut fused_out = Vec::new();
    {
        let mut sink = w.begin_fused_movetext(&mut fused_out);
        drive(&mut sink);
        assert_eq!(sink.finish().unwrap(), 7);
    }

    let mut tree_out = Vec::new();
    {
        w.clear_annotations();
        let mut sink = w.begin_tree_capture();
        drive(&mut sink);
        let plies = sink.finish().unwrap();
        assert_eq!(plies, 7);
        w.emit_captured_tree(&mut tree_out, plies, AnnotationIndexMode::StoredOrder)
            .unwrap();
    }

    assert_eq!(
        String::from_utf8(fused_out).unwrap(),
        String::from_utf8(tree_out).unwrap()
    );
}

#[test]
fn annotated_emission_nags_graphics_evals_times_medals_evp_tqu_quotes_and_past_end() {
    let mut w = NativePgnWriter::new();
    {
        let arena = w.clear_annotations();
        arena.push_medal(GAME_POSITION, 1);
        arena.set_evp_if_empty(0, 2, [25, 10, -5]);
        arena.push_text(GAME_POSITION, false, LANGUAGE_ANY, b"Source note");
        arena.push_symbols(0, 142, 1, 19);
        arena.push_eval(0, 35, 18);
        arena.push_time_spent(0, 0, 1, 5, 25);
        arena.push_squares(0, &[2, 28]);
        arena.push_arrows(0, &[4, 28, 36]);
        arena.push_medal(0, 32);
        arena.push_quotation_with(0, |s| s.push_str("1-0 Ref,A-Ref,B 1990"));
        arena.push_text(0, false, LANGUAGE_ENGLISH, b"Strong {center}  play");
        let q = [NativeLocalizedText {
            language: LANGUAGE_ENGLISH,
            text: "Best reply?",
        }];
        let fb = [NativeLocalizedText {
            language: LANGUAGE_ENGLISH,
            text: "Good!",
        }];
        let sols = [NativeTrainingSolution {
            choices: &[],
            move_uci: "e7e5",
            feedback: &fb,
            points: 10,
        }];
        arena.push_training(
            1,
            &NativeTrainingSpec {
                is_multiple_choice: false,
                questions: &q,
                hints1: &[],
                hints2: &[],
                solutions: &sols,
            },
        );
        arena.push_text(1, true, LANGUAGE_ENGLISH, &[0xfc, b' ', 0x04]);
        arena.push_text(99, false, LANGUAGE_ENGLISH, b"End note");
    }

    let mut b = Board::startpos();
    let mut sink = w.begin_tree_capture();
    for san in ["e4", "e5"] {
        let mv = san_to_move(&b, san).unwrap();
        sink.on_move_before(&b, mv);
        b.play(mv).unwrap();
        sink.on_move_after(&b);
    }
    let plies = sink.finish().unwrap();
    let mut out = Vec::new();
    w.emit_captured_tree(&mut out, plies, AnnotationIndexMode::StoredOrder)
        .unwrap();
    NativePgnWriter::finish_result_bytes(&mut out, "1-0");
    let text = String::from_utf8(out).unwrap();

    assert!(
        text.starts_with("{[%mdl 1][%evp 0,2,25,10,-5] Source note} 1. e4 $142 $1 $19 "),
        "{text}"
    );
    assert!(
        text.contains(
            "[%eval 35,18] [%emt 0:01:05.25][%csl Gd4][%cal Rd4e4][%mdl 32];1-0 Ref,A-Ref,B 1990 Strong (center) play}"
        ),
        "{text}"
    );
    assert!(
        text.contains(
            "{[%tqu \"En\",\"Best reply?\",\"\",\"\",\"e7e5\",\"Good!\",10] \u{fc} [#]} e5 {End note} 1-0\n\n"
        ),
        "{text}"
    );
}

#[test]
fn emission_budgets_fail_atomically_across_dimensions() {
    let mut w = NativePgnWriter::with_budget(NativeEmissionBudget {
        max_record_bytes: 8,
        ..Default::default()
    });
    let mut out = b"KEEP".to_vec();
    let mut b = Board::startpos();
    let mut sink = w.begin_fused_movetext(&mut out);
    for san in ["e4", "e5", "Nf3", "Nc6"] {
        let mv = san_to_move(&b, san).unwrap();
        sink.on_move_before(&b, mv);
        b.play(mv).unwrap();
        sink.on_move_after(&b);
    }
    assert!(matches!(
        sink.finish(),
        Err(NativeEmissionError::BudgetExceeded("max_record_bytes"))
    ));
    assert_eq!(out, b"KEEP");

    let mut w2 = NativePgnWriter::with_budget(NativeEmissionBudget {
        max_annotations: 1,
        ..Default::default()
    });
    let arena = w2.clear_annotations();
    assert!(arena.push_text(0, false, LANGUAGE_ENGLISH, b"ok"));
    assert!(!arena.push_text(0, false, LANGUAGE_ENGLISH, b"exceed"));
    assert!(arena.is_budget_exceeded());
}

#[test]
fn canonical_streaming_emitter_and_driver_parity() {
    let mut b = Board::startpos();
    let e4 = san_to_move(&b, "e4").unwrap();
    b.play(e4).unwrap();
    let e5 = san_to_move(&b, "e5").unwrap();
    b.play(e5).unwrap();

    let game = Game {
        header: Header {
            id: chessdb::GameId(0),
            event: Entity {
                id: None,
                name: Some("CanonicalTest".into()),
            },
            site: Entity {
                id: None,
                name: Some("Jerusalem".into()),
            },
            date: PartialDate {
                year: 2026,
                month: Some(12),
                day: Some(25),
            },
            round: Some("1".into()),
            white: Entity {
                id: None,
                name: Some("White".into()),
            },
            black: Entity {
                id: None,
                name: Some("Black".into()),
            },
            result: Fact::Value(Score::Draw),
            white_elo: Fact::Value(2500),
            black_elo: Fact::Value(2450),
            eco: Some("C20".into()),
            tags: Default::default(),
            mainline_plies: 2,
        },
        start: Start::Standard,
        line: Line {
            initial_comments: vec!["Intro".into()],
            moves: vec![
                Node {
                    word: e4.word(),
                    annotation: Annotation {
                        before: Vec::new(),
                        after: Vec::new(),
                        nags: Vec::new(),
                    },
                    alternatives: vec![],
                },
                Node {
                    word: e5.word(),
                    annotation: Annotation {
                        before: Vec::new(),
                        after: Vec::new(),
                        nags: Vec::new(),
                    },
                    alternatives: vec![],
                },
            ],
        },
    };
    let mut attributes = RecordAttributes::authored(&game).unwrap();
    attributes.kind = RecordKind::Game;
    let rec = PlayableRecord { attributes, game };
    let driver_bytes =
        format_playable_record_canonical(&rec, CanonicalWriterConfig::default()).unwrap();

    let mut core_bytes = Vec::new();
    let nl = b"\n";
    push_canonical_tag_bytes(&mut core_bytes, "Event", "CanonicalTest", nl).unwrap();
    push_canonical_tag_bytes(&mut core_bytes, "Site", "Jerusalem", nl).unwrap();
    push_canonical_tag_bytes(&mut core_bytes, "Date", "2026.12.25", nl).unwrap();
    push_canonical_tag_bytes(&mut core_bytes, "Round", "1", nl).unwrap();
    push_canonical_tag_bytes(&mut core_bytes, "White", "White", nl).unwrap();
    push_canonical_tag_bytes(&mut core_bytes, "Black", "Black", nl).unwrap();
    push_canonical_tag_bytes(&mut core_bytes, "Result", "1/2-1/2", nl).unwrap();
    push_canonical_tag_bytes(&mut core_bytes, "WhiteElo", "2500", nl).unwrap();
    push_canonical_tag_bytes(&mut core_bytes, "BlackElo", "2450", nl).unwrap();
    push_canonical_tag_bytes(&mut core_bytes, "ECO", "C20", nl).unwrap();
    core_bytes.extend_from_slice(nl);
    let mut em = CanonicalMovetextEmitter::new(&mut core_bytes, CanonicalWriterConfig::default());
    em.push_comment("Intro").unwrap();
    let mut b0 = Board::startpos();
    em.push_move_number(1, true);
    let mut b1 = b0;
    b1.play(e4).unwrap();
    em.push_san_split(&b0, e4, &b1).unwrap();
    b0 = b1;
    let mut b2 = b0;
    b2.play(e5).unwrap();
    em.push_san_split(&b0, e5, &b2).unwrap();
    em.finish("1/2-1/2");

    assert_eq!(driver_bytes, core_bytes);
}

#[test]
fn split_game_ranges_handles_bom_comments_ravs_crlf_and_nul_fallback() {
    let text = concat!(
        "\u{feff}% escape line\r\n",
        "[Event \"A\"]\r\n; inter-tag comment\r\n[White \"W\"]\r\n\r\n",
        "1. e4 {blank\r\n\r\n[Fake \"Tag\"]\r\ninside comment} (1. d4 *) e5 1-0\r\n\r\n",
        "[Event \"B\"]\r\n\r\n1. c4 e5 0-1"
    );
    let games = split_games(text.as_bytes());
    assert_eq!(games.len(), 2);
    assert!(games[0].contains("[Fake \"Tag\"]"));
    assert!(games[1].contains("1. c4 e5 0-1"));
    assert!(!games[1].contains('\r'));

    let with_nul = b"[Event \"A\"]\n\n1. e4 {bad\0byte} e5 1-0\n\n[Event \"B\"]\n\n1. d4 d5 0-1\n";
    let ranges = split_game_ranges(with_nul);
    assert_eq!(ranges.len(), 2);
}

#[test]
fn emission_order_vs_stored_order_nested_variations_and_annotations() {
    fn build_and_emit(mode: AnnotationIndexMode) -> String {
        let mut w = NativePgnWriter::new();
        {
            let arena = w.clear_annotations();
            arena.push_text(1, false, LANGUAGE_ENGLISH, b"pos-one");
            arena.push_symbols(2, 0, 1, 0);
            arena.push_text(3, false, LANGUAGE_ENGLISH, b"pos-three");
        }
        let mut b = Board::startpos();
        let root = b;
        let mut sink = w.begin_tree_capture();
        let e4 = san_to_move(&b, "e4").unwrap();
        sink.on_move_before(&b, e4);
        b.play(e4).unwrap();
        sink.on_move_after(&b);
        sink.on_branch();
        let e5 = san_to_move(&b, "e5").unwrap();
        sink.on_move_before(&b, e5);
        b.play(e5).unwrap();
        sink.on_move_after(&b);
        sink.on_resume();
        let mut alt = root;
        for s in ["d4", "d5"] {
            let mv = san_to_move(&alt, s).unwrap();
            sink.on_move_before(&alt, mv);
            alt.play(mv).unwrap();
            sink.on_move_after(&alt);
        }
        let plies = sink.finish().unwrap();
        assert_eq!(plies, 4);
        let mut out = Vec::new();
        w.emit_captured_tree(&mut out, plies, mode).unwrap();
        NativePgnWriter::finish_result_bytes(&mut out, "*");
        String::from_utf8(out).unwrap()
    }

    let stored = build_and_emit(AnnotationIndexMode::StoredOrder);
    assert_eq!(
        stored,
        "1. e4 (1. d4 $1 d5 {pos-three}) 1... e5 {pos-one} *\n\n"
    );

    let emission = build_and_emit(AnnotationIndexMode::EmissionOrder);
    assert_eq!(
        emission,
        "1. e4 (1. d4 {pos-one} d5 $1) 1... e5 {pos-three} *\n\n"
    );
}

#[test]
fn special_tags_chess960_figurines_and_malformed_canonical_rejections() {
    let mut out = Vec::new();
    let mut tags = ChessBaseTagWriter::new(&mut out);
    tags.push_escaped_tag(
        b"[Event \"",
        "Figs \u{e024}\u{e025}\u{e026}\u{e027}\u{e028}\u{e029}",
    );
    tags.push_player_tag(b"[White \"", Some(("Diermen", "H ")));
    tags.push_raw_tag(b"[Variant \"", "Chess960");
    tags.push_raw_tag(b"[SetUp \"", "1");
    tags.push_raw_tag(
        b"[FEN \"",
        "bbqnnrkr/pppppppp/8/8/8/8/PPPPPPPP/BBQNNRKR w KQkq - 0 0",
    );
    tags.finish_tags();
    let s = String::from_utf8(out).unwrap();
    assert!(s.contains("[Event \"Figs KQRBNP\"]\n"), "{s}");
    assert!(s.contains("[White \"Diermen, H .\"]\n"), "{s}");
    assert!(s.contains("[Variant \"Chess960\"]\n"), "{s}");
    assert!(s.contains(" 0 0\"]\n"), "{s}");

    assert!(pgnvault_core::validate_canonical_tag_name("").is_err());
    assert!(pgnvault_core::validate_canonical_tag_name("Bad Tag").is_err());
    assert!(pgnvault_core::validate_canonical_tag_name("-LeadingDash").is_err());

    let mut cbuf = Vec::new();
    assert!(matches!(
        push_canonical_tag_bytes(&mut cbuf, "Event", "line1\nline2", b"\n"),
        Err(NativeEmissionError::InvalidCanonical(_))
    ));
    assert!(matches!(
        push_canonical_tag_bytes(&mut cbuf, "Event", "nul\0byte", b"\n"),
        Err(NativeEmissionError::InvalidCanonical(_))
    ));
    assert!(matches!(
        pgnvault_core::validate_canonical_comment("has } brace"),
        Err(NativeEmissionError::InvalidCanonical(_))
    ));
    assert!(pgnvault_core::validate_canonical_pgn_comment("has } brace").is_ok());
    assert!(pgnvault_core::validate_canonical_pgn_comment("has }\nnewline").is_err());
    assert!(pgnvault_core::validate_canonical_pgn_comment("has }\r").is_err());
    assert!(pgnvault_core::validate_canonical_pgn_comment("has }\0nul").is_err());
    assert!(matches!(
        pgnvault_core::validate_canonical_comment("has\r\ncrlf"),
        Err(NativeEmissionError::InvalidCanonical(_))
    ));
    assert!(matches!(
        pgnvault_core::validate_canonical_comment("has\0nul"),
        Err(NativeEmissionError::InvalidCanonical(_))
    ));

    let mut w_depth = NativePgnWriter::with_budget(NativeEmissionBudget {
        max_variation_depth: 1,
        ..Default::default()
    });
    let mut sink = w_depth.begin_tree_capture();
    let mut b = Board::startpos();
    let e4 = san_to_move(&b, "e4").unwrap();
    sink.on_move_before(&b, e4);
    b.play(e4).unwrap();
    sink.on_move_after(&b);
    sink.on_branch();
    sink.on_branch();
    assert!(matches!(
        sink.finish(),
        Err(NativeEmissionError::BudgetExceeded("max_variation_depth"))
    ));

    let mut w_ann_bytes = NativePgnWriter::with_budget(NativeEmissionBudget {
        max_annotation_bytes: 4,
        ..Default::default()
    });
    let arena = w_ann_bytes.clear_annotations();
    assert!(arena.push_text(0, false, LANGUAGE_ENGLISH, b"1234"));
    assert!(!arena.push_text(0, false, LANGUAGE_ENGLISH, b"5"));
    assert!(arena.is_budget_exceeded());
}

#[test]
fn multi_worker_private_writers_emit_byte_identical_ordered_output() {
    let render_range = |start: u32, end: u32| -> Vec<u8> {
        let mut writer = NativePgnWriter::new();
        let mut chunk = Vec::new();
        for id in start..end {
            let mut tags = ChessBaseTagWriter::new(&mut chunk);
            tags.push_escaped_tag(b"[Event \"", "WorkerParity");
            tags.push_round_tag(id as i32 + 1, 0);
            tags.push_raw_tag(b"[Result \"", "1-0");
            tags.finish_tags();
            let mut b = Board::startpos();
            if id % 3 == 0 {
                let arena = writer.clear_annotations();
                arena.push_symbols(0, 0, 1, 0);
                arena.push_text(1, false, LANGUAGE_ENGLISH, b"Annotated worker test");
                let plies = {
                    let mut sink = writer.begin_tree_capture();
                    for s in ["e4", "e5", "Nf3", "Nc6"] {
                        let mv = san_to_move(&b, s).unwrap();
                        sink.on_move_before(&b, mv);
                        b.play(mv).unwrap();
                        sink.on_move_after(&b);
                    }
                    sink.finish().unwrap()
                };
                writer
                    .emit_captured_tree(&mut chunk, plies, AnnotationIndexMode::StoredOrder)
                    .unwrap();
            } else {
                writer.clear_annotations();
                let mut sink = writer.begin_fused_movetext(&mut chunk);
                for s in ["d4", "d5", "c4", "e6"] {
                    let mv = san_to_move(&b, s).unwrap();
                    sink.on_move_before(&b, mv);
                    b.play(mv).unwrap();
                    sink.on_move_after(&b);
                }
                sink.finish().unwrap();
            }
            NativePgnWriter::finish_result_bytes(&mut chunk, "1-0");
        }
        chunk
    };

    let expected = render_range(0, 120);
    for workers in [2usize, 4usize] {
        let step = 120 / workers;
        let handles: Vec<_> = (0..workers)
            .map(|w| {
                let s = (w * step) as u32;
                let e = if w + 1 == workers {
                    120
                } else {
                    ((w + 1) * step) as u32
                };
                std::thread::spawn(move || render_range(s, e))
            })
            .collect();
        let mut combined = Vec::with_capacity(expected.len());
        for h in handles {
            combined.extend_from_slice(&h.join().unwrap());
        }
        assert_eq!(
            combined, expected,
            "worker count {workers} diverged from 1-worker output"
        );
    }
}
