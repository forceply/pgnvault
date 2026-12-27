use chessdb::GameId;
use chessdb::read::{Database as _, RecordRead as _};
use chessdb::record::Cancel;
use chessdb::write::Mutation;
use pgnvault::driver::{DriverIngestConfig, PgnDatabase};
use pgnvault::{
    CanonicalWriter, CanonicalWriterConfig, CastlingNotation, GameTermination, NullMovePolicy,
    ParseMode, ParseOptions, RecordId, RecordStatus, ReplayConfig, SanError, SanPolicy,
    SuffixPolicy, VariantMode,
    gigachess::{Board, Color, Move, Variant, fen},
    replay_record, resolve_san_and_play, resolve_san_strict, resolve_san_with_policy,
};

#[test]
fn strict_default_continues_rejecting_zero_lowercase_castling_and_null_moves() {
    let board = fen::parse_fen("r3k2r/pppppppp/8/8/8/8/PPPPPPPP/R3K2R w KQkq - 0 1").unwrap();
    for tok in ["0-0", "0-0-0", "o-o", "o-o-o", "--", "Z0"] {
        assert_eq!(
            resolve_san_strict(&board, tok, SuffixPolicy::ValidatePresent),
            Err(SanError::Malformed),
            "strict mode must reject `{tok}`"
        );
    }
    assert!(resolve_san_strict(&board, "O-O", SuffixPolicy::ValidatePresent).is_ok());
    assert!(resolve_san_strict(&board, "O-O-O", SuffixPolicy::ValidatePresent).is_ok());
}

#[test]
fn tolerant_castling_resolves_standard_chess960_and_suffixes_and_emits_canonical_o() {
    let policy = SanPolicy {
        castling: CastlingNotation::Tolerant,
        null_moves: NullMovePolicy::Reject,
    };

    // Standard castling + check suffix
    let check_board = fen::parse_fen("3k4/8/8/8/8/8/8/R3K2R w KQ - 0 1").unwrap();
    for tok in ["0-0-0+", "o-o-o+", "O-O-O+"] {
        let mut b = check_board;
        let res = resolve_san_and_play(&mut b, tok, SuffixPolicy::RequireExact, policy).unwrap();
        assert_eq!(res.actual_suffix, Some('+'));
        assert_eq!(
            b.to_fen(),
            "3k4/8/8/8/8/8/8/2KR3R b - - 1 1",
            "wrong board after {tok}"
        );
    }
    // Missing required '+' rejected under RequireExact even when castling is tolerant
    assert_eq!(
        resolve_san_with_policy(&check_board, "0-0-0", SuffixPolicy::RequireExact, policy),
        Err(SanError::InvalidSuffix {
            found: None,
            expected: Some('+'),
        })
    );

    // Chess960 castling with numeric zeros and lowercase letters
    let c960 = fen::parse_fen_with_variant(
        "rk2r3/pppppppp/8/8/8/8/PPPPPPPP/RK2R3 w AEae - 0 1",
        Variant::Chess960,
    )
    .unwrap();
    let res_k =
        resolve_san_with_policy(&c960, "0-0", SuffixPolicy::ValidatePresent, policy).unwrap();
    let res_q =
        resolve_san_with_policy(&c960, "o-o-o", SuffixPolicy::ValidatePresent, policy).unwrap();
    assert_eq!(
        res_k.mv,
        resolve_san_strict(&c960, "O-O", SuffixPolicy::ValidatePresent)
            .unwrap()
            .mv
    );
    assert_eq!(
        res_q.mv,
        resolve_san_strict(&c960, "O-O-O", SuffixPolicy::ValidatePresent)
            .unwrap()
            .mv
    );

    // CanonicalWriter normalizes 0-0 / 0-0-0 / o-o / o-o-o to standard O-O / O-O-O
    let raw = concat!(
        "[Event \"Castling Compat\"]\n",
        "[Site \"Test\"]\n",
        "[Date \"2026.12.27\"]\n",
        "[Round \"1\"]\n",
        "[White \"Alpha\"]\n",
        "[Black \"Beta\"]\n",
        "[Result \"*\"]\n\n",
        "1. e4 e5 2. Nf3 Nc6 3. Bc4 Bc5 4. 0-0 Nf6 (4... d6 5. d3 Be6 6. Nc3 Qd7 7. Be3 o-o-o) 5. d3 0-0 *\n",
    );
    let cfg = ReplayConfig {
        san_policy: policy,
        variant_mode: VariantMode::AutoFromTag,
        parse_options: ParseOptions {
            parse_mode: ParseMode::Strict,
            ..ParseOptions::default()
        },
        ..ReplayConfig::default()
    };
    let replayed = replay_record(
        raw.as_bytes(),
        0,
        RecordId(0),
        RecordStatus::Terminated(GameTermination::Star),
        &cfg,
    )
    .unwrap();
    assert_eq!(replayed.mainline.len(), 10);
    assert_eq!(replayed.variations.len(), 1);
    assert_eq!(replayed.variations[0].plies.len(), 7);

    let mut out = Vec::new();
    CanonicalWriter::new(CanonicalWriterConfig::default())
        .write_record_from_source(raw.as_bytes(), 0, RecordId(0), &cfg, &mut out)
        .unwrap();
    let rendered = String::from_utf8(out).unwrap();
    let collapsed = rendered.split_whitespace().collect::<Vec<_>>().join(" ");
    assert!(collapsed.contains("4. O-O"), "{rendered}");
    assert!(collapsed.contains("5. d3 O-O"), "{rendered}");
    assert!(collapsed.contains("7. Be3 O-O-O"), "{rendered}");
    assert!(!rendered.contains("0-0"), "{rendered}");
    assert!(!rendered.contains("o-o"), "{rendered}");
}

