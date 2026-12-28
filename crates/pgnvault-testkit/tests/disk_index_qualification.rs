#![forbid(unsafe_code)]

use std::fs::{self, OpenOptions};
use std::io::{Seek, SeekFrom, Write};
use std::path::PathBuf;
use std::sync::Arc;

use chessdb::annotation::{
    Criterion as AnnCriterion, Kind as AnnKind, Predicate as AnnPred, Scope as AnnScope,
};
use chessdb::metadata::{
    DateRange, Field, NumberField, PartialDate, PlayerSide, RatingKind, Score, TextField,
};
use chessdb::query::{
    BoardAtom, Cancellation, Eligibility, ExactPosition, Expr, MetadataAtom, PageRequest,
    PositionSearch, Query, QueryPages, QueryWitnesses, RecordAtom, Sort, VariationScope, Window,
};
use chessdb::read::{
    Database, OpeningCount, OpeningPreparationLimits, OpeningRows as OpeningRowsTrait,
    OpeningStatistics as OpeningStatisticsTrait, PreparedOpeningExplorer, RecordBrowse, RecordRead,
    SearchCount,
};
use chessdb::record::{Cancel, Error, Start};
use chessdb::text::TextMatch;
use chessdb::{GameId, MoveNumbering};
use gigachess::Board;
use gigachess::san::san_to_move;
use pgnvault_core::{DuplicateTagPolicy, ParseMode, ReplayConfig};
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

    let mem_db =
        PgnDatabase::from_bytes_with_config(pgn_bytes.clone(), DriverIngestConfig::compact())
            .unwrap();

    for (label, mut cfg) in [
        (
            "capped_kway",
            DiskIndexConfig {
                max_position_plies: 16,
                hot_tree_threshold: 16,
                chunk_postings_limit: 1_200,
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

        let e4_pos = ExactPosition::from_board(&board_after(&["e4"]));
        let hot = disk_db
            .lookup_hot_tree(&e4_pos)
            .unwrap()
            .expect("e4 should be hot");
        assert!(hot.iter().any(|r| r.move_word == 0xFFFF && r.games == 200));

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
                .with_sort(Sort::DateDescending),
            ),
            (
                "sorted_white_elo_desc",
                Query::new(Expr::atom(RecordAtom::Metadata(MetadataAtom::Number {
                    field: NumberField::Year,
                    min: Some(2019),
                    max: Some(2024),
                })))
                .with_sort(Sort::WhiteEloDescending),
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
            "{label} opening continuations mismatch"
        );
        assert_eq!(d_rows.rows, m_rows.rows, "{label} opening rows mismatch");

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

    assert_eq!(fs::read(&pgn_path).unwrap(), pgn_bytes);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn review_reproducer1_single_eco_payload_byte_flip_and_every_region_bit_mutation() {
    let dir = temp_dir("adv-integrity");
    let pgn_path = dir.join("single.pgn");
    let sidecar = default_sidecar_path(&pgn_path);
    let orig_pgn = b"[Event \"Repro1\"]\n[ECO \"A00\"]\n[Result \"*\"]\n\n1. e4 *\n";
    fs::write(&pgn_path, orig_pgn).unwrap();

    let cfg = DiskIndexConfig {
        hot_tree_threshold: 1,
        ..DiskIndexConfig::default()
    };
    let cancel = Cancel::default();
    let stats = build_disk_index(&pgn_path, &sidecar, &cfg, &cancel).unwrap();
    assert_eq!(stats.records, 1);
    assert!(stats.posting_blocks >= 1);
    assert!(stats.hot_tree_entries >= 1);

    let q_eco = Query::new(Expr::atom(RecordAtom::Metadata(MetadataAtom::Text {
        field: TextField::Eco,
        mode: TextMatch::Exact,
        value: "A00".into(),
    })));
    let db = DiskIndexedPgnDatabase::open(&pgn_path, &sidecar, ReplayConfig::compact(), &cancel)
        .unwrap();
    assert_eq!(
        db.read(&cancel, |s| SearchCount::query_count(s, &q_eco))
            .unwrap(),
        1
    );
    drop(db);

    let valid_idx = fs::read(&sidecar).unwrap();
    let rec_off = u64::from_le_bytes(valid_idx[64..72].try_into().unwrap()) as usize;
    let post_off = u64::from_le_bytes(valid_idx[72..80].try_into().unwrap()) as usize;
    let blks_off = u64::from_le_bytes(valid_idx[80..88].try_into().unwrap()) as usize;
    let tree_off = u64::from_le_bytes(valid_idx[96..104].try_into().unwrap()) as usize;
    let end_off = valid_idx.len() - 8;

    // 1. Exact review reproducer: mutate single ECO byte ('A' -> 'B') without changing PGN, header or footer
    assert_eq!(valid_idx[rec_off + 33], b'A');
    let mut eco_flipped = valid_idx.clone();
    eco_flipped[rec_off + 33] = b'B';
    fs::write(&sidecar, &eco_flipped).unwrap();
    let err = DiskIndexedPgnDatabase::open(&pgn_path, &sidecar, ReplayConfig::compact(), &cancel)
        .unwrap_err();
    assert!(
        matches!(err, DiskIndexError::Corrupt(_)),
        "expected Corrupt on single ECO byte flip, got {err:?}"
    );
    // Safe atomic rebuild via open_or_build restores exact count=1
    let (rebuilt_db, rebuilt_stats) =
        DiskIndexedPgnDatabase::open_or_build(&pgn_path, &sidecar, &cfg, &cancel).unwrap();
    assert!(rebuilt_stats.is_some());
    assert_eq!(
        rebuilt_db
            .read(&cancel, |s| SearchCount::query_count(s, &q_eco))
            .unwrap(),
        1
    );
    drop(rebuilt_db);

    // 2. Single-bit flip in EVERY region of the sidecar MUST fail closed with Corrupt
    let region_offsets = [
        ("header_magic", 0usize),
        ("header_count", 16),
        ("header_source_sha", 40),
        ("header_payload_sha", 140),
        ("header_sha", 230),
        ("records_pgn_offset", rec_off + 1),
        ("records_flags", rec_off + 13),
        ("records_eco", rec_off + 33),
        ("records_slice_hash", rec_off + 70),
        ("postings_hdr_len", post_off + 1),
        ("postings_hdr_hash", post_off + 10),
        ("postings_payload", post_off + 16),
        ("block_dir_key", blks_off + 2),
        ("block_dir_rel_off", blks_off + 10),
        ("hot_tree_key", tree_off + 2),
        ("hot_tree_games", tree_off + 13),
        ("footer_magic", end_off + 3),
    ];
    for (label, off) in region_offsets {
        let mut mutated = valid_idx.clone();
        mutated[off] ^= 0x01;
        fs::write(&sidecar, &mutated).unwrap();
        let res =
            DiskIndexedPgnDatabase::open(&pgn_path, &sidecar, ReplayConfig::compact(), &cancel);
        assert!(
            matches!(
                res,
                Err(DiskIndexError::Corrupt(_) | DiskIndexError::UnsupportedVersion(_))
            ),
            "bit flip in {label} at offset {off} was NOT rejected: {res:?}"
        );
    }

    // 3. Legacy PVIDX001 prefix returns UnsupportedVersion(1) and open_or_build rebuilds cleanly
    let mut legacy = valid_idx.clone();
    legacy[0..8].copy_from_slice(b"PVIDX001");
    fs::write(&sidecar, &legacy).unwrap();
    assert_eq!(
        DiskIndexedPgnDatabase::open(&pgn_path, &sidecar, ReplayConfig::compact(), &cancel)
            .unwrap_err(),
        DiskIndexError::UnsupportedVersion(1)
    );

    // 4. Truncated sidecar and extended sidecar both fail closed
    fs::write(&sidecar, &valid_idx[..valid_idx.len() - 4]).unwrap();
    assert!(matches!(
        DiskIndexedPgnDatabase::open(&pgn_path, &sidecar, ReplayConfig::compact(), &cancel),
        Err(DiskIndexError::Corrupt(_))
    ));
    let mut extended = valid_idx.clone();
    extended.push(0x00);
    fs::write(&sidecar, &extended).unwrap();
    assert!(matches!(
        DiskIndexedPgnDatabase::open(&pgn_path, &sidecar, ReplayConfig::compact(), &cancel),
        Err(DiskIndexError::Corrupt(_))
    ));

    // 5. Malformed ReplayConfig mismatch returns ConfigMismatch (and open_or_build rebuilds)
    fs::write(&sidecar, &valid_idx).unwrap();
    let mut diff_cfg = ReplayConfig::compact();
    diff_cfg.parse_options.duplicate_tag_policy = DuplicateTagPolicy::FirstWins;
    assert_eq!(
        DiskIndexedPgnDatabase::open(&pgn_path, &sidecar, diff_cfg, &cancel).unwrap_err(),
        DiskIndexError::ConfigMismatch
    );

    // 6. Allocation budget check: tighter max_working_memory_bytes rejects oversized max_record_bytes
    let mut tiny_cfg = ReplayConfig::compact();
    tiny_cfg.parse_options.budget.max_working_memory_bytes = 8;
    assert_eq!(
        DiskIndexedPgnDatabase::open(&pgn_path, &sidecar, tiny_cfg, &cancel).unwrap_err(),
        DiskIndexError::ConfigMismatch
    );

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn disk_index_immutable_pinned_snapshot_survives_replacement_and_catches_in_place_tampering() {
    let dir = temp_dir("pinned-snap");
    let pgn_path = dir.join("base.pgn");
    let sidecar = default_sidecar_path(&pgn_path);
    let orig = build_fixture_pgn(40);
    fs::write(&pgn_path, &orig).unwrap();

    let cfg = DiskIndexConfig {
        hot_tree_threshold: 8,
        ..DiskIndexConfig::default()
    };
    let cancel = Cancel::default();
    let (db, built) =
        DiskIndexedPgnDatabase::open_or_build(&pgn_path, &sidecar, &cfg, &cancel).unwrap();
    assert!(built.is_some());
    assert_eq!(db.len(), 41);

    let e4_pos = ExactPosition::from_board(&board_after(&["e4"]));
    let q_eco = Query::new(Expr::atom(RecordAtom::Metadata(MetadataAtom::Text {
        field: TextField::Eco,
        mode: TextMatch::Exact,
        value: "C65".into(),
    })));
    let expected_c65 = db
        .read(&cancel, |s| SearchCount::query_count(s, &q_eco))
        .unwrap();
    assert_eq!(expected_c65, 10);

    // 1. Atomic replacement of BOTH .pgn and .pvidx at the path after open():
    //    On Unix, pinned open file handles keep the validated handle completely isolated
    //    on the immutable original snapshot (no silent switching to replaced files!).
    #[cfg(unix)]
    {
        let replacement_pgn = dir.join("replacement.pgn");
        fs::write(
            &replacement_pgn,
            b"[Event \"New\"]\n[ECO \"E99\"]\n[Result \"1-0\"]\n\n1. d4 1-0\n",
        )
        .unwrap();
        fs::rename(&replacement_pgn, &pgn_path).unwrap();

        let replacement_idx = dir.join("replacement.pvidx");
        build_disk_index(&pgn_path, &replacement_idx, &cfg, &cancel).unwrap();
        fs::rename(&replacement_idx, &sidecar).unwrap();

        // Validated old handle STILL sees the original 41-game snapshot & exact C65 count!
        assert_eq!(
            db.read(&cancel, |s| SearchCount::query_count(s, &q_eco))
                .unwrap(),
            expected_c65
        );
        let rec0 = db
            .read(&cancel, |s| {
                let mut sc = ();
                s.read_record(GameId(0), &mut sc)
            })
            .unwrap();
        assert_eq!(rec0.record.game.header.eco.as_deref(), Some("C65"));
        assert!(db.lookup_hot_tree(&e4_pos).unwrap().is_some());

        // Meanwhile, opening the NEW paths sees the new 1-game snapshot!
        let new_db =
            DiskIndexedPgnDatabase::open(&pgn_path, &sidecar, ReplayConfig::compact(), &cancel)
                .unwrap();
        assert_eq!(new_db.len(), 1);
    }

    // 2. In-place mutation of an ALREADY-OPENED sidecar or PGN is caught immediately by seals!
    let pgn2 = dir.join("inplace.pgn");
    let idx2 = default_sidecar_path(&pgn2);
    fs::write(&pgn2, &orig).unwrap();
    let (db2, _) = DiskIndexedPgnDatabase::open_or_build(&pgn2, &idx2, &cfg, &cancel).unwrap();

    // Mutate ECO byte in-place on the SAME inode of idx2
    {
        let mut f = OpenOptions::new().write(true).open(&idx2).unwrap();
        f.seek(SeekFrom::Start(256 + 33)).unwrap();
        f.write_all(b"Z").unwrap();
        f.sync_all().unwrap();
    }
    let res = db2.read(&cancel, |s| SearchCount::query_count(s, &q_eco));
    assert!(
        matches!(res, Err(Error::Corrupt(_))),
        "in-place sidecar mutation after open must fail with Corrupt, got {res:?}"
    );

    // Rebuild clean, then mutate PGN slice in-place with same length -> RecordRead catches slice hash!
    let (db3, _) = DiskIndexedPgnDatabase::open_or_build(&pgn2, &idx2, &cfg, &cancel).unwrap();
    {
        let mut f = OpenOptions::new().write(true).open(&pgn2).unwrap();
        f.seek(SeekFrom::Start(2)).unwrap();
        f.write_all(b"X").unwrap();
        f.sync_all().unwrap();
    }
    let rec_res = db3.read(&cancel, |s| {
        let mut sc = ();
        s.read_record(GameId(0), &mut sc)
    });
    assert!(
        matches!(rec_res, Err(Error::Corrupt(_))),
        "in-place PGN mutation after open must fail with Corrupt, got {rec_res:?}"
    );

    // Truncating PGN in-place after open is caught immediately at read() entry
    {
        let f = OpenOptions::new().write(true).open(&pgn2).unwrap();
        f.set_len(10).unwrap();
    }
    let trunc_res = db3.read(&cancel, |s| SearchCount::query_count(s, &q_eco));
    assert!(
        matches!(trunc_res, Err(Error::Corrupt(_))),
        "in-place PGN truncation after open must fail closed, got {trunc_res:?}"
    );

    // 3. Concurrent readers across 4 threads on pinned handle agree identically
    fs::write(&pgn2, &orig).unwrap();
    let (db4, _) = DiskIndexedPgnDatabase::open_or_build(&pgn2, &idx2, &cfg, &cancel).unwrap();
    let db_arc = Arc::new(db4);
    let handles: Vec<_> = (0..4)
        .map(|_| {
            let d = Arc::clone(&db_arc);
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

    // 4. Cancellation during build returns Cancelled
    let cancelled = Cancel::default();
    cancelled.cancel();
    assert_eq!(
        build_disk_index(&pgn2, &dir.join("cancel.pvidx"), &cfg, &cancelled).unwrap_err(),
        DiskIndexError::Cancelled
    );

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn review_reproducer2_and_exhaustive_three_valued_boolean_parity() {
    let dir = temp_dir("3vl-parity");
    let pgn_path = dir.join("3vl.pgn");
    let sidecar = default_sidecar_path(&pgn_path);

    // Corpus covering present, missing, empty, "?", partial dates, invalid dates, long ECO,
    // missing ratings, present ratings, all results, missing result, players, and positions.
    // Every record is checked with ZERO sampling.
    let corpus = concat!(
        // 0: Complete normal game with ECO A00, date 2020.06.15, Elos 2600/2500, WhiteWin, e4 e5
        "[Event \"E1\"]\n[Site \"Jerusalem\"]\n[Date \"2020.06.15\"]\n[White \"Alpha\"]\n[Black \"Beta\"]\n[WhiteElo \"2600\"]\n[BlackElo \"2500\"]\n[ECO \"A00\"]\n[Result \"1-0\"]\n\n1. e4 e5 1-0\n\n",
        // 1: Exact review reproducer #2: MISSING ECO, missing Elo, missing Date, Unfinished `*`
        "[Event \"MissingEco\"]\n[Result \"*\"]\n\n1. e4 *\n\n",
        // 2: ECO B90, partial date 2022.??.??, WhiteElo missing (`?`), BlackElo 2200, BlackWin, e4 c5
        "[Event \"Partial\"]\n[Date \"2022.??.??\"]\n[White \"?\"]\n[Black \"Gamma\"]\n[WhiteElo \"?\"]\n[BlackElo \"2200\"]\n[ECO \"B90\"]\n[Result \"0-1\"]\n\n1. e4 c5 0-1\n\n",
        // 3: Empty ECO `""` (Missing), invalid calendar date `2021.02.31` (Missing), WhiteElo `0` (Missing), BlackElo `-` (Missing), Draw
        "[Event \"Sentinels\"]\n[Date \"2021.02.31\"]\n[White \"Delta\"]\n[Black \"?\"]\n[WhiteElo \"0\"]\n[BlackElo \"-\"]\n[ECO \"\"]\n[Result \"1/2-1/2\"]\n\n1. d4 d5 1/2-1/2\n\n",
        // 4: Long non-standard ECO `"A00b"` (forces non-exact fallback), full date 2024.01.01, Elos 2400/2700, WhiteWin, d4 Nf6
        "[Event \"LongEco\"]\n[Date \"2024.01.01\"]\n[White \"Alpha\"]\n[Black \"Epsilon\"]\n[WhiteElo \"2400\"]\n[BlackElo \"2700\"]\n[ECO \"A00b\"]\n[Result \"1-0\"]\n\n1. d4 Nf6 1-0\n\n",
        // 5: Tagless game with NO [Result] and NO movetext termination (Fact::Missing result!)
        "[Event \"NoResult\"]\n[ECO \"C65\"]\n[Date \"2019.03.10\"]\n[White \"Zeta\"]\n[Black \"Eta\"]\n[WhiteElo \"2100\"]\n[BlackElo \"2150\"]\n\n1. e4 e5 2. Nf3 Nc6\n\n",
        // 6: ECO `"?"` (non_empty_opt keeps "?" as present text, EcoCode undecodable!), Date ????
        "[Event \"QuestionEco\"]\n[Date \"????.??.??\"]\n[White \"Theta\"]\n[Black \"Beta\"]\n[ECO \"?\"]\n[Result \"0-1\"]\n\n1. c4 e5 0-1\n\n",
        // 7: Analysis record (tests Eligibility::Games vs GamesAndAnalysis under 3VL)
        "[Event \"AnalysisRec\"]\n[PgnVaultRecordKind \"Analysis\"]\n[ECO \"A00\"]\n[Date \"2025.05.05\"]\n[WhiteElo \"2800\"]\n[Result \"*\"]\n\n1. e4 *\n\n",
    );

    fs::write(&pgn_path, corpus.as_bytes()).unwrap();
    let mut cfg = DiskIndexConfig {
        max_position_plies: 12,
        hot_tree_threshold: 2,
        ..DiskIndexConfig::default()
    };
    cfg.replay_config.parse_options.parse_mode = ParseMode::Tolerant;
    let cancel = Cancel::default();
    build_disk_index(&pgn_path, &sidecar, &cfg, &cancel).unwrap();

    let mut mem_cfg = DriverIngestConfig::compact();
    mem_cfg.replay.parse_options.parse_mode = ParseMode::Tolerant;
    let mem_db = PgnDatabase::from_bytes_with_config(corpus.as_bytes().to_vec(), mem_cfg).unwrap();
    let disk_db =
        DiskIndexedPgnDatabase::open(&pgn_path, &sidecar, cfg.replay_config.clone(), &cancel)
            .unwrap();

    // First verify exact review reproducer #2 on isolated 1-game missing-ECO corpus
    {
        let p2 = dir.join("missing_eco_single.pgn");
        let i2 = default_sidecar_path(&p2);
        let one = b"[Event \"R2\"]\n[Result \"*\"]\n\n1. e4 *\n";
        fs::write(&p2, one).unwrap();
        build_disk_index(&p2, &i2, &DiskIndexConfig::default(), &cancel).unwrap();
        let m1 = PgnDatabase::from_bytes_with_config(one.to_vec(), DriverIngestConfig::compact())
            .unwrap();
        let d1 = DiskIndexedPgnDatabase::open(&p2, &i2, ReplayConfig::compact(), &cancel).unwrap();
        let q_not_a00 = Query::new(Expr::Not(Box::new(Expr::atom(RecordAtom::Metadata(
            MetadataAtom::Text {
                field: TextField::Eco,
                mode: TextMatch::Exact,
                value: "A00".into(),
            },
        )))));
        let mc = m1
            .read(&cancel, |s| SearchCount::query_count(s, &q_not_a00))
            .unwrap();
        let dc = d1
            .read(&cancel, |s| SearchCount::query_count(s, &q_not_a00))
            .unwrap();
        assert_eq!(mc, 0);
        assert_eq!(
            dc, 0,
            "NOT(ECO=A00) on missing ECO must evaluate Unknown -> 0"
        );
    }

    let e4_pos = ExactPosition::from_board(&board_after(&["e4"]));
    let a_eco_a00 = Expr::atom(RecordAtom::Metadata(MetadataAtom::Text {
        field: TextField::Eco,
        mode: TextMatch::Exact,
        value: "A00".into(),
    }));
    let a_eco_prefix_a = Expr::atom(RecordAtom::Metadata(MetadataAtom::Text {
        field: TextField::Eco,
        mode: TextMatch::Prefix,
        value: "A0".into(),
    }));
    let a_year = Expr::atom(RecordAtom::Metadata(MetadataAtom::Number {
        field: NumberField::Year,
        min: Some(2020),
        max: Some(2023),
    }));
    let a_date = Expr::atom(RecordAtom::Metadata(MetadataAtom::Date(DateRange {
        from: Some(PartialDate {
            year: 2020,
            month: Some(1),
            day: Some(1),
        }),
        to: Some(PartialDate {
            year: 2024,
            month: Some(12),
            day: Some(31),
        }),
    })));
    let a_welo = Expr::atom(RecordAtom::Metadata(MetadataAtom::Rating {
        side: PlayerSide::White,
        kind: RatingKind::ELO,
        min: Some(2500),
        max: None,
    }));
    let a_belo = Expr::atom(RecordAtom::Metadata(MetadataAtom::Rating {
        side: PlayerSide::Black,
        kind: RatingKind::ELO,
        min: Some(2300),
        max: None,
    }));
    let a_score_w = Expr::atom(RecordAtom::Metadata(MetadataAtom::Score(Score::WhiteWin)));
    let a_white_alpha = Expr::atom(RecordAtom::Metadata(MetadataAtom::Text {
        field: TextField::White,
        mode: TextMatch::Exact,
        value: "alpha".into(),
    }));
    let a_white_contains = Expr::atom(RecordAtom::Metadata(MetadataAtom::Text {
        field: TextField::White,
        mode: TextMatch::Contains,
        value: "et".into(),
    }));
    let a_present_eco = Expr::atom(RecordAtom::Metadata(MetadataAtom::Present(Field::Text(
        TextField::Eco,
    ))));
    let a_missing_eco = Expr::atom(RecordAtom::Metadata(MetadataAtom::Missing(Field::Text(
        TextField::Eco,
    ))));
    let a_missing_welo = Expr::atom(RecordAtom::Metadata(MetadataAtom::Missing(Field::Rating(
        PlayerSide::White,
        RatingKind::ELO,
    ))));
    let a_missing_score = Expr::atom(RecordAtom::Metadata(MetadataAtom::Missing(Field::Score)));
    let a_pos_e4 = Expr::atom(RecordAtom::Exists(
        PositionSearch::new(
            Expr::atom(BoardAtom::Exact(e4_pos)),
            Window::new(1, 5, 1, MoveNumbering::Fen, VariationScope::Mainline).unwrap(),
        )
        .unwrap(),
    ));

    let base_atoms: Vec<(&str, Expr<RecordAtom>)> = vec![
        ("eco_a00", a_eco_a00.clone()),
        ("eco_prefix_a0", a_eco_prefix_a.clone()),
        ("year_20_23", a_year.clone()),
        ("date_20_24", a_date.clone()),
        ("welo_2500", a_welo.clone()),
        ("belo_2300", a_belo.clone()),
        ("score_w", a_score_w.clone()),
        ("white_alpha", a_white_alpha.clone()),
        ("white_contains_et", a_white_contains.clone()),
        ("present_eco", a_present_eco.clone()),
        ("missing_eco", a_missing_eco.clone()),
        ("missing_welo", a_missing_welo.clone()),
        ("missing_score", a_missing_score.clone()),
        ("pos_e4", a_pos_e4.clone()),
    ];

    let mut exprs: Vec<(String, Expr<RecordAtom>)> = Vec::new();
    // 1. All single atoms and their NOT negations
    for (n, e) in &base_atoms {
        exprs.push(((*n).into(), e.clone()));
        exprs.push((format!("NOT({n})"), e.clone().negate()));
    }
    // 2. Pairwise ALL, ANY, NOT(ALL), NOT(ANY), ALL(NOT(a), b), ANY(NOT(a), b) across key atoms
    let key_atoms = &base_atoms[0..10];
    for i in 0..key_atoms.len() {
        for j in (i + 1)..key_atoms.len() {
            let (ni, ei) = &key_atoms[i];
            let (nj, ej) = &key_atoms[j];
            exprs.push((format!("ALL({ni},{nj})"), ei.clone().and(ej.clone())));
            exprs.push((format!("ANY({ni},{nj})"), ei.clone().or(ej.clone())));
            exprs.push((
                format!("NOT(ALL({ni},{nj}))"),
                ei.clone().and(ej.clone()).negate(),
            ));
            exprs.push((
                format!("NOT(ANY({ni},{nj}))"),
                ei.clone().or(ej.clone()).negate(),
            ));
            exprs.push((
                format!("ALL(NOT({ni}),{nj})"),
                ei.clone().negate().and(ej.clone()),
            ));
            exprs.push((
                format!("ANY(NOT({ni}),{nj})"),
                ei.clone().negate().or(ej.clone()),
            ));
        }
    }
    // 3. Deep nested 3VL combinations with position predicates and presence atoms
    exprs.push((
        "nested_pos_and_not_eco_or_missing".into(),
        a_pos_e4.clone().and(
            a_eco_a00
                .clone()
                .negate()
                .or(a_missing_eco.clone())
                .and(a_welo.clone().negate().or(a_missing_welo.clone())),
        ),
    ));
    exprs.push((
        "nested_not_pos_or_date_and_score".into(),
        a_pos_e4
            .clone()
            .negate()
            .or(a_date.clone().and(a_score_w.clone().negate())),
    ));
    exprs.push((
        "nested_all_any_not_mixed".into(),
        Expr::All(vec![
            Expr::Any(vec![a_eco_a00.clone().negate(), a_white_alpha.clone()]),
            Expr::Not(Box::new(Expr::All(vec![a_year.clone(), a_belo.clone()]))),
        ]),
    ));

    let req = PageRequest::new(50).unwrap().with_total();
    let sorts = [
        Sort::Id,
        Sort::YearAscending,
        Sort::YearDescending,
        Sort::DateDescending,
        Sort::WhiteEloDescending,
        Sort::BlackEloDescending,
        Sort::StrongestDescending,
    ];

    for (ename, expr) in &exprs {
        for elig in [Eligibility::Games, Eligibility::GamesAndAnalysis] {
            let q = Query::new(expr.clone()).with_eligibility(elig);
            let (mc, mp) = mem_db
                .read(&cancel, |s| {
                    Ok((
                        SearchCount::query_count(s, &q)?,
                        QueryPages::page(s, &q, &req, Cancellation::default())?,
                    ))
                })
                .unwrap();
            let (dc, dp) = disk_db
                .read(&cancel, |s| {
                    Ok((
                        SearchCount::query_count(s, &q)?,
                        QueryPages::page(s, &q, &req, Cancellation::default())?,
                    ))
                })
                .unwrap();
            assert_eq!(dc, mc, "count mismatch for {ename} ({elig:?})");
            assert_eq!(dp.ids, mp.ids, "page ids mismatch for {ename} ({elig:?})");
            assert_eq!(
                dp.exact_total, mp.exact_total,
                "exact_total mismatch for {ename} ({elig:?})"
            );
        }
    }

    // Verify ALL 7 sort orders on representative 3VL & mixed queries
    for sort in sorts {
        for ename_idx in [0, 1, 2, 10, exprs.len() - 3, exprs.len() - 1] {
            let (ename, expr) = &exprs[ename_idx];
            let q = Query::new(expr.clone()).with_sort(sort);
            let mp = mem_db
                .read(&cancel, |s| {
                    QueryPages::page(s, &q, &req, Cancellation::default())
                })
                .unwrap();
            let dp = disk_db
                .read(&cancel, |s| {
                    QueryPages::page(s, &q, &req, Cancellation::default())
                })
                .unwrap();
            assert_eq!(
                dp.ids, mp.ids,
                "sorted page mismatch for {ename} ({sort:?})"
            );
            assert_eq!(
                dp.exact_total, mp.exact_total,
                "sorted total mismatch for {ename} ({sort:?})"
            );
        }
    }

    // 4. Undecodable rating fact error propagation matches resident PgnDatabase identically!
    let bad_elo_pgn = b"[Event \"BadElo\"]\n[WhiteElo \"notanumber\"]\n[ECO \"A00\"]\n[Result \"1-0\"]\n\n1. e4 1-0\n";
    let p_bad = dir.join("bad_elo.pgn");
    let i_bad = default_sidecar_path(&p_bad);
    fs::write(&p_bad, bad_elo_pgn).unwrap();
    build_disk_index(&p_bad, &i_bad, &DiskIndexConfig::default(), &cancel).unwrap();
    let m_bad =
        PgnDatabase::from_bytes_with_config(bad_elo_pgn.to_vec(), DriverIngestConfig::compact())
            .unwrap();
    let d_bad =
        DiskIndexedPgnDatabase::open(&p_bad, &i_bad, ReplayConfig::compact(), &cancel).unwrap();

    for q in [
        Query::new(a_welo.clone()),
        Query::new(a_welo.clone().negate()),
        Query::new(a_eco_a00.clone().and(a_welo.clone())),
        Query::new(a_eco_a00.clone().negate().and(a_welo.clone())),
    ] {
        let mr = m_bad.read(&cancel, |s| SearchCount::query_count(s, &q));
        let dr = d_bad.read(&cancel, |s| SearchCount::query_count(s, &q));
        assert_eq!(
            dr.is_ok(),
            mr.is_ok(),
            "undecodable error propagation diverged: mem={mr:?} disk={dr:?} for {q:?}"
        );
        if let (Ok(mv), Ok(dv)) = (mr, dr) {
            assert_eq!(dv, mv);
        }
    }

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn independent_position_and_undecodable_rating_order() {
    let dir = temp_dir("independent-error-order");
    let bytes = b"[Event \"bad\"]\n[WhiteElo \"notanumber\"]\n[Result \"*\"]\n\n1. d4 *\n";
    let p = dir.join("source.pgn");
    let idx = default_sidecar_path(&p);
    fs::write(&p, bytes).unwrap();
    let c = Cancel::default();
    let mut mismatches = vec![];
    let r = Expr::atom(RecordAtom::Metadata(MetadataAtom::Rating {
        side: PlayerSide::White,
        kind: RatingKind::ELO,
        min: Some(2000),
        max: None,
    }));
    let pe = Expr::atom(RecordAtom::Exists(
        PositionSearch::new(
            Expr::atom(BoardAtom::Exact(ExactPosition::from_board(&board_after(
                &["e4"],
            )))),
            Window::new(1, 1, 1, MoveNumbering::Fen, VariationScope::Mainline).unwrap(),
        )
        .unwrap(),
    ));
    let mem =
        PgnDatabase::from_bytes_with_config(bytes.to_vec(), DriverIngestConfig::compact()).unwrap();
    for max_position_plies in [0, 20] {
        let cfg = DiskIndexConfig {
            max_position_plies,
            ..DiskIndexConfig::default()
        };
        build_disk_index(&p, &idx, &cfg, &c).unwrap();
        let disk = DiskIndexedPgnDatabase::open(&p, &idx, ReplayConfig::compact(), &c).unwrap();
        for (name, e) in [
            ("rating AND absent position", r.clone().and(pe.clone())),
            ("absent position AND rating", pe.clone().and(r.clone())),
        ] {
            let q = Query::new(e);
            let m = mem.read(&c, |s| SearchCount::query_count(s, &q));
            let d = disk.read(&c, |s| SearchCount::query_count(s, &q));
            println!("max={max_position_plies} {name}: resident={m:?}, disk={d:?}");
            if format!("{m:?}") != format!("{d:?}") {
                mismatches.push(name);
            }
        }
    }
    fs::remove_dir_all(dir).unwrap();
    assert!(mismatches.is_empty(), "{mismatches:?}");
}

#[test]
fn independent_same_size_source_mutation_metadata_query() {
    let dir = temp_dir("independent-source-mutation");
    let bytes = b"[Event \"R\"]\n[ECO \"A00\"]\n[Result \"*\"]\n\n1. e4 *\n";
    let p = dir.join("source.pgn");
    let idx = default_sidecar_path(&p);
    fs::write(&p, bytes).unwrap();
    let c = Cancel::default();
    let (db, _) =
        DiskIndexedPgnDatabase::open_or_build(&p, &idx, &DiskIndexConfig::default(), &c).unwrap();
    let q = Query::new(Expr::atom(RecordAtom::Metadata(MetadataAtom::Text {
        field: TextField::Eco,
        mode: TextMatch::Exact,
        value: "A00".into(),
    })));
    let n = db.read(&c, |s| SearchCount::query_count(s, &q)).unwrap();
    assert_eq!(n, 1);
    let mut f = OpenOptions::new().write(true).open(&p).unwrap();
    let offset = bytes.windows(3).position(|x| x == b"A00").unwrap();
    f.seek(SeekFrom::Start(offset as u64)).unwrap();
    f.write_all(b"B").unwrap();
    f.sync_all().unwrap();
    let old = db.read(&c, |s| SearchCount::query_count(s, &q));
    let record = db.read(&c, |s| s.read_record(GameId(0), &mut ()));
    let fresh =
        PgnDatabase::from_bytes_with_config(fs::read(&p).unwrap(), DriverIngestConfig::compact())
            .unwrap();
    let actual = fresh.read(&c, |s| SearchCount::query_count(s, &q)).unwrap();
    println!(
        "after same-inode same-size edit: old count={old:?}, record-error={}, actual count={actual}",
        record.is_err()
    );
    fs::remove_dir_all(dir).unwrap();
    assert!(
        old.is_err(),
        "metadata query silently succeeded on invalidated source"
    );
}

#[test]
fn remediation_ordered_error_semantics_across_all_query_and_opening_paths() {
    use chessdb::metadata::{EcoCode, EcoRange};

    let dir = temp_dir("ordered-error-all-paths");
    // Record 0: undecodable WhiteElo, plays 1. d4 *
    // Record 1: clean game, plays 1. e4 e5 1-0, ECO C65, WhiteElo 2500
    // Record 2: undecodable EcoCode ("Z99"), plays 1. c4 *
    let corpus = concat!(
        "[Event \"BadElo\"]\n[ECO \"D00\"]\n[WhiteElo \"notanumber\"]\n[Result \"*\"]\n\n1. d4 *\n\n",
        "[Event \"Clean\"]\n[ECO \"C65\"]\n[WhiteElo \"2500\"]\n[BlackElo \"2450\"]\n[Result \"1-0\"]\n\n1. e4 e5 1-0\n\n",
        "[Event \"BadEco\"]\n[ECO \"Z99\"]\n[WhiteElo \"2200\"]\n[Result \"*\"]\n\n1. c4 *\n\n",
    );
    let p = dir.join("corpus.pgn");
    let idx = default_sidecar_path(&p);
    fs::write(&p, corpus.as_bytes()).unwrap();

    let cancel = Cancel::default();
    let mem = PgnDatabase::from_bytes_with_config(
        corpus.as_bytes().to_vec(),
        DriverIngestConfig::compact(),
    )
    .unwrap();

    let e4_pos = ExactPosition::from_board(&board_after(&["e4"]));
    let d4_pos = ExactPosition::from_board(&board_after(&["d4"]));
    let e_welo = Expr::atom(RecordAtom::Metadata(MetadataAtom::Rating {
        side: PlayerSide::White,
        kind: RatingKind::ELO,
        min: Some(2000),
        max: None,
    }));
    let e_eco_range = Expr::atom(RecordAtom::Metadata(MetadataAtom::EcoRange(EcoRange {
        from: "A00".parse::<EcoCode>().unwrap(),
        to: "E99".parse::<EcoCode>().unwrap(),
    })));
    let e_eco_c65 = Expr::atom(RecordAtom::Metadata(MetadataAtom::Text {
        field: TextField::Eco,
        mode: TextMatch::Exact,
        value: "C65".into(),
    }));
    let e_pos_e4 = Expr::atom(RecordAtom::Exists(
        PositionSearch::new(
            Expr::atom(BoardAtom::Exact(e4_pos.clone())),
            Window::new(1, 2, 1, MoveNumbering::Fen, VariationScope::Mainline).unwrap(),
        )
        .unwrap(),
    ));
    let e_pos_d4 = Expr::atom(RecordAtom::Exists(
        PositionSearch::new(
            Expr::atom(BoardAtom::Exact(d4_pos)),
            Window::new(1, 2, 1, MoveNumbering::Fen, VariationScope::Mainline).unwrap(),
        )
        .unwrap(),
    ));

    let query_cases: Vec<(&str, Query)> = vec![
        (
            "rating_and_absent_pos",
            Query::new(e_welo.clone().and(e_pos_e4.clone())),
        ),
        (
            "absent_pos_and_rating",
            Query::new(e_pos_e4.clone().and(e_welo.clone())),
        ),
        (
            "present_pos_and_rating",
            Query::new(e_pos_d4.clone().and(e_welo.clone())),
        ),
        (
            "eco_range_and_pos_e4",
            Query::new(e_eco_range.clone().and(e_pos_e4.clone())),
        ),
        (
            "pos_e4_and_eco_range",
            Query::new(e_pos_e4.clone().and(e_eco_range.clone())),
        ),
        (
            "eco_c65_shortcircuits_rating",
            Query::new(e_eco_c65.clone().and(e_welo.clone()).and(e_pos_e4.clone())),
        ),
        (
            "rating_or_eco_c65",
            Query::new(e_welo.clone().or(e_eco_c65.clone())),
        ),
        (
            "eco_c65_or_rating",
            Query::new(e_eco_c65.clone().or(e_welo.clone())),
        ),
        (
            "sorted_white_elo_desc_true",
            Query::new(Expr::True).with_sort(Sort::WhiteEloDescending),
        ),
    ];

    let req_with_total = PageRequest::new(10).unwrap().with_total();
    let req_limit_1 = PageRequest::new(1).unwrap();

    for max_position_plies in [0, 20] {
        let cfg = DiskIndexConfig {
            max_position_plies,
            ..DiskIndexConfig::default()
        };
        build_disk_index(&p, &idx, &cfg, &cancel).unwrap();
        let disk =
            DiskIndexedPgnDatabase::open(&p, &idx, ReplayConfig::compact(), &cancel).unwrap();

        for (label, q) in &query_cases {
            // 1. SearchCount
            let mc = mem.read(&cancel, |s| SearchCount::query_count(s, q));
            let dc = disk.read(&cancel, |s| SearchCount::query_count(s, q));
            assert_eq!(
                format!("{dc:?}"),
                format!("{mc:?}"),
                "count mismatch (max={max_position_plies}, {label})"
            );

            // 2. QueryPages (both with_total and limit=1)
            for (rname, req) in [("total", &req_with_total), ("lim1", &req_limit_1)] {
                let mp = mem.read(&cancel, |s| {
                    QueryPages::page(s, q, req, Cancellation::default())
                });
                let dp = disk.read(&cancel, |s| {
                    QueryPages::page(s, q, req, Cancellation::default())
                });
                assert_eq!(
                    format!(
                        "{:?}",
                        dp.as_ref()
                            .map(|v| (&v.ids, v.exact_total, v.next.is_some()))
                    ),
                    format!(
                        "{:?}",
                        mp.as_ref()
                            .map(|v| (&v.ids, v.exact_total, v.next.is_some()))
                    ),
                    "page/{rname} mismatch (max={max_position_plies}, {label})"
                );
            }

            // 3. QueryWitnesses for every record ID
            for gid in 0..3u64 {
                let mw = mem.read(&cancel, |s| {
                    QueryWitnesses::record_witnesses(s, GameId(gid), q, Cancellation::default())
                });
                let dw = disk.read(&cancel, |s| {
                    QueryWitnesses::record_witnesses(s, GameId(gid), q, Cancellation::default())
                });
                assert_eq!(
                    format!("{dw:?}"),
                    format!("{mw:?}"),
                    "witness gid={gid} mismatch (max={max_position_plies}, {label})"
                );
            }
        }

        // 4. OpeningStatistics / OpeningRows / OpeningCount / PreparedOpeningExplorer
        for (olabel, oq) in [
            ("opening_rating", Query::new(e_welo.clone())),
            ("opening_eco_range", Query::new(e_eco_range.clone())),
            ("opening_true", Query::new(Expr::True)),
            ("opening_eco_c65", Query::new(e_eco_c65.clone())),
        ] {
            let m_st = mem.read(&cancel, |s| {
                OpeningStatisticsTrait::opening_statistics(s, &oq, &e4_pos)
            });
            let d_st = disk.read(&cancel, |s| {
                OpeningStatisticsTrait::opening_statistics(s, &oq, &e4_pos)
            });
            assert_eq!(
                format!("{:?}", d_st.as_ref().map(|v| (&v.continuations, v.total))),
                format!("{:?}", m_st.as_ref().map(|v| (&v.continuations, v.total))),
                "opening_statistics mismatch (max={max_position_plies}, {olabel})"
            );

            let m_rw = mem.read(&cancel, |s| {
                OpeningRowsTrait::opening_rows(s, &oq, &e4_pos, &req_with_total)
            });
            let d_rw = disk.read(&cancel, |s| {
                OpeningRowsTrait::opening_rows(s, &oq, &e4_pos, &req_with_total)
            });
            assert_eq!(
                format!(
                    "{:?}",
                    d_rw.as_ref()
                        .map(|v| (&v.rows, v.page.exact_total, v.page.next.is_some()))
                ),
                format!(
                    "{:?}",
                    m_rw.as_ref()
                        .map(|v| (&v.rows, v.page.exact_total, v.page.next.is_some()))
                ),
                "opening_rows mismatch (max={max_position_plies}, {olabel})"
            );

            let m_cnt = mem.read(&cancel, |s| OpeningCount::opening_count(s, &oq, &e4_pos));
            let d_cnt = disk.read(&cancel, |s| OpeningCount::opening_count(s, &oq, &e4_pos));
            assert_eq!(
                format!("{d_cnt:?}"),
                format!("{m_cnt:?}"),
                "opening_count mismatch (max={max_position_plies}, {olabel})"
            );

            let m_prep = mem.read(&cancel, |s| {
                let pr = PreparedOpeningExplorer::prepare_opening(
                    s,
                    &oq,
                    &e4_pos,
                    OpeningPreparationLimits::default(),
                )?;
                s.prepared_opening_count(&pr)
            });
            let d_prep = disk.read(&cancel, |s| {
                let pr = PreparedOpeningExplorer::prepare_opening(
                    s,
                    &oq,
                    &e4_pos,
                    OpeningPreparationLimits::default(),
                )?;
                s.prepared_opening_count(&pr)
            });
            assert_eq!(
                format!("{d_prep:?}"),
                format!("{m_prep:?}"),
                "prepare_opening mismatch (max={max_position_plies}, {olabel})"
            );
        }
    }

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn remediation_source_invalidation_across_all_public_paths_and_active_sessions() {
    let dir = temp_dir("invalidation-all-paths");
    let p = dir.join("source.pgn");
    let idx = default_sidecar_path(&p);
    let orig = b"[Event \"S\"]\n[ECO \"A00\"]\n[Result \"1-0\"]\n\n1. e4 e5 1-0\n";
    fs::write(&p, orig).unwrap();

    let cfg = DiskIndexConfig {
        hot_tree_threshold: 1,
        ..DiskIndexConfig::default()
    };
    let cancel = Cancel::default();
    let e4_pos = ExactPosition::from_board(&board_after(&["e4"]));
    let q_eco = Query::new(Expr::atom(RecordAtom::Metadata(MetadataAtom::Text {
        field: TextField::Eco,
        mode: TextMatch::Exact,
        value: "A00".into(),
    })));
    let req = PageRequest::new(10).unwrap().with_total();

    let assert_all_paths_err = |db: &DiskIndexedPgnDatabase, label: &str| {
        assert!(
            db.read(&cancel, |s| SearchCount::query_count(s, &q_eco))
                .is_err(),
            "{label}: query_count must fail"
        );
        assert!(
            db.read(&cancel, |s| QueryPages::page(
                s,
                &q_eco,
                &req,
                Cancellation::default()
            ))
            .is_err(),
            "{label}: page must fail"
        );
        assert!(
            db.read(&cancel, |s| s.browse(Eligibility::Games, &req))
                .is_err(),
            "{label}: browse must fail"
        );
        assert!(
            db.read(&cancel, |s| s.read_record(GameId(0), &mut ()))
                .is_err(),
            "{label}: read_record must fail"
        );
        assert!(
            db.read(&cancel, |s| QueryWitnesses::record_witnesses(
                s,
                GameId(0),
                &q_eco,
                Cancellation::default()
            ))
            .is_err(),
            "{label}: record_witnesses must fail"
        );
        assert!(
            db.read(&cancel, |s| OpeningStatisticsTrait::opening_statistics(
                s, &q_eco, &e4_pos
            ))
            .is_err(),
            "{label}: opening_statistics must fail"
        );
        assert!(
            db.read(&cancel, |s| OpeningRowsTrait::opening_rows(
                s, &q_eco, &e4_pos, &req
            ))
            .is_err(),
            "{label}: opening_rows must fail"
        );
        assert!(
            db.read(&cancel, |s| OpeningCount::opening_count(s, &q_eco, &e4_pos))
                .is_err(),
            "{label}: opening_count must fail"
        );
        assert!(
            db.read(&cancel, |s| PreparedOpeningExplorer::prepare_opening(
                s,
                &q_eco,
                &e4_pos,
                OpeningPreparationLimits::default()
            ))
            .is_err(),
            "{label}: prepare_opening must fail"
        );
        assert!(
            db.lookup_hot_tree(&e4_pos).is_err(),
            "{label}: lookup_hot_tree must fail"
        );
    };

    // 1. Same-size in-place edit (A00 -> B00) invalidates EVERY public path
    let (db, _) = DiskIndexedPgnDatabase::open_or_build(&p, &idx, &cfg, &cancel).unwrap();
    assert!(db.lookup_hot_tree(&e4_pos).unwrap().is_some());
    {
        let mut f = OpenOptions::new().write(true).open(&p).unwrap();
        let off = orig.windows(3).position(|w| w == b"A00").unwrap();
        f.seek(SeekFrom::Start(off as u64)).unwrap();
        f.write_all(b"B").unwrap();
        f.sync_all().unwrap();
    }
    assert_all_paths_err(&db, "same-size-edit");
    // Atomic rebuild via open_or_build recovers cleanly without touching the source
    let expected_b00 = fs::read(&p).unwrap();
    let (rebuilt, built) = DiskIndexedPgnDatabase::open_or_build(&p, &idx, &cfg, &cancel).unwrap();
    assert!(built.is_some());
    assert_eq!(fs::read(&p).unwrap(), expected_b00);
    assert_eq!(
        rebuilt
            .read(&cancel, |s| SearchCount::query_count(s, &q_eco))
            .unwrap(),
        0
    );

    // 2. Extension (appending a second game in-place) invalidates EVERY public path
    fs::write(&p, orig).unwrap();
    let (db_ext, _) = DiskIndexedPgnDatabase::open_or_build(&p, &idx, &cfg, &cancel).unwrap();
    {
        let mut f = OpenOptions::new().append(true).open(&p).unwrap();
        f.write_all(b"\n[Event \"S2\"]\n[ECO \"C00\"]\n[Result \"*\"]\n\n1. d4 *\n")
            .unwrap();
        f.sync_all().unwrap();
    }
    assert_all_paths_err(&db_ext, "extension");

    // 3. Truncation in-place invalidates EVERY public path
    fs::write(&p, orig).unwrap();
    let (db_trunc, _) = DiskIndexedPgnDatabase::open_or_build(&p, &idx, &cfg, &cancel).unwrap();
    {
        let f = OpenOptions::new().write(true).open(&p).unwrap();
        f.set_len(12).unwrap();
        f.sync_all().unwrap();
    }
    assert_all_paths_err(&db_trunc, "truncation");

    // 4. Mid-session same-size in-place edit inside an ACTIVE `db.read(|s| ...)` session!
    fs::write(&p, orig).unwrap();
    let (db_mid, _) = DiskIndexedPgnDatabase::open_or_build(&p, &idx, &cfg, &cancel).unwrap();
    let mid_res = db_mid.read(&cancel, |s| {
        let first = SearchCount::query_count(s, &q_eco)?;
        assert_eq!(first, 1);
        let prep = PreparedOpeningExplorer::prepare_opening(
            s,
            &q_eco,
            &e4_pos,
            OpeningPreparationLimits::default(),
        )?;
        assert_eq!(s.prepared_opening_count(&prep)?, 1);

        // Mutate source in-place while the session & prepared handle are live
        let mut f = OpenOptions::new().write(true).open(&p).unwrap();
        let off = orig.windows(3).position(|w| w == b"A00").unwrap();
        f.seek(SeekFrom::Start(off as u64)).unwrap();
        f.write_all(b"B").unwrap();
        f.sync_all().unwrap();

        // Subsequent queries in the SAME active session MUST fail closed!
        assert!(SearchCount::query_count(s, &q_eco).is_err());
        assert!(s.browse(Eligibility::Games, &req).is_err());
        assert!(s.prepared_opening_count(&prep).is_err());
        assert!(s.prepared_opening_statistics(&prep).is_err());
        assert!(
            s.prepared_opening_rows(&prep, &q_eco, &e4_pos, &req)
                .is_err()
        );
        Ok(())
    });
    assert!(
        mid_res.is_err(),
        "read() exit check must also reject mid-session mutation"
    );

    // 5. Large-file (>512 KiB, Sampled seal path) same-size in-place edit is also caught!
    let large_pgn = dir.join("large.pgn");
    let large_idx = default_sidecar_path(&large_pgn);
    let large_bytes = build_fixture_pgn(2_400); // ~680 KiB (> 512 KiB INLINE_VERIFY_MAX_BYTES)
    assert!(large_bytes.len() > 512 * 1024);
    fs::write(&large_pgn, &large_bytes).unwrap();
    let (db_large, _) =
        DiskIndexedPgnDatabase::open_or_build(&large_pgn, &large_idx, &cfg, &cancel).unwrap();
    let q_c65 = Query::new(Expr::atom(RecordAtom::Metadata(MetadataAtom::Text {
        field: TextField::Eco,
        mode: TextMatch::Exact,
        value: "C65".into(),
    })));
    assert_eq!(
        db_large
            .read(&cancel, |s| SearchCount::query_count(s, &q_c65))
            .unwrap(),
        600
    );
    {
        // Mutate an interior byte far from head/mid/tail windows (around 25% offset)
        let quarter = large_bytes.len() / 4;
        let off = quarter
            + large_bytes[quarter..]
                .windows(3)
                .position(|w| w == b"C65")
                .unwrap();
        let mut f = OpenOptions::new().write(true).open(&large_pgn).unwrap();
        f.seek(SeekFrom::Start(off as u64)).unwrap();
        f.write_all(b"D").unwrap();
        f.sync_all().unwrap();
    }
    assert!(
        db_large
            .read(&cancel, |s| SearchCount::query_count(s, &q_c65))
            .is_err(),
        "same-size edit on >512 KiB file must invalidate metadata-only query"
    );

    let _ = fs::remove_dir_all(&dir);
}
#[test]
#[cfg(unix)]
fn independent_stamp_preserving_interior_write_under_4mib() {
    let dir = temp_dir("stamp-preserve-600k");
    let p = dir.join("source.pgn");
    let link = dir.join("linked.pgn");
    let idx = default_sidecar_path(&p);
    let record = b"[Event \"R\"]\n[ECO \"B00\"]\n[Result \"*\"]\n\n1. e4 *\n\n";
    let n = 14000usize;
    let target = 3500usize;
    let mut bytes = record.repeat(n);
    let off = target * record.len() + record.windows(3).position(|x| x == b"B00").unwrap();
    bytes[off] = b'A';
    assert!(bytes.len() > 512 * 1024 && bytes.len() < 4 * 1024 * 1024);
    fs::write(&p, &bytes).unwrap();
    let original_time = std::time::SystemTime::now() - std::time::Duration::from_secs(120);
    OpenOptions::new()
        .write(true)
        .open(&p)
        .unwrap()
        .set_modified(original_time)
        .unwrap();
    let c = Cancel::default();
    let (db, _) =
        DiskIndexedPgnDatabase::open_or_build(&p, &idx, &DiskIndexConfig::default(), &c).unwrap();
    let q = Query::new(Expr::atom(RecordAtom::Metadata(MetadataAtom::Text {
        field: TextField::Eco,
        mode: TextMatch::Exact,
        value: "A00".into(),
    })));
    assert_eq!(db.read(&c, |s| SearchCount::query_count(s, &q)).unwrap(), 1);
    fs::hard_link(&p, &link).unwrap();
    let mut f = OpenOptions::new().write(true).open(&link).unwrap();
    f.seek(SeekFrom::Start(off as u64)).unwrap();
    f.write_all(b"B").unwrap();
    f.sync_all().unwrap();
    f.set_modified(original_time).unwrap();
    f.sync_all().unwrap();
    drop(f);
    let old = db.read(&c, |s| SearchCount::query_count(s, &q));
    let direct = db.read(&c, |s| s.read_record(GameId(target as u64), &mut ()));
    let fresh =
        PgnDatabase::from_bytes_with_config(fs::read(&p).unwrap(), DriverIngestConfig::compact())
            .unwrap();
    let actual = fresh.read(&c, |s| SearchCount::query_count(s, &q)).unwrap();
    println!(
        "len={} offset={off} old_count={old:?} record_error={} actual={actual}",
        bytes.len(),
        direct.is_err()
    );
    fs::remove_dir_all(dir).unwrap();
    assert!(
        old.is_err(),
        "same-length time-preserving write under 4 MiB not detected"
    );
}

/// An unlink is not proof of immutable bytes. Verify once before accepting the
/// new stamp; after acceptance, a subsequent write to the old still-open inode
/// must not be concealed by the original link-count transition.
#[test]
#[cfg(unix)]
fn atomic_replacement_revalidates_and_rebaselines_large_pinned_source() {
    for verify_before_edit in [false, true] {
        let dir = temp_dir(if verify_before_edit {
            "rebaseline-after-unlink"
        } else {
            "edit-during-unlink"
        });
        let p = dir.join("source.pgn");
        let replacement = dir.join("replacement.pgn");
        let idx = default_sidecar_path(&p);
        let record = b"[Event \"R\"]\n[ECO \"B00\"]\n[Result \"*\"]\n\n1. e4 *\n\n";
        let mut bytes = record.repeat(14_000);
        let offset = 3500 * record.len() + record.windows(3).position(|w| w == b"B00").unwrap();
        bytes[offset] = b'A';
        fs::write(&p, &bytes).unwrap();
        let original_time = std::time::SystemTime::now() - std::time::Duration::from_secs(120);
        let mut old_writer = OpenOptions::new().write(true).open(&p).unwrap();
        old_writer.set_modified(original_time).unwrap();
        let cancel = Cancel::default();
        let (db, _) =
            DiskIndexedPgnDatabase::open_or_build(&p, &idx, &DiskIndexConfig::default(), &cancel)
                .unwrap();
        let clone = db.clone();
        let q = Query::new(Expr::atom(RecordAtom::Metadata(MetadataAtom::Text {
            field: TextField::Eco,
            mode: TextMatch::Exact,
            value: "A00".into(),
        })));
        assert_eq!(
            db.read(&cancel, |s| SearchCount::query_count(s, &q))
                .unwrap(),
            1
        );
        fs::write(&replacement, record).unwrap();
        fs::rename(&replacement, &p).unwrap();
        if verify_before_edit {
            assert_eq!(
                db.read(&cancel, |s| SearchCount::query_count(s, &q))
                    .unwrap(),
                1
            );
            // The shared stamp must be accepted by a second database handle.
            assert_eq!(
                clone
                    .read(&cancel, |s| SearchCount::query_count(s, &q))
                    .unwrap(),
                1
            );
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
        old_writer.seek(SeekFrom::Start(offset as u64)).unwrap();
        old_writer.write_all(b"B").unwrap();
        old_writer.sync_all().unwrap();
        old_writer.set_modified(original_time).unwrap();
        old_writer.sync_all().unwrap();
        assert!(
            db.read(&cancel, |s| SearchCount::query_count(s, &q))
                .is_err()
        );
        assert!(
            clone
                .read(&cancel, |s| SearchCount::query_count(s, &q))
                .is_err()
        );
        fs::remove_dir_all(dir).unwrap();
    }
}

/// On platforms without exposed inode change-time, <=4 MiB requires a full
/// fast-hash rather than trusting restored last-write time plus samples.
#[test]
fn time_preserving_interior_write_without_link_change_under_4mib() {
    let dir = temp_dir("same-mtime-no-links");
    let p = dir.join("source.pgn");
    let idx = default_sidecar_path(&p);
    let record = b"[Event \"R\"]\n[ECO \"B00\"]\n[Result \"*\"]\n\n1. e4 *\n\n";
    let mut bytes = record.repeat(14_000);
    let offset = 3500 * record.len() + record.windows(3).position(|w| w == b"B00").unwrap();
    bytes[offset] = b'A';
    fs::write(&p, &bytes).unwrap();
    let original_time = std::time::SystemTime::now() - std::time::Duration::from_secs(120);
    let mut writer = OpenOptions::new().write(true).open(&p).unwrap();
    writer.set_modified(original_time).unwrap();
    let cancel = Cancel::default();
    let (db, _) =
        DiskIndexedPgnDatabase::open_or_build(&p, &idx, &DiskIndexConfig::default(), &cancel)
            .unwrap();
    let q = Query::new(Expr::atom(RecordAtom::Metadata(MetadataAtom::Text {
        field: TextField::Eco,
        mode: TextMatch::Exact,
        value: "A00".into(),
    })));
    assert_eq!(
        db.read(&cancel, |s| SearchCount::query_count(s, &q))
            .unwrap(),
        1
    );
    writer.seek(SeekFrom::Start(offset as u64)).unwrap();
    writer.write_all(b"B").unwrap();
    writer.sync_all().unwrap();
    writer.set_modified(original_time).unwrap();
    writer.sync_all().unwrap();
    drop(writer);
    assert!(
        db.read(&cancel, |s| SearchCount::query_count(s, &q))
            .is_err()
    );
    drop(db);
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn tolerant_castling_index_and_resident_canonical_agree() {
    use pgnvault_core::{CanonicalWriter, CanonicalWriterConfig, RecordId};
    let dir = temp_dir("castling-alias");
    let pgn = b"[Event \"Castle\"]\n[Result \"*\"]\n\n1. e4 e5 2. Nf3 Nc6 3. Bb5 Nf6 4. 0-0 *";
    let mut replay = ReplayConfig::compact();
    replay.parse_options.parse_mode = ParseMode::Tolerant;
    let cancel = Cancel::default();
    let mut canonical = Vec::new();
    CanonicalWriter::new(CanonicalWriterConfig::default())
        .write_record_from_source(pgn, 0, RecordId(0), &replay, &mut canonical)
        .unwrap();
    assert!(String::from_utf8_lossy(&canonical).contains("O-O"));
    assert!(!String::from_utf8_lossy(&canonical).contains("0-0"));
    let db = PgnDatabase::from_bytes(pgn.to_vec(), replay.clone()).unwrap();
    let canon_db = PgnDatabase::from_bytes(canonical, ReplayConfig::compact()).unwrap();
    assert_eq!(db.len(), 1);
    let path = dir.join("alias.pgn");
    let sidecar = dir.join("alias.pvidx");
    fs::write(&path, pgn).unwrap();
    let cfg = DiskIndexConfig {
        replay_config: replay.clone(),
        ..DiskIndexConfig::default()
    };
    build_disk_index(&path, &sidecar, &cfg, &cancel).unwrap();
    let disk = DiskIndexedPgnDatabase::open(&path, &sidecar, replay.clone(), &cancel).unwrap();
    assert_eq!(disk.len(), 1);
    let pos = ExactPosition::from_board(&board_after(&[
        "e4", "e5", "Nf3", "Nc6", "Bb5", "Nf6", "O-O",
    ]));
    // Exact position search must see the legal castling move, including disk postings.
    let query = Query::new(Expr::atom(RecordAtom::Exists(
        PositionSearch::new(
            Expr::atom(BoardAtom::Exact(pos)),
            Window::new(1, 10, 1, MoveNumbering::Fen, VariationScope::Mainline).unwrap(),
        )
        .unwrap(),
    )));
    let expected = canon_db
        .read(&cancel, |s| SearchCount::query_count(s, &query))
        .unwrap();
    assert_eq!(expected, 1);
    assert_eq!(
        db.read(&cancel, |s| SearchCount::query_count(s, &query))
            .unwrap(),
        expected
    );
    assert_eq!(
        disk.read(&cancel, |s| SearchCount::query_count(s, &query))
            .unwrap(),
        expected
    );
    assert!(matches!(
        DiskIndexedPgnDatabase::open(&path, &sidecar, ReplayConfig::compact(), &cancel),
        Err(DiskIndexError::ConfigMismatch)
    ));
    fs::remove_dir_all(dir).unwrap();
}
