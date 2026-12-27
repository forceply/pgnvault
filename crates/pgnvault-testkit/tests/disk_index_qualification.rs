#![forbid(unsafe_code)]

use std::fs;
use std::path::PathBuf;

use chessdb::GameId;
use chessdb::MoveNumbering;
use chessdb::annotation::{
    Criterion as AnnCriterion, Kind as AnnKind, Predicate as AnnPred, Scope as AnnScope,
};
use chessdb::metadata::{NumberField, PlayerSide, RatingKind, Score, TextField};
use chessdb::query::{
    BoardAtom, Cancellation, Eligibility, ExactPosition, Expr, MetadataAtom, PageRequest,
    PositionSearch, Query, QueryPages, QueryWitnesses, RecordAtom, VariationScope, Window,
};
use chessdb::read::{
    Database, OpeningCount, OpeningPreparationLimits, OpeningRows as OpeningRowsTrait,
    OpeningStatistics as OpeningStatisticsTrait, PreparedOpeningExplorer, RecordBrowse, RecordRead,
    SearchCount,
};
use chessdb::record::{Cancel, Start};
use chessdb::text::TextMatch;
use gigachess::Board;
use gigachess::san::san_to_move;
use pgnvault_core::ReplayConfig;
use pgnvault_driver::{
    DiskIndexConfig, DiskIndexError, DiskIndexedPgnDatabase, DriverIngestConfig, PgnDatabase,
    build_disk_index, default_sidecar_path,
};

