//! `pgnvault-driver` (`Q0`–`Q3`) integration and `chessdb-conformance =0.5.0` suite
//! against the independently authored `G12` transposition/variation/annotation corpus (`N11`).

#![forbid(unsafe_code)]

use std::collections::{BTreeMap, BTreeSet};

use chessdb::annotation::{
    Criterion as AnnCriterion, Inventory, Predicate as AnnPredicate, Scope as AnnScope,
};
use chessdb::metadata::{Fact, MetadataView, PartialDate, Score, TextField};
use chessdb::query::{
    BoardAtom, Cancellation, Eligibility, ExactPosition, ExplorerRow, ExplorerStats, Expr,
    MetadataAtom, PageRequest, PositionSearch, Projection, Query, QueryPages, QueryWitnesses,
    RecordAtom, Sort, VariationScope, Window,
};
use chessdb::read::{Database, OpeningCount, RecordRead, SearchCount};
use chessdb::record::records::{PlayableRecord, RecordAttributes};
use chessdb::record::{Annotation, Cancel, Entity, Game, Header, Line, Node, Start};
use chessdb::text::TextMatch;
use chessdb::{
    BorrowedHeader, BorrowedMainline, BorrowedVariations, GameId, MainlineView, MoveNumbering,
};
use chessdb_conformance::{
    GoldenAnnotationOutcome, GoldenAnnotationQuery, GoldenOpening, GoldenPreparedOpening,
    GoldenRead, check_annotation_query, check_opening, check_prepared_opening, check_read,
};
use gigachess::Board;
use pgnvault_core::replay::ReplayConfig;
use pgnvault_driver::PgnDatabase;
use pgnvault_testkit::expect::{legal_move, replay_moves};
use pgnvault_testkit::fixtures::G12_TRANSPOSITION_CORPUS;

/// Independently construct the exact expected `PlayableRecord`s for `G12_TRANSPOSITION_CORPUS`
/// directly from chess rules via `gigachess =0.6.0` (never from `PgnDatabase`).
fn g12_golden_records() -> Vec<PlayableRecord> {
    let start = Board::startpos();

    // Game 0: 1. d4 Nf6 2. c4 e6 {Indian transpose} (2... g6) 3. Nc3 1-0
    let g0_main = replay_moves(
        &start,
        &[
            ("d2", "d4", None),
            ("g8", "f6", None),
            ("c2", "c4", None),
            ("e7", "e6", None),
            ("b1", "c3", None),
        ],
    );
    // Variation 2... g6 forks from position after 2. c4 (ply 3, index 2)
    let after_c4 = Board::from_board96(&g0_main.plies[2].raw_board96_after).unwrap();
    let g6_mv = legal_move(&after_c4, "g7", "g6", None);

    let g0_line = Line {
        initial_comments: Vec::new(),
        moves: vec![
            Node {
                word: g0_main.plies[0].mv.word(),
                annotation: Annotation {
                    before: vec![],
                    after: vec![],
                    nags: vec![],
                },
                alternatives: vec![],
            },
            Node {
                word: g0_main.plies[1].mv.word(),
                annotation: Annotation {
                    before: vec![],
                    after: vec![],
                    nags: vec![],
                },
                alternatives: vec![],
            },
            Node {
                word: g0_main.plies[2].mv.word(),
                annotation: Annotation {
                    before: vec![],
                    after: vec![],
                    nags: vec![],
                },
                alternatives: vec![],
            },
            Node {
                word: g0_main.plies[3].mv.word(),
                annotation: Annotation {
                    before: vec![],
                    after: vec!["Indian transpose".into()],
                    nags: vec![],
                },
                alternatives: vec![Line {
                    initial_comments: vec![],
                    moves: vec![Node {
                        word: g6_mv.word(),
                        annotation: Annotation {
                            before: vec![],
                            after: vec![],
                            nags: vec![],
                        },
                        alternatives: vec![],
                    }],
                }],
            },
            Node {
                word: g0_main.plies[4].mv.word(),
                annotation: Annotation {
                    before: vec![],
                    after: vec![],
                    nags: vec![],
                },
                alternatives: vec![],
            },
        ],
    };
    let g0 = Game {
        header: Header {
            id: GameId(0),
            white: Entity {
                id: None,
                name: Some("Alpha".into()),
            },
            black: Entity {
                id: None,
                name: Some("Beta".into()),
            },
            event: Entity {
                id: None,
                name: Some("TranspositionA".into()),
            },
            site: Entity::default(),
            date: PartialDate {
                year: 2026,
                month: Some(1),
                day: Some(1),
            },
            white_elo: Fact::Missing,
            black_elo: Fact::Missing,
            result: Fact::Value(Score::WhiteWin),
            eco: None,
            round: None,
            tags: BTreeMap::new(),
            mainline_plies: 5,
        },
        start: Start::Standard,
        line: g0_line,
    };
    let r0 = PlayableRecord {
        attributes: RecordAttributes::authored(&g0).unwrap(),
        game: g0,
    };

    // Game 1: 1. c4 e6 2. d4 Nf6 $1 3. Nf3 0-1
    let g1_main = replay_moves(
        &start,
        &[
            ("c2", "c4", None),
            ("e7", "e6", None),
            ("d2", "d4", None),
            ("g8", "f6", None),
            ("g1", "f3", None),
        ],
    );
    let g1_line = Line {
        initial_comments: Vec::new(),
        moves: vec![
            Node {
                word: g1_main.plies[0].mv.word(),
                annotation: Annotation {
                    before: vec![],
                    after: vec![],
                    nags: vec![],
                },
                alternatives: vec![],
            },
            Node {
                word: g1_main.plies[1].mv.word(),
                annotation: Annotation {
                    before: vec![],
                    after: vec![],
                    nags: vec![],
                },
                alternatives: vec![],
            },
            Node {
                word: g1_main.plies[2].mv.word(),
                annotation: Annotation {
                    before: vec![],
                    after: vec![],
                    nags: vec![],
                },
                alternatives: vec![],
            },
            Node {
                word: g1_main.plies[3].mv.word(),
                annotation: Annotation {
                    before: vec![],
                    after: vec![],
                    nags: vec![1],
                },
                alternatives: vec![],
            },
            Node {
                word: g1_main.plies[4].mv.word(),
                annotation: Annotation {
                    before: vec![],
                    after: vec![],
                    nags: vec![],
                },
                alternatives: vec![],
            },
        ],
    };
    let g1 = Game {
        header: Header {
            id: GameId(1),
            white: Entity {
                id: None,
                name: Some("Gamma".into()),
            },
            black: Entity {
                id: None,
                name: Some("Delta".into()),
            },
            event: Entity {
                id: None,
                name: Some("TranspositionB".into()),
            },
            site: Entity::default(),
            date: PartialDate {
                year: 2026,
                month: Some(1),
                day: Some(2),
            },
            white_elo: Fact::Missing,
            black_elo: Fact::Missing,
            result: Fact::Value(Score::BlackWin),
            eco: None,
            round: None,
            tags: BTreeMap::new(),
            mainline_plies: 5,
        },
        start: Start::Standard,
        line: g1_line,
    };
    let r1 = PlayableRecord {
        attributes: RecordAttributes::authored(&g1).unwrap(),
        game: g1,
    };

    vec![r0, r1]
}

struct TempPgnFixture {
    dir: std::path::PathBuf,
    pgn_path: std::path::PathBuf,
}

