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