fn temp_dir(name: &str) -> PathBuf {
    let p = std::env::temp_dir().join(format!(
        "pgnvault-030-diskidx-{name}-{}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&p);
    fs::create_dir_all(&p).unwrap();
    p
}

fn build_fixture_pgn(n: usize) -> Vec<u8> {
    let mut out = Vec::with_capacity(n * 300);
    let openings = [
        (
            "C65",
            "1. e4 e5 2. Nf3 Nc6 3. Bb5 Nf6 4. O-O Nxe4 5. d4 Nd6 6. Bxc6 dxc6 7. dxe5 Nf5 8. Qxd8+ Kxd8 9. Nc3 Ke8 10. h3 h5 11. Bf4 Be7 12. Rad1 Be6 13. Ng5 Rh6 14. Nxe6 Rxe6",
        ),
        (
            "B90",
            "1. e4 c5 2. Nf3 d6 3. d4 cxd4 4. Nxd4 Nf6 5. Nc3 a6 6. Be3 e5 7. Nb3 Be6 8. f3 Be7 9. Qd2 O-O 10. O-O-O Nbd7 11. g4 b5 12. g5 b4 13. Ne2 Ne8",
        ),
        (
            "D37",
            "1. d4 d5 2. c4 e6 3. Nc3 Nf6 4. Nf3 Be7 5. Bf4 O-O 6. e3 c5 7. dxc5 Bxc5 8. Qc2 Nc6 9. a3 Qa5 10. Rd1 Be7 11. Be2 dxc4 12. O-O",
        ),
        (
            "A04",
            "1. Nf3 c5 2. g3 Nc6 3. Bg2 g6 4. O-O Bg7 5. d3 Nf6 6. e4 d6 7. Nc3 O-O 8. h3 Rb8 9. Be3 b5 10. Qd2 b4 11. Ne2",
        ),
    ];
    let results = ["1-0", "0-1", "1/2-1/2", "*"];
    for i in 0..n {
        let (eco, moves) = openings[i % openings.len()];
        let res = results[i % results.len()];
        let year = 2015 + (i % 12);
        let we = 2100 + ((i * 37) % 750);
        let be = 2050 + ((i * 53) % 750);
        let ann = if i % 5 == 0 {
            " {sharp tactical line} $14 $300"
        } else {
            ""
        };
        let s = format!(
            "[Event \"DiskQual_{ev}\"]\n[Site \"Jerusalem\"]\n[Date \"{year}.06.15\"]\n[Round \"{r}\"]\n[White \"PlayerW_{w}\"]\n[Black \"PlayerB_{b}\"]\n[WhiteElo \"{we}\"]\n[BlackElo \"{be}\"]\n[ECO \"{eco}\"]\n[Result \"{res}\"]\n\n{moves}{ann} {res}\n\n",
            ev = i % 7,
            r = (i % 9) + 1,
            w = i % 19,
            b = (i * 3) % 19,
        );
        out.extend_from_slice(s.as_bytes());
    }
    // Add one Chess960 / custom FEN game to verify custom-start parity
    out.extend_from_slice(
        b"[Event \"DiskQual_C960\"]\n[Site \"Jerusalem\"]\n[Date \"2026.12.27\"]\n[Round \"1\"]\n[White \"Fischer\"]\n[Black \"Spassky\"]\n[WhiteElo \"2785\"]\n[BlackElo \"2660\"]\n[SetUp \"1\"]\n[FEN \"4k3/8/8/8/8/8/4P3/4K3 w - - 0 1\"]\n[Result \"1-0\"]\n\n1. e4 Kf7 2. e5 Ke6 1-0\n\n",
    );
    out
}

fn board_after(sans: &[&str]) -> Board {
    let mut b = Board::startpos();
    for s in sans {
        let mv = san_to_move(&b, s).unwrap();
        b.play(mv).unwrap();
    }
    b
}

#[test]
fn disk_index_exact_parity_with_authoritative_pgn_database_and_multi_run_merge() {
    let dir = temp_dir("parity");
    let pgn_path = dir.join("corpus.pgn");
    let pgn_bytes = build_fixture_pgn(400);
    fs::write(&pgn_path, &pgn_bytes).unwrap();

    // Authoritative in-memory PgnDatabase baseline
    let mem_db =
        PgnDatabase::from_bytes_with_config(pgn_bytes.clone(), DriverIngestConfig::compact())
            .unwrap();

    // Test both depth-capped (24 plies) + tiny chunk limit (forcing external k-way merge) AND full mainline (0)
    for (label, mut cfg) in [
        (
            "capped_kway",
            DiskIndexConfig {
                max_position_plies: 16,
                hot_tree_threshold: 16,
                chunk_postings_limit: 1_200, // forces multiple compressed run spills & k-way merge
                ..DiskIndexConfig::default()
            },
        ),
        (
            "full_mainline",
            DiskIndexConfig {
                max_position_plies: 0,
                hot_tree_threshold: 16,
                chunk_postings_limit: 2_500,
                ..DiskIndexConfig::full_mainline()
            },
        ),
    ] {
        cfg.replay_config = ReplayConfig::compact();
        let sidecar = dir.join(format!("{label}.pvidx"));
        let cancel = Cancel::default();
        let stats = build_disk_index(&pgn_path, &sidecar, &cfg, &cancel).unwrap();
        assert_eq!(stats.records, 401, "{label}");
        assert!(stats.total_postings > 4000, "{label}");
        assert!(stats.hot_tree_entries > 0, "{label}");

        let disk_db =
            DiskIndexedPgnDatabase::open(&pgn_path, &sidecar, cfg.replay_config.clone(), &cancel)
                .unwrap();
        assert_eq!(disk_db.len(), mem_db.len() as u64);

        // Verify hot opening tree lookup directly for e4 position
        let e4_pos = ExactPosition::from_board(&board_after(&["e4"]));
        let hot = disk_db
            .lookup_hot_tree(&e4_pos)
            .unwrap()
            .expect("e4 should be hot");
        assert!(hot.iter().any(|r| r.move_word == 0xFFFF && r.games == 200));

        // Build diverse ChessDB queries: metadata, exact opening, deep ply (>16!), combined, annotations, custom FEN
        let deep_berlin = ExactPosition::from_board(&board_after(&[
            "e4", "e5", "Nf3", "Nc6", "Bb5", "Nf6", "O-O", "Nxe4", "d4", "Nd6", "Bxc6", "dxc6",
            "dxe5", "Nf5", "Qxd8+", "Kxd8", "Nc3", "Ke8", "h3", "h5",
        ]));
        let custom_pos = ExactPosition::from_board(
            &Start::Fen {
                fen: "4k3/8/8/8/4P3/8/8/4K3 b - - 0 1".into(),
                chess960: false,
            }
            .board()
            .unwrap(),
        );
        let queries = vec![
            ("all", Query::new(Expr::True)),
            (
                "white_exact_folded",
                Query::new(Expr::atom(RecordAtom::Metadata(MetadataAtom::Text {
                    field: TextField::White,
                    mode: TextMatch::Exact,
                    value: "playerw_3".into(),
                }))),
            ),
            (
                "sorted_date_desc",
                Query::new(Expr::atom(RecordAtom::Metadata(MetadataAtom::Text {
                    field: TextField::Eco,
                    mode: TextMatch::Exact,
                    value: "C65".into(),
                })))
                .with_sort(chessdb::query::Sort::DateDescending),
            ),
            (
                "sorted_white_elo_desc",
                Query::new(Expr::atom(RecordAtom::Metadata(MetadataAtom::Number {
                    field: NumberField::Year,
                    min: Some(2019),
                    max: Some(2024),
                })))
                .with_sort(chessdb::query::Sort::WhiteEloDescending),
            ),
            (
                "eco_and_elo_and_year",
                Query::new(Expr::All(vec![
                    Expr::atom(RecordAtom::Metadata(MetadataAtom::Text {
                        field: TextField::Eco,
                        mode: TextMatch::Exact,
                        value: "C65".into(),
                    })),
                    Expr::atom(RecordAtom::Metadata(MetadataAtom::Rating {
                        side: PlayerSide::White,
                        kind: RatingKind::ELO,
                        min: Some(2400),
                        max: Some(2800),
                    })),
                    Expr::atom(RecordAtom::Metadata(MetadataAtom::Number {
                        field: NumberField::Year,
                        min: Some(2019),
                        max: Some(2025),
                    })),
                ])),
            ),
            (
                "pos_e4_and_score",
                Query::new(Expr::All(vec![
                    Expr::atom(RecordAtom::Exists(
                        PositionSearch::new(
                            Expr::atom(BoardAtom::Exact(e4_pos.clone())),
                            Window::new(1, 5, 1, MoveNumbering::Fen, VariationScope::Mainline)
                                .unwrap(),
                        )
                        .unwrap(),
                    )),
                    Expr::atom(RecordAtom::Metadata(MetadataAtom::Score(Score::WhiteWin))),
                ])),
            ),
            (
                "pos_deep_ply20_beyond_cap",
                Query::new(Expr::atom(RecordAtom::Exists(
                    PositionSearch::new(
                        Expr::atom(BoardAtom::Exact(deep_berlin)),
                        Window::new(1, 50, 1, MoveNumbering::Fen, VariationScope::Mainline)
                            .unwrap(),
                    )
                    .unwrap(),
                ))),
            ),
            (
                "pos_custom_fen",
                Query::new(Expr::atom(RecordAtom::Exists(
                    PositionSearch::new(
                        Expr::atom(BoardAtom::Exact(custom_pos)),
                        Window::new(1, 10, 1, MoveNumbering::Fen, VariationScope::Mainline)
                            .unwrap(),
                    )
                    .unwrap(),
                ))),
            ),
            (
                "ann_text_and_nag300",
                Query::new(Expr::All(vec![
                    Expr::atom(RecordAtom::Annotation(AnnPred::new(
                        AnnScope::Any,
                        AnnCriterion::Text {
                            value: "tactical".into(),
                            mode: TextMatch::Contains,
                        },
                    ))),
                    Expr::atom(RecordAtom::Annotation(AnnPred::new(
                        AnnScope::Any,
                        AnnCriterion::Symbol(300),
                    ))),
                ])),
            ),
            (
                "ann_kind_symbol",
                Query::new(Expr::atom(RecordAtom::Annotation(AnnPred::new(
                    AnnScope::Any,
                    AnnCriterion::Kind(AnnKind::Symbol),
                )))),
            ),
        ];

        let req = PageRequest::new(25).unwrap().with_total();
        for (qname, q) in &queries {
            let (m_page, m_count) = mem_db
                .read(&cancel, |s| {
                    Ok((
                        QueryPages::page(s, q, &req, Cancellation::default())?,
                        SearchCount::query_count(s, q)?,
                    ))
                })
                .unwrap();
            let (d_page, d_count) = disk_db
                .read(&cancel, |s| {
                    Ok((
                        QueryPages::page(s, q, &req, Cancellation::default())?,
                        SearchCount::query_count(s, q)?,
                    ))
                })
                .unwrap();
            assert_eq!(d_count, m_count, "{label}/{qname} count mismatch");
            assert_eq!(d_page.ids, m_page.ids, "{label}/{qname} page ids mismatch");
            assert_eq!(
                d_page.exact_total, m_page.exact_total,
                "{label}/{qname} exact_total mismatch"
            );

            // Witness parity on first returned match
            if let Some(&first_id) = m_page.ids.first() {
                let m_w = mem_db
                    .read(&cancel, |s| {
                        QueryWitnesses::record_witnesses(s, first_id, q, Cancellation::default())
                    })
                    .unwrap();
                let d_w = disk_db
                    .read(&cancel, |s| {
                        QueryWitnesses::record_witnesses(s, first_id, q, Cancellation::default())
                    })
                    .unwrap();
                assert_eq!(d_w, m_w, "{label}/{qname} witness mismatch");
            }
        }

        // Opening explorer parity (statistics, rows, count, prepared explorer)
        let exp_q = Query::new(Expr::atom(RecordAtom::Metadata(MetadataAtom::Number {
            field: NumberField::Year,
            min: Some(2018),
            max: Some(2024),
        })));
        let (m_stats, m_rows, m_cnt) = mem_db
            .read(&cancel, |s| {
                let st = OpeningStatisticsTrait::opening_statistics(s, &exp_q, &e4_pos)?;
                let rw = OpeningRowsTrait::opening_rows(s, &exp_q, &e4_pos, &req)?;
                let ct = OpeningCount::opening_count(s, &exp_q, &e4_pos)?;
                let prep = PreparedOpeningExplorer::prepare_opening(
                    s,
                    &exp_q,
                    &e4_pos,
                    OpeningPreparationLimits::default(),
                )?;
                assert_eq!(s.prepared_opening_count(&prep)?, ct);
                Ok((st, rw, ct))
            })
            .unwrap();
        let (d_stats, d_rows, d_cnt) = disk_db
            .read(&cancel, |s| {
                let st = OpeningStatisticsTrait::opening_statistics(s, &exp_q, &e4_pos)?;
                let rw = OpeningRowsTrait::opening_rows(s, &exp_q, &e4_pos, &req)?;
                let ct = OpeningCount::opening_count(s, &exp_q, &e4_pos)?;
                let prep = PreparedOpeningExplorer::prepare_opening(
                    s,
                    &exp_q,
                    &e4_pos,
                    OpeningPreparationLimits::default(),
                )?;
                assert_eq!(s.prepared_opening_count(&prep)?, ct);
                let pst = s.prepared_opening_statistics(&prep)?;
                assert_eq!(pst.total, st.total);
                Ok((st, rw, ct))
            })
            .unwrap();
        assert_eq!(d_cnt, m_cnt, "{label} opening count mismatch");
        assert_eq!(
            d_stats.total, m_stats.total,
            "{label} opening stats total mismatch"
        );
        assert_eq!(
            d_stats.continuations, m_stats.continuations,
            "{label} opening moves mismatch"
        );
        assert_eq!(d_rows.rows, m_rows.rows, "{label} opening rows mismatch");

        // RecordBrowse + RecordRead parity
        let (m_b, m_rec) = mem_db
            .read(&cancel, |s| {
                let b = s.browse(Eligibility::Games, &req)?;
                let mut sc = ();
                let r = s.read_record(GameId(10), &mut sc)?;
                Ok((b, r.record.game))
            })
            .unwrap();
        let (d_b, d_rec) = disk_db
            .read(&cancel, |s| {
                let b = s.browse(Eligibility::Games, &req)?;
                let mut sc = ();
                let r = s.read_record(GameId(10), &mut sc)?;
                Ok((b, r.record.game))
            })
            .unwrap();
        assert_eq!(d_b.ids, m_b.ids);
        assert_eq!(d_rec.line, m_rec.line);
    }

    // Verify original .pgn bytes remained 100% untouched
    assert_eq!(fs::read(&pgn_path).unwrap(), pgn_bytes);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn disk_index_detects_missing_stale_corrupt_cancelled_and_handles_concurrent_readers() {
    let dir = temp_dir("invalidation");
    let pgn_path = dir.join("source.pgn");
    let sidecar = default_sidecar_path(&pgn_path);
    let orig = build_fixture_pgn(40);
    fs::write(&pgn_path, &orig).unwrap();

    let cfg = DiskIndexConfig::default();
    let cancel = Cancel::default();

    // 1. Missing sidecar fails closed (no silent fallback)
    assert_eq!(
        DiskIndexedPgnDatabase::open(&pgn_path, &sidecar, ReplayConfig::compact(), &cancel)
            .unwrap_err(),
        DiskIndexError::Missing
    );

    // 2. Build via open_or_build
    let (db, built) =
        DiskIndexedPgnDatabase::open_or_build(&pgn_path, &sidecar, &cfg, &cancel).unwrap();
    assert!(built.is_some());
    assert_eq!(db.len(), 41);

    // 3. Second open_or_build reuses verified sidecar (None)
    let (_db2, built2) =
        DiskIndexedPgnDatabase::open_or_build(&pgn_path, &sidecar, &cfg, &cancel).unwrap();
    assert!(built2.is_none());

    // 4. Same-length 1-byte mutation to source .pgn MUST be caught via SHA-256!
    let mut mutated = orig.clone();
    let pos = mutated.windows(9).position(|w| w == b"Jerusalem").unwrap();
    mutated[pos] = b'K';
    assert_eq!(mutated.len(), orig.len());
    fs::write(&pgn_path, &mutated).unwrap();
    assert!(matches!(
        DiskIndexedPgnDatabase::open(&pgn_path, &sidecar, ReplayConfig::compact(), &cancel),
        Err(DiskIndexError::StaleSource { .. })
    ));

    // Restore original and verify open succeeds again
    fs::write(&pgn_path, &orig).unwrap();
    assert!(
        DiskIndexedPgnDatabase::open(&pgn_path, &sidecar, ReplayConfig::compact(), &cancel).is_ok()
    );

    // 5. Corrupt sidecar (bad header byte, bad END_MAGIC, truncated) fails closed
    let valid_idx = fs::read(&sidecar).unwrap();
    let mut bad_hdr = valid_idx.clone();
    bad_hdr[20] ^= 0xFF;
    fs::write(&sidecar, &bad_hdr).unwrap();
    assert!(matches!(
        DiskIndexedPgnDatabase::open(&pgn_path, &sidecar, ReplayConfig::compact(), &cancel),
        Err(DiskIndexError::Corrupt(_))
    ));

    let mut bad_end = valid_idx.clone();
    let last = bad_end.len() - 1;
    bad_end[last] ^= 0x01;
    fs::write(&sidecar, &bad_end).unwrap();
    assert!(matches!(
        DiskIndexedPgnDatabase::open(&pgn_path, &sidecar, ReplayConfig::compact(), &cancel),
        Err(DiskIndexError::Corrupt(_))
    ));

    // Explicit open_or_build repairs corrupt sidecar cleanly
    let (db_repaired, rebuilt) =
        DiskIndexedPgnDatabase::open_or_build(&pgn_path, &sidecar, &cfg, &cancel).unwrap();
    assert!(rebuilt.is_some());

    // 6. Cancellation during build returns Cancelled
    let cancelled = Cancel::default();
    cancelled.cancel();
    assert_eq!(
        build_disk_index(&pgn_path, &dir.join("cancel.pvidx"), &cfg, &cancelled).unwrap_err(),
        DiskIndexError::Cancelled
    );

    // 7. Concurrent readers across 4 threads agree identically
    let db_arc = std::sync::Arc::new(db_repaired);
    let e4_pos = ExactPosition::from_board(&board_after(&["e4"]));
    let handles: Vec<_> = (0..4)
        .map(|_| {
            let d = std::sync::Arc::clone(&db_arc);
            let p = e4_pos.clone();
            std::thread::spawn(move || {
                let c = Cancel::default();
                d.read(&c, |s| {
                    let st =
                        OpeningStatisticsTrait::opening_statistics(s, &Query::new(Expr::True), &p)?;
                    let cnt = SearchCount::query_count(s, &Query::new(Expr::True))?;
                    Ok((st.total, cnt))
                })
                .unwrap()
            })
        })
        .collect();
    for h in handles {
        assert_eq!(h.join().unwrap(), (20, 41));
    }
    let _ = fs::remove_dir_all(&dir);
}