impl TempPgnFixture {
    fn new(name: &str, bytes: &[u8]) -> Self {
        use std::sync::atomic::{AtomicU64, Ordering};
        static COUNTER: AtomicU64 = AtomicU64::new(1);
        let id = COUNTER.fetch_add(1, Ordering::Relaxed);
        let dir =
            std::env::temp_dir().join(format!("pgnvault-conf-{name}-{}-{id}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let pgn_path = dir.join("source.pgn");
        std::fs::write(&pgn_path, bytes).unwrap();
        Self { dir, pgn_path }
    }

    fn open(&self, cfg: pgnvault_driver::DriverIngestConfig) -> PgnDatabase {
        PgnDatabase::open_path(&self.pgn_path, cfg).unwrap()
    }
}

impl Drop for TempPgnFixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn transposition_target_board() -> Board {
    let mut b = Board::startpos();
    for (f, t) in [("d2", "d4"), ("g8", "f6"), ("c2", "c4"), ("e7", "e6")] {
        let mv = legal_move(&b, f, t, None);
        b.play(mv).unwrap();
    }
    b
}

#[test]
fn conformance_check_read_passes_on_g12_corpus() {
    let db = PgnDatabase::from_bytes(G12_TRANSPOSITION_CORPUS, ReplayConfig::default()).unwrap();
    let golden_recs = g12_golden_records();
    let golden = GoldenRead {
        scope: Eligibility::Games,
        records: &golden_recs,
        inventory: Inventory::NativeSource,
        missing: Some(GameId(99)),
        unsupported: Some(Eligibility::GuidingTexts),
    };
    check_read(&db, &golden).expect("chessdb-conformance check_read must pass");
}

#[test]
fn conformance_check_opening_and_prepared_opening_pass_on_g12_transposition() {
    let db = PgnDatabase::from_bytes(G12_TRANSPOSITION_CORPUS, ReplayConfig::default()).unwrap();
    let stale_db = PgnDatabase::from_bytes_with_generation(
        G12_TRANSPOSITION_CORPUS,
        ReplayConfig::default(),
        2,
    )
    .unwrap();

    let target_board = transposition_target_board();
    let target = ExactPosition::from_board(&target_board);
    let mismatch_target = ExactPosition::from_board(&Board::startpos());

    let nc3_word = legal_move(&target_board, "b1", "c3", None).word();
    let nf3_word = legal_move(&target_board, "g1", "f3", None).word();

    let rows = vec![
        ExplorerRow {
            id: GameId(0),
            ply: 4,
            next: Some(nc3_word),
        },
        ExplorerRow {
            id: GameId(1),
            ply: 4,
            next: Some(nf3_word),
        },
    ];
    let mut continuations = BTreeMap::new();
    continuations.insert(
        Some(nc3_word),
        ExplorerStats {
            count: 1,
            white_wins: 1,
            ..Default::default()
        },
    );
    continuations.insert(
        Some(nf3_word),
        ExplorerStats {
            count: 1,
            black_wins: 1,
            ..Default::default()
        },
    );

    let query = Query::new(Expr::True);
    let golden_opening = GoldenOpening {
        query: &query,
        target: &target,
        rows: &rows,
        continuations: &continuations,
    };

    db.read(&Cancel::default(), |s| {
        check_opening(s, &golden_opening).expect("check_opening must pass");
        assert_eq!(s.opening_count(&query, &target)?, 2);
        Ok(())
    })
    .unwrap();

    let golden_prepared = GoldenPreparedOpening {
        opening: golden_opening,
        additional_sorts: &[Sort::DateAscending, Sort::DateDescending],
        mismatch_target: &mismatch_target,
        stale_database: Some(&stale_db),
    };
    check_prepared_opening(&db, &golden_prepared)
        .expect("chessdb-conformance check_prepared_opening must pass");
}

#[test]
fn conformance_check_annotation_queries_pass_on_g12() {
    let db = PgnDatabase::from_bytes(G12_TRANSPOSITION_CORPUS, ReplayConfig::default()).unwrap();

    // Text comment query: "Indian transpose" -> GameId(0)
    let pred_text = AnnPredicate::new(
        AnnScope::MainlineMove,
        AnnCriterion::Text {
            value: "indian".into(),
            mode: TextMatch::Contains,
        },
    );
    let q_text = Query::new(Expr::atom(RecordAtom::Annotation(pred_text)))
        .with_annotation_inventory(Inventory::NativeSource);
    check_annotation_query(
        &db,
        &GoldenAnnotationQuery {
            query: &q_text,
            outcome: GoldenAnnotationOutcome::Ids(&[GameId(0)]),
        },
    )
    .expect("text annotation query conformance must pass");

    // Symbol NAG `$1` query -> GameId(1)
    let pred_nag = AnnPredicate::new(AnnScope::MainlineMove, AnnCriterion::Symbol(1));
    let q_nag = Query::new(Expr::atom(RecordAtom::Annotation(pred_nag)))
        .with_annotation_inventory(Inventory::NativeSource);
    check_annotation_query(
        &db,
        &GoldenAnnotationQuery {
            query: &q_nag,
            outcome: GoldenAnnotationOutcome::Ids(&[GameId(1)]),
        },
    )
    .expect("symbol NAG annotation query conformance must pass");
}

#[test]
fn q0_q1_q2_q3_queries_and_borrowed_profiles_work_end_to_end() {
    let db = PgnDatabase::from_bytes(G12_TRANSPOSITION_CORPUS, ReplayConfig::default()).unwrap();
    let target_board = transposition_target_board();
    let target = ExactPosition::from_board(&target_board);

    // Variation target: after 1. d4 Nf6 2. c4 g6 (inside RAV of Game 0)
    let mut var_board = Board::startpos();
    for (f, t) in [("d2", "d4"), ("g8", "f6"), ("c2", "c4"), ("g7", "g6")] {
        let mv = legal_move(&var_board, f, t, None);
        var_board.play(mv).unwrap();
    }
    let var_target = ExactPosition::from_board(&var_board);

    db.read(&Cancel::default(), |s| {
        // BorrowedHeader, BorrowedMainline, BorrowedVariations
        let h0 = s.borrowed_header(GameId(0))?;
        assert_eq!(h0.text(TextField::White), Fact::Value("Alpha"));
        assert_eq!(h0.score(), Fact::Value(Score::WhiteWin));

        let mut ml_scratch = ();
        let ml0 = s.borrowed_mainline(GameId(0), &mut ml_scratch)?;
        assert_eq!(ml0.moves().len(), 5);

        let mut var_scratch = ();
        let mut seen_vars = BTreeSet::new();
        s.visit_variations(
            GameId(0),
            &mut var_scratch,
            |path, line| -> Result<(), ()> {
                seen_vars.insert((path.to_vec(), line.len()));
                Ok(())
            },
        )
        .unwrap();
        assert_eq!(seen_vars.len(), 1);
        assert!(seen_vars.contains(&(vec![3, 0], 1)));

        // Q0: Metadata filter (White == "Gamma")
        let q0 = Query::new(Expr::atom(RecordAtom::Metadata(MetadataAtom::Text {
            field: TextField::White,
            value: "Gamma".into(),
            mode: TextMatch::Exact,
        })));
        assert_eq!(s.query_count(&q0)?, 1);
        let p0 = s.page(&q0, &PageRequest::new(10).unwrap(), Cancellation::default())?;
        assert_eq!(p0.ids, vec![GameId(1)]);

        // Q1: Exact position transposition query matches both games at ply 4 with witnesses
        let win_main = Window::new(1, 20, 1, MoveNumbering::Fen, VariationScope::Mainline).unwrap();
        let q1 = Query::new(Expr::atom(RecordAtom::Exists(
            PositionSearch::new(Expr::atom(BoardAtom::Exact(target.clone())), win_main).unwrap(),
        )))
        .with_projection(Projection::AllWitnesses);
        assert_eq!(s.query_count(&q1)?, 2);
        let w0 = s
            .record_witnesses(GameId(0), &q1, Cancellation::default())?
            .expect("Game 0 must match transposition");
        let w1 = s
            .record_witnesses(GameId(1), &q1, Cancellation::default())?
            .expect("Game 1 must match transposition");
        assert_eq!(w0[0].ply, 4);
        assert_eq!(w1[0].ply, 4);

        // Q2: Variation-scoped board query matches `2... g6` ONLY with AllVariations
        let q2_main = Query::new(Expr::atom(RecordAtom::Exists(
            PositionSearch::new(Expr::atom(BoardAtom::Exact(var_target.clone())), win_main)
                .unwrap(),
        )));
        assert_eq!(s.query_count(&q2_main)?, 0);

        let win_all =
            Window::new(1, 20, 1, MoveNumbering::Fen, VariationScope::AllVariations).unwrap();
        let q2_all = Query::new(Expr::atom(RecordAtom::Exists(
            PositionSearch::new(Expr::atom(BoardAtom::Exact(var_target)), win_all).unwrap(),
        )));
        assert_eq!(s.query_count(&q2_all)?, 1);
        let p2 = s.page(
            &q2_all,
            &PageRequest::new(10).unwrap(),
            Cancellation::default(),
        )?;
        assert_eq!(p2.ids, vec![GameId(0)]);

        // Q3: Compound query (White == "Alpha" AND transposition AND annotation("Indian"))
        let q3 = Query::new(
            Expr::atom(RecordAtom::Metadata(MetadataAtom::Text {
                field: TextField::White,
                value: "Alpha".into(),
                mode: TextMatch::Exact,
            }))
            .and(Expr::atom(RecordAtom::Exists(
                PositionSearch::new(Expr::atom(BoardAtom::Exact(target)), win_main).unwrap(),
            )))
            .and(Expr::atom(RecordAtom::Annotation(AnnPredicate::new(
                AnnScope::Any,
                AnnCriterion::Text {
                    value: "Indian".into(),
                    mode: TextMatch::Contains,
                },
            )))),
        )
        .with_annotation_inventory(Inventory::NativeSource);
        assert_eq!(s.query_count(&q3)?, 1);
        let p3 = s.page(&q3, &PageRequest::new(10).unwrap(), Cancellation::default())?;
        assert_eq!(p3.ids, vec![GameId(0)]);

        // Verify ReadRecord returns active playable record
        let mut r_scratch = ();
        let rr = s.read_record(GameId(0), &mut r_scratch)?;
        assert_eq!(rr.record.game.header.id, GameId(0));

        Ok(())
    })
    .unwrap();
}

#[test]
fn driver_ingest_policies_compact_checkpointed_and_full_parity() {
    use pgnvault_driver::{DriverIngestConfig, SnapshotPolicy};

    let compact_db = PgnDatabase::from_bytes_with_config(
        G12_TRANSPOSITION_CORPUS,
        DriverIngestConfig::compact(),
    )
    .unwrap();
    let ckpt_db = PgnDatabase::from_bytes_with_config(
        G12_TRANSPOSITION_CORPUS,
        DriverIngestConfig::checkpointed(2),
    )
    .unwrap();
    let full_db = PgnDatabase::from_bytes_with_config(
        G12_TRANSPOSITION_CORPUS,
        DriverIngestConfig::full_snapshots(),
    )
    .unwrap();

    assert_eq!(compact_db.snapshot_policy(), SnapshotPolicy::Compact);
    assert_eq!(
        ckpt_db.snapshot_policy(),
        SnapshotPolicy::Checkpointed { every_plies: 2 }
    );
    assert_eq!(full_db.snapshot_policy(), SnapshotPolicy::FullSnapshots);

    assert_eq!(compact_db.anchor_count(), 0);
    assert!(ckpt_db.anchor_count() > 0);
    assert!(full_db.anchor_count() > ckpt_db.anchor_count());

    // Zero-stride clamp check
    let clamped_cfg = DriverIngestConfig::checkpointed(0);
    assert_eq!(
        clamped_cfg.snapshot_policy,
        SnapshotPolicy::Checkpointed { every_plies: 1 }
    );

    // Query & read parity across all three policies
    let q_all = Query::new(Expr::atom(RecordAtom::Metadata(MetadataAtom::Text {
        field: TextField::White,
        value: "Alpha".into(),
        mode: TextMatch::Exact,
    })));
    let mut counts = Vec::new();
    let mut anchors_g0_full = Vec::new();
    for db in [&compact_db, &ckpt_db, &full_db] {
        let cancel = Cancel::default();
        let (count, game_id) = db
            .read(&cancel, |s| {
                let c = s.query_count(&q_all)?;
                let mut scratch = ();
                let rr = s.read_record(GameId(0), &mut scratch)?;
                Ok::<_, chessdb::record::Error>((c, rr.record.game.header.id))
            })
            .unwrap();
        counts.push(count);
        assert_eq!(game_id, GameId(0));
    }
    assert_eq!(counts, vec![1, 1, 1]);

    // Checkpointed and FullSnapshots anchors match each other at every multiple of 2
    for ply in [1usize, 2, 3, 4, 5] {
        assert_eq!(compact_db.anchored_board96_after_ply(0, ply), None);
        let full_b = full_db.anchored_board96_after_ply(0, ply);
        assert!(full_b.is_some());
        anchors_g0_full.push(full_b.unwrap());
        if ply % 2 == 0 {
            assert_eq!(ckpt_db.anchored_board96_after_ply(0, ply), full_b);
        } else {
            assert_eq!(ckpt_db.anchored_board96_after_ply(0, ply), None);
        }
    }
    assert_eq!(anchors_g0_full.len(), 5);
}

#[test]
fn driver_exact_position_probe_parity_across_snapshot_policies() {
    use pgnvault_driver::{DriverIngestConfig, SnapshotPolicy};

    let compact_db = PgnDatabase::from_bytes_with_config(
        G12_TRANSPOSITION_CORPUS,
        DriverIngestConfig::compact(),
    )
    .unwrap();
    let ckpt_db = PgnDatabase::from_bytes_with_config(
        G12_TRANSPOSITION_CORPUS,
        DriverIngestConfig::checkpointed(2),
    )
    .unwrap();
    let full_db = PgnDatabase::from_bytes_with_config(
        G12_TRANSPOSITION_CORPUS,
        DriverIngestConfig::full_snapshots(),
    )
    .unwrap();

    assert_eq!(compact_db.snapshot_policy(), SnapshotPolicy::Compact);
    assert_eq!(
        ckpt_db.snapshot_policy(),
        SnapshotPolicy::Checkpointed { every_plies: 2 }
    );
    assert_eq!(full_db.snapshot_policy(), SnapshotPolicy::FullSnapshots);

    let target_board = transposition_target_board();
    let target = ExactPosition::from_board(&target_board);
    let win_main = Window::new(1, 20, 1, MoveNumbering::Fen, VariationScope::Mainline).unwrap();
    let q_exact = Query::new(Expr::atom(RecordAtom::Exists(
        PositionSearch::new(Expr::atom(BoardAtom::Exact(target)), win_main).unwrap(),
    )));

    // Also test a position that only exists inside a variation (not mainline)
    let mut var_board = Board::startpos();
    for (f, t) in [("d2", "d4"), ("g8", "f6"), ("c2", "c4"), ("g7", "g6")] {
        let mv = legal_move(&var_board, f, t, None);
        var_board.play(mv).unwrap();
    }
    let var_target = ExactPosition::from_board(&var_board);
    let q_var_main = Query::new(Expr::atom(RecordAtom::Exists(
        PositionSearch::new(Expr::atom(BoardAtom::Exact(var_target)), win_main).unwrap(),
    )));

    // Also test an unreachable position
    let mut unreach = Board::startpos();
    let m1 = legal_move(&unreach, "e2", "e4", None);
    unreach.play(m1).unwrap();
    let m2 = legal_move(&unreach, "e7", "e5", None);
    unreach.play(m2).unwrap();
    let m3 = legal_move(&unreach, "g1", "f3", None);
    unreach.play(m3).unwrap();
    let unreach_target = ExactPosition::from_board(&unreach);
    let q_unreach = Query::new(Expr::atom(RecordAtom::Exists(
        PositionSearch::new(Expr::atom(BoardAtom::Exact(unreach_target)), win_main).unwrap(),
    )));

    let mut exact_results = Vec::new();
    let mut var_results = Vec::new();
    let mut unreach_results = Vec::new();

    for db in [&compact_db, &ckpt_db, &full_db] {
        let cancel = Cancel::default();
        let (c_exact, ids_exact, c_var, c_unreach) = db
            .read(&cancel, |s| {
                let ce = s.query_count(&q_exact)?;
                let pe = s.page(
                    &q_exact,
                    &PageRequest::new(10).unwrap(),
                    Cancellation::default(),
                )?;
                let cv = s.query_count(&q_var_main)?;
                let cu = s.query_count(&q_unreach)?;
                Ok::<_, chessdb::record::Error>((ce, pe.ids, cv, cu))
            })
            .unwrap();
        exact_results.push((c_exact, ids_exact));
        var_results.push(c_var);
        unreach_results.push(c_unreach);
    }

    assert_eq!(exact_results[0], exact_results[1]);
    assert_eq!(exact_results[1], exact_results[2]);
    assert_eq!(exact_results[0], (2, vec![GameId(0), GameId(1)]));

    assert_eq!(var_results, vec![0, 0, 0]);
    assert_eq!(unreach_results, vec![0, 0, 0]);
}

#[test]
fn driver_in_memory_metadata_eco_index_and_q0_q3_parity() {
    use pgnvault_driver::{DriverIngestConfig, SnapshotPolicy};

    let compact_db = PgnDatabase::from_bytes_with_config(
        G12_TRANSPOSITION_CORPUS,
        DriverIngestConfig::compact(),
    )
    .unwrap();
    let ckpt_db = PgnDatabase::from_bytes_with_config(
        G12_TRANSPOSITION_CORPUS,
        DriverIngestConfig::checkpointed(2),
    )
    .unwrap();
    let full_db = PgnDatabase::from_bytes_with_config(
        G12_TRANSPOSITION_CORPUS,
        DriverIngestConfig::full_snapshots(),
    )
    .unwrap();

    // Verify in-memory index matches record metadata for White, Black, and ECO
    for db in [&compact_db, &ckpt_db, &full_db] {
        let idx = db.metadata_index();
        assert_eq!(idx.lookup_white_exact("Alpha"), &[0]);
        assert_eq!(idx.lookup_white_exact("Gamma"), &[1]);
        assert!(idx.lookup_white_exact("Missing").is_empty());

        let eco_keys: Vec<&str> = idx.eco_exact.keys().map(String::as_str).collect();
        for (eco, ids) in &idx.eco_exact {
            assert_eq!(idx.lookup_eco_exact(eco), ids.as_slice());
            for &gid in ids {
                let rr = db
                    .read(&Cancel::default(), |s| {
                        let mut scratch = ();
                        s.read_record(GameId(gid), &mut scratch)
                    })
                    .unwrap();
                assert_eq!(rr.record.game.header.id, GameId(gid));
            }
        }
        let _ = eco_keys;
    }

    // Q0–Q3 parity across Compact, Checkpointed, and FullSnapshots
    let target = ExactPosition::from_board(&transposition_target_board());
    let win_main = Window::new(1, 20, 1, MoveNumbering::Fen, VariationScope::Mainline).unwrap();
    let win_all = Window::new(1, 20, 1, MoveNumbering::Fen, VariationScope::AllVariations).unwrap();

    let mut var_board = Board::startpos();
    for (f, t) in [("d2", "d4"), ("g8", "f6"), ("c2", "c4"), ("g7", "g6")] {
        let mv = legal_move(&var_board, f, t, None);
        var_board.play(mv).unwrap();
    }
    let var_target = ExactPosition::from_board(&var_board);

    let q0 = Query::new(Expr::atom(RecordAtom::Metadata(MetadataAtom::Text {
        field: TextField::White,
        value: "Gamma".into(),
        mode: TextMatch::Exact,
    })));
    let q1 = Query::new(Expr::atom(RecordAtom::Exists(
        PositionSearch::new(Expr::atom(BoardAtom::Exact(target.clone())), win_main).unwrap(),
    )));
    let q2 = Query::new(Expr::atom(RecordAtom::Exists(
        PositionSearch::new(Expr::atom(BoardAtom::Exact(var_target)), win_all).unwrap(),
    )));
    let q3 = Query::new(
        Expr::atom(RecordAtom::Metadata(MetadataAtom::Text {
            field: TextField::White,
            value: "Alpha".into(),
            mode: TextMatch::Exact,
        }))
        .and(Expr::atom(RecordAtom::Exists(
            PositionSearch::new(Expr::atom(BoardAtom::Exact(target)), win_main).unwrap(),
        )))
        .and(Expr::atom(RecordAtom::Annotation(AnnPredicate::new(
            AnnScope::Any,
            AnnCriterion::Text {
                value: "Indian".into(),
                mode: TextMatch::Contains,
            },
        )))),
    )
    .with_annotation_inventory(Inventory::NativeSource);

    let mut snapshots = Vec::new();
    for db in [&compact_db, &ckpt_db, &full_db] {
        let cancel = Cancel::default();
        let res = db
            .read(&cancel, |s| {
                let req = PageRequest::new(10).unwrap();
                let c0 = s.query_count(&q0)?;
                let p0 = s.page(&q0, &req, Cancellation::default())?;
                let c1 = s.query_count(&q1)?;
                let p1 = s.page(&q1, &req, Cancellation::default())?;
                let c2 = s.query_count(&q2)?;
                let p2 = s.page(&q2, &req, Cancellation::default())?;
                let c3 = s.query_count(&q3)?;
                let p3 = s.page(&q3, &req, Cancellation::default())?;
                Ok::<_, chessdb::record::Error>((
                    (c0, p0.ids),
                    (c1, p1.ids),
                    (c2, p2.ids),
                    (c3, p3.ids),
                ))
            })
            .unwrap();
        snapshots.push(res);
    }

    assert_eq!(snapshots[0], snapshots[1]);
    assert_eq!(snapshots[1], snapshots[2]);
    assert_eq!(snapshots[0].0, (1, vec![GameId(1)]));
    assert_eq!(snapshots[0].1, (2, vec![GameId(0), GameId(1)]));
    assert_eq!(snapshots[0].2, (1, vec![GameId(0)]));
    assert_eq!(snapshots[0].3, (1, vec![GameId(0)]));
    assert_eq!(compact_db.snapshot_policy(), SnapshotPolicy::Compact);
}

#[test]
fn driver_durable_and_idempotent_batch_writer_mutations() {
    use chessdb::record::{Entity, Header};
    use chessdb::write::{DurableBatchWriter, IdempotentBatchWriter, Mutation, MutationKey};
    use pgnvault_driver::DriverIngestConfig;

    let fixture = TempPgnFixture::new("durable-idem", G12_TRANSPOSITION_CORPUS);
    let db = fixture.open(DriverIngestConfig::compact());
    let snap0 = db.snapshot();
    let cancel = Cancel::default();

    let base_header = db
        .read(&cancel, |s| {
            let mut scratch = ();
            let rr = s.read_record(GameId(0), &mut scratch)?;
            Ok::<_, chessdb::record::Error>(rr.record.game.header.clone())
        })
        .unwrap();
    let new_game = Game {
        header: Header {
            id: GameId(999),
            white: Entity {
                id: None,
                name: Some("Delta".into()),
            },
            black: Entity {
                id: None,
                name: Some("Epsilon".into()),
            },
            ..base_header
        },
        start: Start::Standard,
        line: Line {
            initial_comments: Vec::new(),
            moves: Vec::new(),
        },
    };

    let key = MutationKey([7u8; 16]);
    let batch = vec![Mutation::Insert(new_game.clone())];

    let r1 = db
        .commit_idempotent(snap0, key, batch.clone(), &cancel)
        .unwrap();
    assert_eq!(r1.inserted, vec![GameId(2)]);
    assert_eq!(r1.snapshot.generation, snap0.generation + 1);

    // Identical replay returns original receipt
    let r2 = db.commit_idempotent(snap0, key, batch, &cancel).unwrap();
    assert_eq!(r2, r1);

    // Reusing same key with different batch conflicts
    let conflict = db.commit_idempotent(snap0, key, vec![Mutation::Delete(GameId(0))], &cancel);
    assert!(conflict.is_err());

    // Stale expected snapshot is rejected atomically
    let stale = db.commit_batch(snap0, vec![Mutation::Delete(GameId(1))], &cancel);
    assert!(stale.is_err());

    // Deleting a missing game fails
    let bad_del = db.commit_batch(r1.snapshot, vec![Mutation::Delete(GameId(99))], &cancel);
    assert!(bad_del.is_err());

    // Delete GameId(1) ("Gamma") and verify tombstone filtering across read_record & Q0 queries
    let r3 = db
        .commit_batch(r1.snapshot, vec![Mutation::Delete(GameId(1))], &cancel)
        .unwrap();
    assert_eq!(r3.snapshot.generation, r1.snapshot.generation + 1);

    let q_gamma = Query::new(Expr::atom(RecordAtom::Metadata(MetadataAtom::Text {
        field: TextField::White,
        value: "Gamma".into(),
        mode: TextMatch::Exact,
    })));
    let (gamma_count, gamma_ids, read_err) = db
        .read(&cancel, |s| {
            let c = s.query_count(&q_gamma)?;
            let p = s.page(
                &q_gamma,
                &PageRequest::new(10).unwrap(),
                Cancellation::default(),
            )?;
            let mut scratch = ();
            let err = s.read_record(GameId(1), &mut scratch).unwrap_err();
            Ok::<_, chessdb::record::Error>((c, p.ids, err))
        })
        .unwrap();
    assert_eq!(gamma_count, 0);
    assert!(gamma_ids.is_empty());
    assert!(matches!(read_err, chessdb::record::Error::NotFound));
}

#[test]
fn driver_from_reader_returns_import_report_and_matches_from_bytes() {
    use pgnvault_driver::{DriverIngestConfig, SnapshotPolicy};
    use std::io::Cursor;

    let bytes_db = PgnDatabase::from_bytes_with_config(
        G12_TRANSPOSITION_CORPUS,
        DriverIngestConfig::checkpointed(2),
    )
    .unwrap();

    let (reader_db, report) = PgnDatabase::from_reader(
        Cursor::new(G12_TRANSPOSITION_CORPUS),
        DriverIngestConfig::checkpointed(2),
    )
    .unwrap();

    assert_eq!(report.committed, 2);
    assert_eq!(report.snapshot, reader_db.snapshot());
    assert_eq!(reader_db.len(), bytes_db.len());
    assert_eq!(
        reader_db.snapshot_policy(),
        SnapshotPolicy::Checkpointed { every_plies: 2 }
    );
    assert_eq!(reader_db.anchor_count(), bytes_db.anchor_count());
}

#[test]
fn driver_extended_metadata_index_and_q0_q3_parity() {
    use pgnvault_driver::{DriverIngestConfig, SnapshotPolicy};

    let pgn = concat!(
        "[Event \"Candidates 2026\"]\n[Site \"Berlin\"]\n[Date \"2026.04.01\"]\n[Round \"1\"]\n[White \"Alpha\"]\n[Black \"Beta\"]\n[WhiteElo \"2750\"]\n[BlackElo \"2680\"]\n[ECO \"E60\"]\n[Result \"1-0\"]\n\n1. d4 Nf6 2. c4 g6 1-0\n\n",
        "[Event \"Blitz Open\"]\n[Site \"Jerusalem\"]\n[Date \"2025.12.15\"]\n[Round \"2\"]\n[White \"Gamma\"]\n[Black \"Delta\"]\n[WhiteElo \"2410\"]\n[BlackElo \"2520\"]\n[ECO \"B90\"]\n[Result \"0-1\"]\n\n1. e4 c5 0-1\n",
    ).as_bytes();
    let indexed_pgn_db =
        PgnDatabase::from_bytes_with_config(pgn, DriverIngestConfig::compact()).unwrap();
    assert_eq!(indexed_pgn_db.len(), 2);
    let compact_db = PgnDatabase::from_bytes_with_config(
        G12_TRANSPOSITION_CORPUS,
        DriverIngestConfig::compact(),
    )
    .unwrap();
    let ckpt_db = PgnDatabase::from_bytes_with_config(
        G12_TRANSPOSITION_CORPUS,
        DriverIngestConfig::checkpointed(2),
    )
    .unwrap();
    let full_db = PgnDatabase::from_bytes_with_config(
        G12_TRANSPOSITION_CORPUS,
        DriverIngestConfig::full_snapshots(),
    )
    .unwrap();

    assert_eq!(compact_db.snapshot_policy(), SnapshotPolicy::Compact);
    assert_eq!(
        ckpt_db.snapshot_policy(),
        SnapshotPolicy::Checkpointed { every_plies: 2 }
    );
    assert_eq!(full_db.snapshot_policy(), SnapshotPolicy::FullSnapshots);

    assert_eq!(compact_db.anchor_count(), 0);
    assert!(ckpt_db.anchor_count() > 0);
    assert!(full_db.anchor_count() > ckpt_db.anchor_count());

    // Zero-stride clamp check
    let clamped_cfg = DriverIngestConfig::checkpointed(0);
    assert_eq!(
        clamped_cfg.snapshot_policy,
        SnapshotPolicy::Checkpointed { every_plies: 1 }
    );

    // Query & read parity across all three policies
    let q_all = Query::new(Expr::atom(RecordAtom::Metadata(MetadataAtom::Text {
        field: TextField::White,
        value: "Alpha".into(),
        mode: TextMatch::Exact,
    })));
    let mut counts = Vec::new();
    let mut anchors_g0_full = Vec::new();
    for db in [&compact_db, &ckpt_db, &full_db] {
        let cancel = Cancel::default();
        let (count, game_id) = db
            .read(&cancel, |s| {
                let c = s.query_count(&q_all)?;
                let mut scratch = ();
                let rr = s.read_record(GameId(0), &mut scratch)?;
                Ok::<_, chessdb::record::Error>((c, rr.record.game.header.id))
            })
            .unwrap();
        counts.push(count);
        assert_eq!(game_id, GameId(0));
    }
    assert_eq!(counts, vec![1, 1, 1]);

    // Checkpointed and FullSnapshots anchors match each other at every multiple of 2
    for ply in [1usize, 2, 3, 4, 5] {
        assert_eq!(compact_db.anchored_board96_after_ply(0, ply), None);
        let full_b = full_db.anchored_board96_after_ply(0, ply);
        assert!(full_b.is_some());
        anchors_g0_full.push(full_b.unwrap());
        if ply % 2 == 0 {
            assert_eq!(ckpt_db.anchored_board96_after_ply(0, ply), full_b);
        } else {
            assert_eq!(ckpt_db.anchored_board96_after_ply(0, ply), None);
        }
    }
    assert_eq!(anchors_g0_full.len(), 5);
}

#[test]
fn driver_expr_all_metadata_and_exact_position_pruning_parity() {
    use chessdb::metadata::{NumberField, PlayerSide, RatingKind};
    use chessdb::write::{DurableBatchWriter, Mutation};
    use pgnvault_driver::DriverIngestConfig;

    let pgn = concat!(
        "[Event \"Candidates 2026\"]\n[Site \"Berlin\"]\n[Date \"2026.04.01\"]\n[Round \"1\"]\n[White \"Alpha\"]\n[Black \"Beta\"]\n[WhiteElo \"2750\"]\n[BlackElo \"2680\"]\n[ECO \"E60\"]\n[Result \"1-0\"]\n\n1. d4 Nf6 2. c4 g6 3. Nc3 Bg7 1-0\n\n",
        "[Event \"Candidates 2026\"]\n[Site \"Berlin\"]\n[Date \"2026.04.02\"]\n[Round \"2\"]\n[White \"Alpha\"]\n[Black \"Gamma\"]\n[WhiteElo \"2750\"]\n[BlackElo \"2620\"]\n[ECO \"E60\"]\n[Result \"1/2-1/2\"]\n\n1. d4 Nf6 2. c4 g6 3. Nc3 Bg7 1/2-1/2\n\n",
        "[Event \"Blitz Open\"]\n[Site \"Jerusalem\"]\n[Date \"2025.12.15\"]\n[Round \"3\"]\n[White \"Gamma\"]\n[Black \"Delta\"]\n[WhiteElo \"2410\"]\n[BlackElo \"2520\"]\n[ECO \"B90\"]\n[Result \"0-1\"]\n\n1. e4 c5 0-1\n",
    );

    let f_compact = TempPgnFixture::new("expr-all-c", pgn.as_bytes());
    let f_ckpt = TempPgnFixture::new("expr-all-k", pgn.as_bytes());
    let f_full = TempPgnFixture::new("expr-all-f", pgn.as_bytes());
    let compact_db = f_compact.open(DriverIngestConfig::compact());
    let ckpt_db = f_ckpt.open(DriverIngestConfig::checkpointed(2));
    let full_db = f_full.open(DriverIngestConfig::full_snapshots());

    let mut target_board = Board::startpos();
    for (f, t) in [("d2", "d4"), ("g8", "f6"), ("c2", "c4"), ("g7", "g6")] {
        let mv = legal_move(&target_board, f, t, None);
        target_board.play(mv).unwrap();
    }
    let target = ExactPosition::from_board(&target_board);
    let win_main = Window::new(1, 20, 1, MoveNumbering::Fen, VariationScope::Mainline).unwrap();

    let expr_all = Expr::All(vec![
        Expr::atom(RecordAtom::Metadata(MetadataAtom::Text {
            field: TextField::White,
            value: "Alpha".into(),
            mode: TextMatch::Exact,
        })),
        Expr::atom(RecordAtom::Metadata(MetadataAtom::Text {
            field: TextField::Event,
            value: "Candidates 2026".into(),
            mode: TextMatch::Exact,
        })),
        Expr::atom(RecordAtom::Metadata(MetadataAtom::Number {
            field: NumberField::Year,
            min: Some(2026),
            max: Some(2026),
        })),
        Expr::atom(RecordAtom::Metadata(MetadataAtom::Rating {
            side: PlayerSide::White,
            kind: RatingKind::ELO,
            min: Some(2700),
            max: Some(2800),
        })),
        Expr::atom(RecordAtom::Exists(
            PositionSearch::new(Expr::atom(BoardAtom::Exact(target)), win_main).unwrap(),
        )),
    ]);
    let q_all = Query::new(expr_all);

    let mut results = Vec::new();
    for db in [&compact_db, &ckpt_db, &full_db] {
        let cancel = Cancel::default();
        let out = db
            .read(&cancel, |s| {
                let count = s.query_count(&q_all)?;
                let page = s.page(
                    &q_all,
                    &PageRequest::new(10).unwrap(),
                    Cancellation::default(),
                )?;
                Ok::<_, chessdb::record::Error>((count, page.ids))
            })
            .unwrap();
        results.push(out);
    }

    assert_eq!(results[0], (2, vec![GameId(0), GameId(1)]));
    assert_eq!(results[0], results[1]);
    assert_eq!(results[1], results[2]);

    // Tombstone GameId(1) and verify pruning still excludes it across all policies.
    let cancel = Cancel::default();
    for db in [&compact_db, &ckpt_db, &full_db] {
        let snap = db.snapshot();
        let _ = db
            .commit_batch(snap, vec![Mutation::Delete(GameId(1))], &cancel)
            .unwrap();
        let (count, ids) = db
            .read(&cancel, |s| {
                let c = s.query_count(&q_all)?;
                let p = s.page(
                    &q_all,
                    &PageRequest::new(10).unwrap(),
                    Cancellation::default(),
                )?;
                Ok::<_, chessdb::record::Error>((c, p.ids))
            })
            .unwrap();
        assert_eq!(count, 1);
        assert_eq!(ids, vec![GameId(0)]);
    }
}

#[test]
fn driver_expr_any_and_fallback_full_scan_parity_across_policies() {
    use chessdb::write::{DurableBatchWriter, Mutation};
    use pgnvault_driver::DriverIngestConfig;

    let pgn = concat!(
        "[Event \"Candidates 2026\"]\n[Site \"Berlin\"]\n[Date \"2026.04.01\"]\n[Round \"1\"]\n[White \"Alpha\"]\n[Black \"Beta\"]\n[WhiteElo \"2750\"]\n[BlackElo \"2680\"]\n[ECO \"E60\"]\n[Result \"1-0\"]\n\n1. d4 Nf6 2. c4 g6 3. Nc3 Bg7 1-0\n\n",
        "[Event \"Blitz Open\"]\n[Site \"Jerusalem\"]\n[Date \"2025.12.15\"]\n[Round \"2\"]\n[White \"Gamma\"]\n[Black \"Delta\"]\n[WhiteElo \"2410\"]\n[BlackElo \"2520\"]\n[ECO \"B90\"]\n[Result \"0-1\"]\n\n1. e4 c5 0-1\n\n",
        "[Event \"Rapid Cup\"]\n[Site \"Tel Aviv\"]\n[Date \"2024.08.10\"]\n[Round \"3\"]\n[White \"Epsilon\"]\n[Black \"Zeta\"]\n[WhiteElo \"2300\"]\n[BlackElo \"2310\"]\n[ECO \"C20\"]\n[Result \"1/2-1/2\"]\n\n1. e4 e5 1/2-1/2\n",
    );

    let f_compact = TempPgnFixture::new("expr-any-c", pgn.as_bytes());
    let f_ckpt = TempPgnFixture::new("expr-any-k", pgn.as_bytes());
    let f_full = TempPgnFixture::new("expr-any-f", pgn.as_bytes());
    let compact_db = f_compact.open(DriverIngestConfig::compact());
    let ckpt_db = f_ckpt.open(DriverIngestConfig::checkpointed(2));
    let full_db = f_full.open(DriverIngestConfig::full_snapshots());

    // Expr::Any falls back to full scan (not index-pruned) and must preserve exact parity.
    let q_any = Query::new(Expr::Any(vec![
        Expr::atom(RecordAtom::Metadata(MetadataAtom::Text {
            field: TextField::White,
            value: "Alpha".into(),
            mode: TextMatch::Exact,
        })),
        Expr::atom(RecordAtom::Metadata(MetadataAtom::Text {
            field: TextField::Eco,
            value: "B90".into(),
            mode: TextMatch::Exact,
        })),
    ]));

    // Non-exact text match also falls back to full scan.
    let q_contains = Query::new(Expr::atom(RecordAtom::Metadata(MetadataAtom::Text {
        field: TextField::Event,
        value: "Cup".into(),
        mode: TextMatch::Contains,
    })));

    let mut any_results = Vec::new();
    let mut contains_results = Vec::new();
    for db in [&compact_db, &ckpt_db, &full_db] {
        let cancel = Cancel::default();
        let (a_res, c_res) = db
            .read(&cancel, |s| {
                let req = PageRequest::new(10).unwrap();
                let ac = s.query_count(&q_any)?;
                let ap = s.page(&q_any, &req, Cancellation::default())?;
                let cc = s.query_count(&q_contains)?;
                let cp = s.page(&q_contains, &req, Cancellation::default())?;
                Ok::<_, chessdb::record::Error>(((ac, ap.ids), (cc, cp.ids)))
            })
            .unwrap();
        any_results.push(a_res);
        contains_results.push(c_res);
    }

    assert_eq!(any_results[0], (2, vec![GameId(0), GameId(1)]));
    assert_eq!(any_results[0], any_results[1]);
    assert_eq!(any_results[1], any_results[2]);

    assert_eq!(contains_results[0], (1, vec![GameId(2)]));
    assert_eq!(contains_results[0], contains_results[1]);
    assert_eq!(contains_results[1], contains_results[2]);

    // Tombstone GameId(0) and verify Expr::Any and Contains fallback exclude it identically.
    let cancel = Cancel::default();
    for db in [&compact_db, &ckpt_db, &full_db] {
        let snap = db.snapshot();
        let _ = db
            .commit_batch(snap, vec![Mutation::Delete(GameId(0))], &cancel)
            .unwrap();
        let (ac, ap_ids, cc, cp_ids) = db
            .read(&cancel, |s| {
                let req = PageRequest::new(10).unwrap();
                let ac = s.query_count(&q_any)?;
                let ap = s.page(&q_any, &req, Cancellation::default())?;
                let cc = s.query_count(&q_contains)?;
                let cp = s.page(&q_contains, &req, Cancellation::default())?;
                Ok::<_, chessdb::record::Error>((ac, ap.ids, cc, cp.ids))
            })
            .unwrap();
        assert_eq!((ac, ap_ids), (1, vec![GameId(1)]));
        assert_eq!((cc, cp_ids), (1, vec![GameId(2)]));
    }
}

#[test]
fn driver_source_immutability_and_snapshot_roundtrip_after_mutations_and_tombstones() {
    use chessdb::record::{Entity, Header};
    use chessdb::write::{DurableBatchWriter, Mutation};
    use pgnvault_driver::{DriverIngestConfig, SnapshotPolicy};
    use std::io::Cursor;

    let orig_bytes = G12_TRANSPOSITION_CORPUS.to_vec();
    let fixture = TempPgnFixture::new("src-immut", &orig_bytes);
    let db = fixture.open(DriverIngestConfig::checkpointed(2));
    let cancel = Cancel::default();
    let snap0 = db.snapshot();

    let base_header = db
        .read(&cancel, |s| {
            let mut scratch = ();
            let rr = s.read_record(GameId(0), &mut scratch)?;
            Ok::<_, chessdb::record::Error>(rr.record.game.header.clone())
        })
        .unwrap();

    let inserted_game = Game {
        header: Header {
            id: GameId(99),
            white: Entity {
                id: None,
                name: Some("InsertedWhite".into()),
            },
            black: Entity {
                id: None,
                name: Some("InsertedBlack".into()),
            },
            ..base_header
        },
        start: Start::Standard,
        line: Line {
            initial_comments: Vec::new(),
            moves: Vec::new(),
        },
    };

    let receipt = db
        .commit_batch(
            snap0,
            vec![Mutation::Insert(inserted_game), Mutation::Delete(GameId(0))],
            &cancel,
        )
        .unwrap();
    assert_eq!(receipt.inserted.len(), 1);
    assert_ne!(db.snapshot(), snap0);

    // Original backing PGN bytes remain untouched (zero PGN mutation constraint).
    assert_eq!(db.source_bytes(), orig_bytes.as_slice());

    // Live active records exclude tombstoned GameId(0) and include the inserted game.
    let (live_ids, deleted_read_err, inserted_white) = db
        .read(&cancel, |s| {
            let page = s.page(
                &Query::new(Expr::True),
                &PageRequest::new(100).unwrap(),
                Cancellation::default(),
            )?;
            let mut scratch = ();
            let del_err = s.read_record(GameId(0), &mut scratch).unwrap_err();
            let ins_id = receipt.inserted[0];
            let ins_rec = s.read_record(ins_id, &mut scratch)?;
            Ok::<_, chessdb::record::Error>((
                page.ids,
                del_err,
                ins_rec.record.game.header.white.name.clone(),
            ))
        })
        .unwrap();
    assert!(!live_ids.contains(&GameId(0)));
    assert!(live_ids.contains(&receipt.inserted[0]));
    assert!(matches!(deleted_read_err, chessdb::record::Error::NotFound));
    assert_eq!(inserted_white.as_deref(), Some("InsertedWhite"));

    // Re-ingest original bytes via from_reader and verify ImportReport & policy parity.
    let (reloaded, report) = PgnDatabase::from_reader(
        Cursor::new(db.source_bytes()),
        DriverIngestConfig::checkpointed(2),
    )
    .unwrap();
    assert_eq!(report.committed, 2);
    assert_eq!(reloaded.len(), 2);
    assert_eq!(
        reloaded.snapshot_policy(),
        SnapshotPolicy::Checkpointed { every_plies: 2 }
    );
    assert_eq!(reloaded.source_bytes(), orig_bytes.as_slice());
}

#[test]
fn driver_concurrent_commit_batch_conflict_and_idempotency() {
    use chessdb::record::{Entity, Header};
    use chessdb::write::{DurableBatchWriter, IdempotentBatchWriter, Mutation, MutationKey};
    use pgnvault_driver::DriverIngestConfig;
    use std::sync::{Arc, Barrier};
    use std::thread;

    let fixture = TempPgnFixture::new("concurrent-commit", G12_TRANSPOSITION_CORPUS);
    let db = Arc::new(fixture.open(DriverIngestConfig::checkpointed(2)));
    let snap0 = db.snapshot();

    let base_header = db
        .read(&Cancel::default(), |s| {
            let mut scratch = ();
            let rr = s.read_record(GameId(0), &mut scratch)?;
            Ok::<_, chessdb::record::Error>(rr.record.game.header.clone())
        })
        .unwrap();

    let make_insert = |label: &str| {
        Mutation::Insert(Game {
            header: Header {
                id: GameId(999),
                white: Entity {
                    id: None,
                    name: Some(label.into()),
                },
                ..base_header.clone()
            },
            start: Start::Standard,
            line: Line {
                initial_comments: Vec::new(),
                moves: Vec::new(),
            },
        })
    };

    // Concurrent commit_batch calls racing on the same snapshot: exactly 1 succeeds, 3 conflict.
    let workers = 4usize;
    let barrier = Arc::new(Barrier::new(workers));
    let mut handles = Vec::with_capacity(workers);
    for w in 0..workers {
        let db = Arc::clone(&db);
        let barrier = Arc::clone(&barrier);
        let mutation = make_insert(&format!("Worker-{w}"));
        handles.push(thread::spawn(move || {
            barrier.wait();
            db.commit_batch(snap0, vec![mutation], &Cancel::default())
        }));
    }

    let mut ok_count = 0usize;
    let mut conflict_count = 0usize;
    for h in handles {
        match h.join().unwrap() {
            Ok(receipt) => {
                ok_count += 1;
                assert_eq!(receipt.inserted, vec![GameId(2)]);
                assert_eq!(receipt.snapshot.generation, snap0.generation + 1);
            }
            Err(chessdb::record::Error::Conflict) => conflict_count += 1,
            Err(other) => panic!("unexpected commit_batch error: {other:?}"),
        }
    }
    assert_eq!(ok_count, 1);
    assert_eq!(conflict_count, workers - 1);
    assert_eq!(db.len(), 3);

    // Idempotent replay with identical key & mutations returns original receipt without re-inserting.
    let snap1 = db.snapshot();
    let key = MutationKey([42u8; 16]);
    let batch = vec![make_insert("IdempotentWhite")];
    let r1 = db
        .commit_idempotent(snap1, key, batch.clone(), &Cancel::default())
        .unwrap();
    assert_eq!(r1.inserted, vec![GameId(3)]);
    assert_eq!(db.len(), 4);

    let r2 = db
        .commit_idempotent(snap1, key, batch.clone(), &Cancel::default())
        .unwrap();
    assert_eq!(r2, r1);
    assert_eq!(db.len(), 4);

    // Reusing the same MutationKey with a different snapshot returns Error::Conflict.
    let conflict_err = db
        .commit_idempotent(snap0, key, batch, &Cancel::default())
        .unwrap_err();
    assert!(matches!(conflict_err, chessdb::record::Error::Conflict));
    assert_eq!(db.len(), 4);
}

#[test]
fn driver_snapshot_aware_export_passthrough_and_canonical_parity() {
    use chessdb::write::{DurableBatchWriter, Mutation};
    use pgnvault_core::writer::CanonicalWriterConfig;
    use pgnvault_driver::DriverIngestConfig;

    let orig = G12_TRANSPOSITION_CORPUS.to_vec();
    let fixture = TempPgnFixture::new("snap-export", &orig);
    let db = fixture.open(DriverIngestConfig::checkpointed(2));
    let snap0 = db.snapshot();

    let pass0 = db.export_passthrough_for_snapshot(snap0).unwrap();
    let canon0 = db
        .export_canonical_for_snapshot(snap0, CanonicalWriterConfig::default())
        .unwrap();
    assert!(!pass0.is_empty());
    assert!(!canon0.is_empty());
    assert_eq!(db.source_bytes(), orig.as_slice());

    // Tombstone GameId(0) and verify snapshot conflict + live export exclusion.
    let cancel = Cancel::default();
    let _ = db
        .commit_batch(snap0, vec![Mutation::Delete(GameId(0))], &cancel)
        .unwrap();
    assert!(matches!(
        db.export_passthrough_for_snapshot(snap0),
        Err(chessdb::record::Error::Conflict)
    ));

    let snap1 = db.snapshot();
    let pass1 = db.export_passthrough_for_snapshot(snap1).unwrap();
    let canon1 = db
        .export_canonical_for_snapshot(snap1, CanonicalWriterConfig::default())
        .unwrap();
    assert!(pass1.len() < pass0.len());
    assert!(canon1.len() < canon0.len());
    assert_eq!(db.source_bytes(), orig.as_slice());
}

#[test]
fn driver_mutation_replace_refreshes_metadata_index_and_q0_q3_parity() {
    use chessdb::metadata::{NumberField, PartialDate, PlayerSide, RatingKind};
    use chessdb::record::Entity;
    use chessdb::write::{DurableBatchWriter, Mutation};
    use pgnvault_driver::DriverIngestConfig;

    let pgn = concat!(
        "[Event \"Candidates 2026\"]\n[Site \"Berlin\"]\n[Date \"2026.04.01\"]\n[Round \"1\"]\n[White \"Alpha\"]\n[Black \"Beta\"]\n[WhiteElo \"2750\"]\n[BlackElo \"2680\"]\n[ECO \"E60\"]\n[Result \"1-0\"]\n\n1. d4 Nf6 2. c4 g6 3. Nc3 Bg7 1-0\n\n",
        "[Event \"Blitz Open\"]\n[Site \"Jerusalem\"]\n[Date \"2025.12.15\"]\n[Round \"2\"]\n[White \"Gamma\"]\n[Black \"Delta\"]\n[WhiteElo \"2410\"]\n[BlackElo \"2520\"]\n[ECO \"B90\"]\n[Result \"0-1\"]\n\n1. e4 c5 0-1\n",
    );

    let f_compact = TempPgnFixture::new("replace-meta-c", pgn.as_bytes());
    let f_ckpt = TempPgnFixture::new("replace-meta-k", pgn.as_bytes());
    let f_full = TempPgnFixture::new("replace-meta-f", pgn.as_bytes());
    let compact_db = f_compact.open(DriverIngestConfig::compact());
    let ckpt_db = f_ckpt.open(DriverIngestConfig::checkpointed(2));
    let full_db = f_full.open(DriverIngestConfig::full_snapshots());

    let cancel = Cancel::default();
    let req = PageRequest::new(10).unwrap();

    let q0_old_white = Query::new(Expr::atom(RecordAtom::Metadata(MetadataAtom::Text {
        field: TextField::White,
        value: "Alpha".into(),
        mode: TextMatch::Exact,
    })));
    let q0_new_white = Query::new(Expr::atom(RecordAtom::Metadata(MetadataAtom::Text {
        field: TextField::White,
        value: "Omega".into(),
        mode: TextMatch::Exact,
    })));
    let q3_new = Query::new(
        Expr::atom(RecordAtom::Metadata(MetadataAtom::Text {
            field: TextField::Event,
            value: "WCC 2026".into(),
            mode: TextMatch::Exact,
        }))
        .and(Expr::atom(RecordAtom::Metadata(MetadataAtom::Number {
            field: NumberField::Year,
            min: Some(2026),
            max: Some(2026),
        })))
        .and(Expr::atom(RecordAtom::Metadata(MetadataAtom::Rating {
            side: PlayerSide::White,
            kind: RatingKind::ELO,
            min: Some(2800),
            max: None,
        }))),
    );

    let mut results = Vec::new();
    for db in [&compact_db, &ckpt_db, &full_db] {
        let base_game = db
            .read(&cancel, |s| {
                let mut scratch = ();
                let rr = s.read_record(GameId(0), &mut scratch)?;
                Ok::<_, chessdb::record::Error>(rr.record.game.clone())
            })
            .unwrap();

        let mut updated_header = base_game.header.clone();
        updated_header.white = Entity {
            id: None,
            name: Some("Omega".into()),
        };
        updated_header.event = Entity {
            id: None,
            name: Some("WCC 2026".into()),
        };
        updated_header.date = PartialDate {
            year: 2026,
            month: Some(4),
            day: Some(1),
        };
        updated_header.white_elo = Fact::Value(2820);

        let snap = db.snapshot();
        let _ = db
            .commit_batch(
                snap,
                vec![Mutation::Replace(Game {
                    header: updated_header,
                    start: base_game.start.clone(),
                    line: base_game.line.clone(),
                })],
                &cancel,
            )
            .unwrap();

        let idx = db.metadata_index();
        assert!(idx.lookup_white_exact("Alpha").is_empty());
        assert_eq!(idx.lookup_white_exact("Omega"), &[0]);
        assert_eq!(idx.lookup_event_exact("WCC 2026"), &[0]);
        assert_eq!(idx.lookup_year_range(2026, 2026), vec![0]);
        assert_eq!(idx.lookup_white_elo_range(2800, 2900), vec![0]);

        let out = db
            .read(&cancel, |s| {
                let c_old = s.query_count(&q0_old_white)?;
                let p_old = s.page(&q0_old_white, &req, Cancellation::default())?;
                let c_new = s.query_count(&q0_new_white)?;
                let p_new = s.page(&q0_new_white, &req, Cancellation::default())?;
                let c_q3 = s.query_count(&q3_new)?;
                let p_q3 = s.page(&q3_new, &req, Cancellation::default())?;
                Ok::<_, chessdb::record::Error>((
                    (c_old, p_old.ids),
                    (c_new, p_new.ids),
                    (c_q3, p_q3.ids),
                ))
            })
            .unwrap();
        results.push(out);
    }

    let expected = ((0, Vec::new()), (1, vec![GameId(0)]), (1, vec![GameId(0)]));
    assert_eq!(results[0], expected);
    assert_eq!(results[0], results[1]);
    assert_eq!(results[1], results[2]);
}

#[test]
fn driver_mutation_replace_record_updates_attributes_and_preserves_query_parity() {
    use chessdb::metadata::{NumberField, PlayerSide, RatingKind};
    use chessdb::query::Eligibility;
    use chessdb::record::Entity;
    use chessdb::record::records::RecordKind;
    use chessdb::write::{DurableBatchWriter, Mutation};
    use pgnvault_driver::DriverIngestConfig;

    let pgn = concat!(
        "[Event \"Candidates 2026\"]\n[Site \"Berlin\"]\n[Date \"2026.04.01\"]\n[Round \"1\"]\n[White \"Alpha\"]\n[Black \"Beta\"]\n[WhiteElo \"2750\"]\n[BlackElo \"2680\"]\n[ECO \"E60\"]\n[Result \"1-0\"]\n\n1. d4 Nf6 2. c4 g6 3. Nc3 Bg7 1-0\n\n",
        "[Event \"Blitz Open\"]\n[Site \"Jerusalem\"]\n[Date \"2025.12.15\"]\n[Round \"2\"]\n[White \"Gamma\"]\n[Black \"Delta\"]\n[WhiteElo \"2410\"]\n[BlackElo \"2520\"]\n[ECO \"B90\"]\n[Result \"0-1\"]\n\n1. e4 c5 0-1\n",
    );

    let f_compact = TempPgnFixture::new("replace-rec-c", pgn.as_bytes());
    let f_ckpt = TempPgnFixture::new("replace-rec-k", pgn.as_bytes());
    let f_full = TempPgnFixture::new("replace-rec-f", pgn.as_bytes());
    let compact_db = f_compact.open(DriverIngestConfig::compact());
    let ckpt_db = f_ckpt.open(DriverIngestConfig::checkpointed(2));
    let full_db = f_full.open(DriverIngestConfig::full_snapshots());

    let cancel = Cancel::default();
    let req = PageRequest::new(10).unwrap();

    let q_games_only = Query::new(Expr::atom(RecordAtom::Metadata(MetadataAtom::Text {
        field: TextField::White,
        value: "Sigma".into(),
        mode: TextMatch::Exact,
    })))
    .with_eligibility(Eligibility::Games);

    let q_analysis = Query::new(
        Expr::atom(RecordAtom::Metadata(MetadataAtom::Text {
            field: TextField::Event,
            value: "Engine Lab".into(),
            mode: TextMatch::Exact,
        }))
        .and(Expr::atom(RecordAtom::Metadata(MetadataAtom::Number {
            field: NumberField::Year,
            min: Some(2026),
            max: Some(2026),
        })))
        .and(Expr::atom(RecordAtom::Metadata(MetadataAtom::Rating {
            side: PlayerSide::White,
            kind: RatingKind::ELO,
            min: Some(2850),
            max: None,
        }))),
    )
    .with_eligibility(Eligibility::GamesAndAnalysis);

    let mut results = Vec::new();
    for db in [&compact_db, &ckpt_db, &full_db] {
        let mut rec = db
            .read(&cancel, |s| {
                let mut scratch = ();
                let rr = s.read_record(GameId(0), &mut scratch)?;
                Ok::<_, chessdb::record::Error>(rr.record)
            })
            .unwrap();

        rec.game.header.white = Entity {
            id: None,
            name: Some("Sigma".into()),
        };
        rec.game.header.event = Entity {
            id: None,
            name: Some("Engine Lab".into()),
        };
        rec.game.header.white_elo = chessdb::metadata::Fact::Value(2900);
        rec.attributes.kind = RecordKind::Analysis;

        let snap = db.snapshot();
        let _ = db
            .commit_batch(snap, vec![Mutation::ReplaceRecord(rec)], &cancel)
            .unwrap();

        let out = db
            .read(&cancel, |s| {
                let attr_kind = {
                    let mut scratch = ();
                    s.read_record(GameId(0), &mut scratch)?
                        .record
                        .attributes
                        .kind
                };
                let c_games = s.query_count(&q_games_only)?;
                let p_games = s.page(&q_games_only, &req, Cancellation::default())?;
                let c_analysis = s.query_count(&q_analysis)?;
                let p_analysis = s.page(&q_analysis, &req, Cancellation::default())?;
                Ok::<_, chessdb::record::Error>((
                    attr_kind,
                    (c_games, p_games.ids),
                    (c_analysis, p_analysis.ids),
                ))
            })
            .unwrap();
        results.push(out);
    }

    let expected = (RecordKind::Analysis, (0, Vec::new()), (1, vec![GameId(0)]));
    assert_eq!(results[0], expected);
    assert_eq!(results[0], results[1]);
    assert_eq!(results[1], results[2]);
}

#[test]
fn driver_mutation_delete_after_replace_record_excludes_games_and_analysis() {
    use chessdb::query::Eligibility;
    use chessdb::record::Entity;
    use chessdb::record::records::RecordKind;
    use chessdb::write::{DurableBatchWriter, Mutation};
    use pgnvault_driver::DriverIngestConfig;

    let pgn = concat!(
        "[Event \"Candidates 2026\"]\n[Site \"Berlin\"]\n[Date \"2026.04.01\"]\n[Round \"1\"]\n[White \"Alpha\"]\n[Black \"Beta\"]\n[WhiteElo \"2750\"]\n[BlackElo \"2680\"]\n[ECO \"E60\"]\n[Result \"1-0\"]\n\n1. d4 Nf6 2. c4 g6 3. Nc3 Bg7 1-0\n\n",
        "[Event \"Blitz Open\"]\n[Site \"Jerusalem\"]\n[Date \"2025.12.15\"]\n[Round \"2\"]\n[White \"Gamma\"]\n[Black \"Delta\"]\n[WhiteElo \"2410\"]\n[BlackElo \"2520\"]\n[ECO \"B90\"]\n[Result \"0-1\"]\n\n1. e4 c5 0-1\n",
    );

    let f_compact = TempPgnFixture::new("del-after-rep-c", pgn.as_bytes());
    let f_ckpt = TempPgnFixture::new("del-after-rep-k", pgn.as_bytes());
    let f_full = TempPgnFixture::new("del-after-rep-f", pgn.as_bytes());
    let compact_db = f_compact.open(DriverIngestConfig::compact());
    let ckpt_db = f_ckpt.open(DriverIngestConfig::checkpointed(2));
    let full_db = f_full.open(DriverIngestConfig::full_snapshots());

    let cancel = Cancel::default();
    let req = PageRequest::new(10).unwrap();

    let q_analysis = Query::new(Expr::atom(RecordAtom::Metadata(MetadataAtom::Text {
        field: TextField::White,
        value: "Sigma".into(),
        mode: TextMatch::Exact,
    })))
    .with_eligibility(Eligibility::GamesAndAnalysis);

    let mut results = Vec::new();
    for db in [&compact_db, &ckpt_db, &full_db] {
        let mut rec = db
            .read(&cancel, |s| {
                let mut scratch = ();
                let rr = s.read_record(GameId(0), &mut scratch)?;
                Ok::<_, chessdb::record::Error>(rr.record)
            })
            .unwrap();

        rec.game.header.white = Entity {
            id: None,
            name: Some("Sigma".into()),
        };
        rec.attributes.kind = RecordKind::Analysis;

        let snap1 = db.snapshot();
        let _ = db
            .commit_batch(snap1, vec![Mutation::ReplaceRecord(rec)], &cancel)
            .unwrap();

        let (c_before, ids_before) = db
            .read(&cancel, |s| {
                let c = s.query_count(&q_analysis)?;
                let p = s.page(&q_analysis, &req, Cancellation::default())?;
                Ok::<_, chessdb::record::Error>((c, p.ids))
            })
            .unwrap();
        assert_eq!((c_before, ids_before), (1, vec![GameId(0)]));

        let snap2 = db.snapshot();
        let _ = db
            .commit_batch(snap2, vec![Mutation::Delete(GameId(0))], &cancel)
            .unwrap();

        let out = db
            .read(&cancel, |s| {
                let mut scratch = ();
                let del_err = s.read_record(GameId(0), &mut scratch).unwrap_err();
                let c_after = s.query_count(&q_analysis)?;
                let p_after = s.page(&q_analysis, &req, Cancellation::default())?;
                Ok::<_, chessdb::record::Error>((
                    matches!(del_err, chessdb::record::Error::NotFound),
                    c_after,
                    p_after.ids,
                ))
            })
            .unwrap();
        results.push(out);
    }

    let expected = (true, 0, Vec::new());
    assert_eq!(results[0], expected);
    assert_eq!(results[0], results[1]);
    assert_eq!(results[1], results[2]);
}

#[test]
fn driver_commit_idempotent_replay_after_replace_record_and_delete() {
    use chessdb::query::Eligibility;
    use chessdb::record::Entity;
    use chessdb::record::records::RecordKind;
    use chessdb::write::{IdempotentBatchWriter, Mutation, MutationKey};
    use pgnvault_driver::DriverIngestConfig;

    let pgn = concat!(
        "[Event \"Candidates 2026\"]\n[Site \"Berlin\"]\n[Date \"2026.04.01\"]\n[Round \"1\"]\n[White \"Alpha\"]\n[Black \"Beta\"]\n[WhiteElo \"2750\"]\n[BlackElo \"2680\"]\n[ECO \"E60\"]\n[Result \"1-0\"]\n\n1. d4 Nf6 2. c4 g6 3. Nc3 Bg7 1-0\n\n",
        "[Event \"Blitz Open\"]\n[Site \"Jerusalem\"]\n[Date \"2025.12.15\"]\n[Round \"2\"]\n[White \"Gamma\"]\n[Black \"Delta\"]\n[WhiteElo \"2410\"]\n[BlackElo \"2520\"]\n[ECO \"B90\"]\n[Result \"0-1\"]\n\n1. e4 c5 0-1\n",
    );

    let f_compact = TempPgnFixture::new("idem-rep-del-c", pgn.as_bytes());
    let f_ckpt = TempPgnFixture::new("idem-rep-del-k", pgn.as_bytes());
    let f_full = TempPgnFixture::new("idem-rep-del-f", pgn.as_bytes());
    let compact_db = f_compact.open(DriverIngestConfig::compact());
    let ckpt_db = f_ckpt.open(DriverIngestConfig::checkpointed(2));
    let full_db = f_full.open(DriverIngestConfig::full_snapshots());

    let cancel = Cancel::default();
    let req = PageRequest::new(10).unwrap();
    let q_analysis = Query::new(Expr::atom(RecordAtom::Metadata(MetadataAtom::Text {
        field: TextField::White,
        value: "Sigma".into(),
        mode: TextMatch::Exact,
    })))
    .with_eligibility(Eligibility::GamesAndAnalysis);

    let mut results = Vec::new();
    for db in [&compact_db, &ckpt_db, &full_db] {
        let mut rec = db
            .read(&cancel, |s| {
                let mut scratch = ();
                let rr = s.read_record(GameId(0), &mut scratch)?;
                Ok::<_, chessdb::record::Error>(rr.record)
            })
            .unwrap();
        rec.game.header.white = Entity {
            id: None,
            name: Some("Sigma".into()),
        };
        rec.attributes.kind = RecordKind::Analysis;

        let snap0 = db.snapshot();
        let replace_key = MutationKey([11u8; 16]);
        let replace_batch = vec![Mutation::ReplaceRecord(rec)];

        let r1 = db
            .commit_idempotent(snap0, replace_key, replace_batch.clone(), &cancel)
            .unwrap();
        let r2 = db
            .commit_idempotent(snap0, replace_key, replace_batch, &cancel)
            .unwrap();
        assert_eq!(r2, r1);

        let snap1 = db.snapshot();
        let delete_key = MutationKey([22u8; 16]);
        let delete_batch = vec![Mutation::Delete(GameId(0))];

        let d1 = db
            .commit_idempotent(snap1, delete_key, delete_batch.clone(), &cancel)
            .unwrap();
        let d2 = db
            .commit_idempotent(snap1, delete_key, delete_batch, &cancel)
            .unwrap();
        assert_eq!(d2, d1);

        let out = db
            .read(&cancel, |s| {
                let mut scratch = ();
                let del_err = s.read_record(GameId(0), &mut scratch).unwrap_err();
                let c_after = s.query_count(&q_analysis)?;
                let p_after = s.page(&q_analysis, &req, Cancellation::default())?;
                Ok::<_, chessdb::record::Error>((
                    matches!(del_err, chessdb::record::Error::NotFound),
                    c_after,
                    p_after.ids,
                ))
            })
            .unwrap();
        results.push((r1.snapshot.generation, d1.snapshot.generation, out));
    }

    assert_eq!(results[0], results[1]);
    assert_eq!(results[1], results[2]);
    assert_eq!(results[0].2, (true, 0, Vec::new()));
}

#[test]
fn driver_mutation_insert_interaction_with_snapshot_exports() {
    use chessdb::record::{Entity, Header};
    use chessdb::write::{DurableBatchWriter, Mutation};
    use pgnvault_core::writer::CanonicalWriterConfig;
    use pgnvault_driver::DriverIngestConfig;

    let orig = G12_TRANSPOSITION_CORPUS.to_vec();
    let fixture = TempPgnFixture::new("insert-export", &orig);
    let db = fixture.open(DriverIngestConfig::checkpointed(2));
    let snap0 = db.snapshot();
    let pass0 = db.export_passthrough_for_snapshot(snap0).unwrap();
    let canon0 = db
        .export_canonical_for_snapshot(snap0, CanonicalWriterConfig::default())
        .unwrap();

    let base_header = db
        .read(&Cancel::default(), |s| {
            let mut scratch = ();
            let rr = s.read_record(GameId(0), &mut scratch)?;
            Ok::<_, chessdb::record::Error>(rr.record.game.header.clone())
        })
        .unwrap();

    let inserted_game = Game {
        header: Header {
            id: GameId(777),
            white: Entity {
                id: None,
                name: Some("InsertedExportWhite".into()),
            },
            black: Entity {
                id: None,
                name: Some("InsertedExportBlack".into()),
            },
            ..base_header
        },
        start: Start::Standard,
        line: Line {
            initial_comments: Vec::new(),
            moves: Vec::new(),
        },
    };

    let receipt = db
        .commit_batch(
            snap0,
            vec![Mutation::Insert(inserted_game)],
            &Cancel::default(),
        )
        .unwrap();
    assert_eq!(receipt.inserted, vec![GameId(2)]);
    assert_eq!(db.len(), 3);

    // Stale snapshot export still conflicts.
    assert!(matches!(
        db.export_passthrough_for_snapshot(snap0),
        Err(chessdb::record::Error::Conflict)
    ));

    let snap1 = db.snapshot();
    let pass1 = db.export_passthrough_for_snapshot(snap1).unwrap();
    let canon1 = db
        .export_canonical_for_snapshot(snap1, CanonicalWriterConfig::default())
        .unwrap();
    assert!(pass1.len() > pass0.len());
    assert!(String::from_utf8_lossy(&pass1).contains("InsertedExportWhite"));
    assert!(canon1.len() > canon0.len());
    assert!(String::from_utf8_lossy(&canon1).contains("InsertedExportWhite"));
    assert_eq!(db.source_bytes(), orig.as_slice());
}

#[test]
fn query_projection_does_not_change_public_board96_or_full_hash() {
    use pgnvault_driver::DriverIngestConfig;

    let db = PgnDatabase::from_bytes_with_config(
        G12_TRANSPOSITION_CORPUS,
        DriverIngestConfig::full_snapshots(),
    )
    .unwrap();
    let before: Vec<_> = (1..=5)
        .map(|p| db.anchored_board96_after_ply(0, p).unwrap())
        .collect();
    let target = ExactPosition::from_board(&transposition_target_board());
    let window = Window::new(1, 20, 1, MoveNumbering::Fen, VariationScope::AllVariations).unwrap();
    let q = Query::new(Expr::atom(RecordAtom::Exists(
        PositionSearch::new(Expr::atom(BoardAtom::Exact(target.clone())), window).unwrap(),
    )));
    db.read(&Cancel::default(), |s| {
        assert!(s.query_count(&q)? > 0);
        assert!(s.opening_count(&Query::new(Expr::True), &target)? > 0);
        let rec = s.read_record(GameId(0), &mut ())?;
        assert_eq!(rec.record.game.header.id, GameId(0));
        let stop = || true;
        assert!(
            s.page(
                &q,
                &PageRequest::new(10).unwrap(),
                Cancellation(Some(&stop))
            )
            .is_err()
        );
        Ok(())
    })
    .unwrap();
    for (i, bytes) in before.iter().enumerate() {
        assert_eq!(db.anchored_board96_after_ply(0, i + 1), Some(*bytes));
        let board = Board::from_board96(bytes).unwrap();
        assert_eq!(board.zobrist(), board.zobrist_full());
    }
}