#[test]
fn analysis_null_move_policy_validates_legality_clocks_ep_and_rejects_in_check_or_suffixed() {
    let policy = SanPolicy::tolerant_analysis();

    // Legal null move clears en passant and flips turn
    let mut board = Board::startpos();
    resolve_san_and_play(&mut board, "e4", SuffixPolicy::ValidatePresent, policy).unwrap();
    assert!(board.en_passant().is_some());
    let res = resolve_san_and_play(&mut board, "--", SuffixPolicy::RequireExact, policy).unwrap();
    assert_eq!(res.mv, Move::NULL);
    assert!(board.en_passant().is_none());
    assert_eq!(board.turn(), Color::White);
    assert_eq!(board.fullmove_number(), 2);

    // Z0 alias works identically
    let mut board_z0 = Board::startpos();
    resolve_san_and_play(&mut board_z0, "e4", SuffixPolicy::ValidatePresent, policy).unwrap();
    let res_z0 =
        resolve_san_and_play(&mut board_z0, "Z0", SuffixPolicy::ValidatePresent, policy).unwrap();
    assert_eq!(res_z0.mv, Move::NULL);
    assert_eq!(board_z0.to_fen(), board.to_fen());

    // Suffixed null moves are malformed even under AllowAnalysis
    for bad in ["--+", "--#", "Z0+", "Z0#"] {
        assert_eq!(
            resolve_san_with_policy(&board, bad, SuffixPolicy::Ignore, policy),
            Err(SanError::Malformed),
            "suffixed null move `{bad}` must fail"
        );
    }

    // Null move while in check is illegal
    let in_check =
        fen::parse_fen("rnbqkbnr/ppppp1pp/5p2/7Q/4P3/8/PPPP1PPP/RNB1KBNR b KQkq - 1 2").unwrap();
    assert!(in_check.in_check());
    assert_eq!(
        resolve_san_with_policy(&in_check, "--", SuffixPolicy::ValidatePresent, policy),
        Err(SanError::Illegal)
    );
    assert_eq!(
        resolve_san_with_policy(&in_check, "Z0", SuffixPolicy::ValidatePresent, policy),
        Err(SanError::Illegal)
    );
}

#[test]
fn pgn_driver_round_trips_tolerant_castling_and_null_moves_and_rejects_null_in_strict_mode() {
    let pgn = concat!(
        "[Event \"Analysis\"]\n",
        "[Site \"Lab\"]\n",
        "[Date \"2026.12.27\"]\n",
        "[Round \"1\"]\n",
        "[White \"White\"]\n",
        "[Black \"Black\"]\n",
        "[Result \"*\"]\n\n",
        "1. e4 e5 2. Nf3 Nc6 3. Bc4 Bc5 4. 0-0 Z0 (4... Nf6 5. -- 0-0) 5. d3 *\n",
    );

    // Default strict driver rejects 0-0 / Z0 / --
    assert!(PgnDatabase::from_bytes(pgn.as_bytes().to_vec(), ReplayConfig::default()).is_err());

    let unique = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let base_dir = std::env::temp_dir().join(format!(
        "pgnvault-castling-null-test-{}-{unique}",
        std::process::id()
    ));
    std::fs::create_dir_all(&base_dir).unwrap();
    let src_path = base_dir.join("analysis.pgn");
    let ws_dir = base_dir.join("ws");
    std::fs::write(&src_path, pgn.as_bytes()).unwrap();

    // Tolerant + AllowAnalysis durable driver ingests, exposes Move::NULL, commits, and reopens identically
    let tolerant_ingest = DriverIngestConfig {
        replay: ReplayConfig {
            san_policy: SanPolicy::tolerant_analysis(),
            ..ReplayConfig::default()
        },
        ..DriverIngestConfig::default()
    };
    let db = PgnDatabase::open_with_workspace(&src_path, &ws_dir, tolerant_ingest.clone()).unwrap();

    let cancel = Cancel::default();
    let rec = db
        .read(&cancel, |s| {
            let mut scratch = ();
            s.read_record(GameId(0), &mut scratch)
        })
        .unwrap();
    assert_eq!(rec.record.game.line.moves.len(), 9);
    assert_eq!(rec.record.game.line.moves[7].word, Move::NULL.word());
    assert_eq!(
        rec.record.game.line.moves[7].alternatives[0].moves[1].word,
        Move::NULL.word()
    );

    // Durable commit of the same Game succeeds under AllowAnalysis and emits canonical O-O & --
    let snap = db.snapshot();
    db.commit_bulk_batch(
        snap,
        vec![Mutation::Replace(rec.record.game.clone())],
        &cancel,
    )
    .unwrap();
    let exported = String::from_utf8(
        db.export_canonical_for_snapshot(db.snapshot(), CanonicalWriterConfig::default())
            .unwrap(),
    )
    .unwrap();
    let collapsed = exported.split_whitespace().collect::<Vec<_>>().join(" ");
    assert!(collapsed.contains("4. O-O --"), "{exported}");
    assert!(collapsed.contains("5. -- O-O"), "{exported}");
    assert!(!exported.contains("0-0"), "{exported}");
    assert!(!exported.contains("Z0"), "{exported}");

    // Reopen from durable workspace verifies exact logical round-trip
    drop(db);
    let reopened = PgnDatabase::open_with_workspace(&src_path, &ws_dir, tolerant_ingest).unwrap();
    let rec2 = reopened
        .read(&cancel, |s| {
            let mut scratch = ();
            s.read_record(GameId(0), &mut scratch)
        })
        .unwrap();
    assert_eq!(rec2.record.game, rec.record.game);

    // Strict durable driver explicitly rejects committing a Game containing Move::NULL
    let strict_src = base_dir.join("strict.pgn");
    let strict_ws = base_dir.join("strict-ws");
    std::fs::write(
        &strict_src,
        b"[Event \"S\"]\n[Site \"S\"]\n[Date \"2026.12.27\"]\n[Round \"1\"]\n[White \"A\"]\n[Black \"B\"]\n[Result \"*\"]\n\n1. e4 *\n",
    )
    .unwrap();
    let strict_db =
        PgnDatabase::open_with_workspace(&strict_src, &strict_ws, DriverIngestConfig::default())
            .unwrap();
    let strict_err = strict_db.commit_bulk_batch(
        strict_db.snapshot(),
        vec![Mutation::Insert(rec.record.game.clone())],
        &cancel,
    );
    assert!(
        matches!(strict_err, Err(chessdb::record::Error::Unsupported(_))),
        "expected Unsupported when committing null move under strict policy, got {strict_err:?}"
    );

    let _ = std::fs::remove_dir_all(&base_dir);
}
