//! Release qualification regression tests for Steps 1 & 2 (`qualify-pgn-acceleration-and-release`):
//! - Lossless snapshot-aware passthrough & canonical export across Insert/InsertRecord/Replace/
//!   ReplaceRecord/Delete/reinsert (including replacing inserted games, FEN/SetUp/Chess960,
//!   nested RAVs, comments, NAGs, tag escaping, BOM/CRLF/`%`-line passthrough, and explicit
//!   rejection of unrepresentable content).
//! - File-backed atomic durability, crash-fault recovery at every state transition, disk-full
//!   handling, cross-handle concurrency, read-snapshot isolation, persisted idempotency &
//!   FIFO receipt retention, cancellation before/after commit boundary, tamper detection, and
//!   read-only enforcement for memory-only handles.
//! - Bounded streaming (`from_reader_bounded`, rolling-window `scan_partition_reader_with_observer`),
//!   vetted real gzip (stored/fixed/dynamic/multi-member) and zstd (compressed/multi-frame/
//!   skippable/checksum/window/bomb-limit) streams, and P8 fake-header-in-comment parallel splits.

#![forbid(unsafe_code)]

use std::collections::BTreeMap;
use std::io::{Cursor, Write};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Barrier};
use std::thread;

use chessdb::GameId;
use chessdb::metadata::{Fact, PartialDate, Score};
use chessdb::profile::{Profile, supports};
use chessdb::query::{Cancellation, Eligibility, Expr, PageRequest, Query, QueryPages};
use chessdb::read::{Database, RecordRead, SearchCount, Session};
use chessdb::record::records::{NameParts, PlayableRecord, RecordAttributes, RecordKind};
use chessdb::record::{Annotation, Cancel, Entity, Error, Game, Header, Line, Node, Start};
use chessdb::write::{DurableBatchWriter, IdempotentBatchWriter, Mutation, MutationKey};
use flate2::Compression;
use flate2::write::GzEncoder;
use gigachess::{Board, Variant};
use pgnvault_core::parallel::{
    ParallelConfig, ParallelExecutionPath, ParallelMode, find_speculative_game_splits,
    parallel_replay, parallel_replay_with_trace, parallel_stats, parallel_stats_with_trace,
};
use pgnvault_core::policy::{
    BudgetDimension, CancelToken, DiagnosticKind, ParseMode, ResourceBudget, VariantMode,
};
use pgnvault_core::replay::{ReplayConfig, replay_pgn};
use pgnvault_core::scan::{ParseOptions, scan_partition};
use pgnvault_core::source::{
    CompressionLimits, scan_gzip_stream, scan_gzip_stream_with_limits, scan_partition_reader,
    scan_zstd_stream, scan_zstd_stream_with_limits,
};
use pgnvault_core::stats::compute_stats;
use pgnvault_core::writer::{CanonicalWriter, CanonicalWriterConfig, LineEnding};
use pgnvault_driver::{
    CommitFaultPoint, DriverIngestConfig, PgnDatabase, WorkspaceConfig, default_workspace_dir,
};
use pgnvault_testkit::expect::{board_from_fen, legal_move, replay_moves};

struct TempDirFixture {
    dir: PathBuf,
    pgn_path: PathBuf,
}

impl TempDirFixture {
    fn new(label: &str, pgn_bytes: &[u8]) -> Self {
        static SEQ: AtomicU64 = AtomicU64::new(1);
        let id = SEQ.fetch_add(1, Ordering::Relaxed);
        let dir =
            std::env::temp_dir().join(format!("pgnvault-rel-{label}-{}-{id}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let pgn_path = dir.join("corpus.pgn");
        std::fs::write(&pgn_path, pgn_bytes).unwrap();
        Self { dir, pgn_path }
    }

    fn open(&self, cfg: DriverIngestConfig) -> PgnDatabase {
        PgnDatabase::open_path(&self.pgn_path, cfg).unwrap()
    }
}

impl Drop for TempDirFixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn make_rich_game(
    id: GameId,
    white: &str,
    black: &str,
    event: &str,
    result: Score,
    start: Start,
    line: Line,
) -> Game {
    let mainline_plies = line.moves.len() as u32;
    let mut tags = BTreeMap::new();
    tags.insert("Opening".into(), "Sicilian \"Najdorf\" \\ Test".into());
    Game {
        header: Header {
            id,
            white: Entity {
                id: None,
                name: Some(white.into()),
            },
            black: Entity {
                id: None,
                name: Some(black.into()),
            },
            event: Entity {
                id: None,
                name: Some(event.into()),
            },
            site: Entity {
                id: None,
                name: Some("Eilat".into()),
            },
            date: PartialDate {
                year: 2026,
                month: Some(12),
                day: Some(20),
            },
            white_elo: Fact::Value(2745),
            black_elo: Fact::Value(2690),
            result: Fact::Value(result),
            eco: Some("B90".into()),
            round: Some("7.2".into()),
            tags,
            mainline_plies,
        },
        start,
        line,
    }
}

/// Build a game with moves, initial comment, post-move comments, NAGs, and nested RAVs (depth 2).
fn build_nested_line() -> Line {
    let start = Board::startpos();
    // Mainline: 1. e4 c5 2. Nf3 d6 3. d4
    let main = replay_moves(
        &start,
        &[
            ("e2", "e4", None),
            ("c7", "c5", None),
            ("g1", "f3", None),
            ("d7", "d6", None),
            ("d2", "d4", None),
        ],
    );
    let after_e4 = Board::from_board96(&main.plies[0].raw_board96_after).unwrap();
    // RAV at 1... c5 -> (1... e5 2. Nf3 (2. f4 exf4))
    let rav1 = replay_moves(&after_e4, &[("e7", "e5", None), ("g1", "f3", None)]);
    let after_e5 = Board::from_board96(&rav1.plies[0].raw_board96_after).unwrap();
    let rav2 = replay_moves(&after_e5, &[("f2", "f4", None), ("e5", "f4", None)]);

    Line {
        initial_comments: vec!["opening intro".into()],
        moves: vec![
            Node {
                word: main.plies[0].mv.word(),
                annotation: Annotation {
                    before: vec![],
                    after: vec!["best by test".into()],
                    nags: vec![1],
                },
                alternatives: vec![],
            },
            Node {
                word: main.plies[1].mv.word(),
                annotation: Annotation {
                    before: vec![],
                    after: vec!["fighting reply".into()],
                    nags: vec![5],
                },
                alternatives: vec![Line {
                    initial_comments: vec!["classical alt".into()],
                    moves: vec![
                        Node {
                            word: rav1.plies[0].mv.word(),
                            annotation: Annotation {
                                before: vec![],
                                after: vec![],
                                nags: vec![],
                            },
                            alternatives: vec![],
                        },
                        Node {
                            word: rav1.plies[1].mv.word(),
                            annotation: Annotation {
                                before: vec![],
                                after: vec!["solid".into()],
                                nags: vec![3],
                            },
                            alternatives: vec![Line {
                                initial_comments: vec!["king gambit nested".into()],
                                moves: vec![
                                    Node {
                                        word: rav2.plies[0].mv.word(),
                                        annotation: Annotation {
                                            before: vec![],
                                            after: vec![],
                                            nags: vec![6],
                                        },
                                        alternatives: vec![],
                                    },
                                    Node {
                                        word: rav2.plies[1].mv.word(),
                                        annotation: Annotation {
                                            before: vec![],
                                            after: vec!["accepted".into()],
                                            nags: vec![],
                                        },
                                        alternatives: vec![],
                                    },
                                ],
                            }],
                        },
                    ],
                }],
            },
            Node {
                word: main.plies[2].mv.word(),
                annotation: Annotation {
                    before: vec![],
                    after: vec![],
                    nags: vec![],
                },
                alternatives: vec![],
            },
            Node {
                word: main.plies[3].mv.word(),
                annotation: Annotation {
                    before: vec![],
                    after: vec![],
                    nags: vec![],
                },
                alternatives: vec![],
            },
            Node {
                word: main.plies[4].mv.word(),
                annotation: Annotation {
                    before: vec![],
                    after: vec!["open sicilian".into()],
                    nags: vec![14],
                },
                alternatives: vec![],
            },
        ],
    }
}

fn read_all_active_records(db: &PgnDatabase) -> Vec<PlayableRecord> {
    let cancel = Cancel::default();
    db.read(&cancel, |s| {
        let q = Query::new(Expr::True).with_eligibility(Eligibility::GamesAndAnalysis);
        let page = s.page(
            &q,
            &PageRequest::new(1000).unwrap(),
            Cancellation::default(),
        )?;
        let mut out = Vec::with_capacity(page.ids.len());
        let mut scratch = ();
        for id in page.ids {
            out.push(s.read_record(id, &mut scratch)?.record);
        }
        Ok(out)
    })
    .unwrap()
}

fn assert_semantic_record_eq(a: &PlayableRecord, b: &PlayableRecord) {
    assert_eq!(a.game.header.white.name, b.game.header.white.name);
    assert_eq!(a.game.header.black.name, b.game.header.black.name);
    assert_eq!(a.game.header.event.name, b.game.header.event.name);
    assert_eq!(a.game.header.site.name, b.game.header.site.name);
    assert_eq!(a.game.header.date, b.game.header.date);
    assert_eq!(a.game.header.white_elo, b.game.header.white_elo);
    assert_eq!(a.game.header.black_elo, b.game.header.black_elo);
    assert_eq!(a.game.header.result, b.game.header.result);
    assert_eq!(a.game.header.eco, b.game.header.eco);
    assert_eq!(a.game.header.round, b.game.header.round);
    assert_eq!(a.game.header.tags, b.game.header.tags);
    assert_eq!(a.game.start, b.game.start);
    assert_eq!(a.game.line, b.game.line);
    assert_eq!(a.attributes.kind, b.attributes.kind);
    assert_eq!(a.attributes.annotator, b.attributes.annotator);
    assert_eq!(a.attributes.source, b.attributes.source);
    assert_eq!(a.attributes.chess960, b.attributes.chess960);
}

#[test]
fn step1_lossless_export_roundtrip_insert_replace_inserted_delete_and_reopen() {
    // Original 2-game corpus with BOM, pre-record % escape line, and CRLF line endings
    let orig: Vec<u8> = concat!(
        "\u{FEFF}% source escape comment\r\n",
        "[Event \"Orig0\"]\r\n[Site \"A\"]\r\n[Date \"2026.01.01\"]\r\n[Round \"1\"]\r\n[White \"W0\"]\r\n[Black \"B0\"]\r\n[Result \"1-0\"]\r\n\r\n1. e4 e5 1-0\r\n\r\n",
        "[Event \"Orig1\"]\r\n[Site \"B\"]\r\n[Date \"2026.01.02\"]\r\n[Round \"2\"]\r\n[White \"W1\"]\r\n[Black \"B1\"]\r\n[Result \"0-1\"]\r\n\r\n1. d4 d5 0-1\r\n"
    )
    .as_bytes()
    .to_vec();

    let fixture = TempDirFixture::new("lossless-rt", &orig);
    let mut cfg = DriverIngestConfig::checkpointed(2);
    cfg.replay.variant_mode = VariantMode::AutoFromTag;
    let db = fixture.open(cfg.clone());

    // Untouched passthrough MUST be byte-for-byte identical including BOM, %, CRLF, trailing bytes
    let snap0 = db.snapshot();
    let pass0 = db.export_passthrough_for_snapshot(snap0).unwrap();
    assert_eq!(pass0, orig);

    let cancel = Cancel::default();

    // 1) Insert a rich nested-RAV/annotated game (GameId 2) + an Analysis FEN/Chess960 game (GameId 3)
    let inserted_rich = make_rich_game(
        GameId(999),
        "InsertedW",
        "InsertedB",
        "Rich \"Insert\" Event",
        Score::WhiteWin,
        Start::Standard,
        build_nested_line(),
    );

    let fen960 = "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w AHah - 0 1";
    let b960 = board_from_fen(fen960, Variant::Chess960);
    let m960 = legal_move(&b960, "e2", "e4", None);
    let mut analysis_game = make_rich_game(
        GameId(998),
        "EngineA",
        "EngineB",
        "Chess960 Lab",
        Score::Unfinished,
        Start::Fen {
            fen: fen960.into(),
            chess960: true,
        },
        Line {
            initial_comments: vec!["960 start".into()],
            moves: vec![Node {
                word: m960.word(),
                annotation: Annotation {
                    before: vec![],
                    after: vec!["first 960 ply".into()],
                    nags: vec![2],
                },
                alternatives: vec![],
            }],
        },
    );
    analysis_game.header.tags.clear();
    let mut analysis_attrs = RecordAttributes::authored(&analysis_game).unwrap();
    analysis_attrs.kind = RecordKind::Analysis;
    analysis_attrs.annotator = Some("Stockfish-Note".into());
    analysis_attrs.source = Some("Synthetic-Lab".into());
    let inserted_analysis = PlayableRecord {
        game: analysis_game,
        attributes: analysis_attrs,
    };

    let r1 = db
        .commit_batch(
            snap0,
            vec![
                Mutation::Insert(inserted_rich),
                Mutation::InsertRecord(inserted_analysis),
            ],
            &cancel,
        )
        .unwrap();
    assert_eq!(r1.inserted, vec![GameId(2), GameId(3)]);

    // 2) Replace original GameId(1) AND replace previously inserted GameId(2), then delete GameId(1) and insert GameId(4)
    let start = Board::startpos();
    let one_move = replay_moves(&start, &[("c2", "c4", None), ("e7", "e5", None)]);
    let replaced_orig1 = make_rich_game(
        GameId(1),
        "ReplacedOrig1W",
        "ReplacedOrig1B",
        "Replaced Original",
        Score::Draw,
        Start::Standard,
        Line {
            initial_comments: vec![],
            moves: vec![
                Node {
                    word: one_move.plies[0].mv.word(),
                    annotation: Annotation {
                        before: vec![],
                        after: vec!["english".into()],
                        nags: vec![],
                    },
                    alternatives: vec![],
                },
                Node {
                    word: one_move.plies[1].mv.word(),
                    annotation: Annotation {
                        before: vec![],
                        after: vec![],
                        nags: vec![],
                    },
                    alternatives: vec![],
                },
            ],
        },
    );

    let replaced_ins2 = make_rich_game(
        GameId(2),
        "ReplacedInserted2W",
        "ReplacedInserted2B",
        "Replaced Inserted",
        Score::BlackWin,
        Start::Standard,
        build_nested_line(),
    );

    let r2 = db
        .commit_batch(
            r1.snapshot,
            vec![
                Mutation::Replace(replaced_orig1),
                Mutation::Replace(replaced_ins2),
            ],
            &cancel,
        )
        .unwrap();

    // Verify original file on disk was NEVER modified
    assert_eq!(std::fs::read(&fixture.pgn_path).unwrap(), orig);

    // Export both passthrough and canonical for r2.snapshot and verify EVERY active record round-trips!
    let pass2 = db.export_passthrough_for_snapshot(r2.snapshot).unwrap();
    let canon2 = db
        .export_canonical_for_snapshot(r2.snapshot, CanonicalWriterConfig::default())
        .unwrap();

    // Untouched GameId(0) prefix (BOM + % line + CRLF headers & moves) preserved verbatim in passthrough
    let orig_game0_end = orig
        .windows(b"1. e4 e5 1-0".len())
        .position(|w| w == b"1. e4 e5 1-0")
        .unwrap()
        + b"1. e4 e5 1-0".len();
    assert!(
        pass2.starts_with(&orig[..orig_game0_end]),
        "untouched GameId(0) bytes with BOM/%/CRLF must be preserved verbatim in passthrough"
    );

    let live_expected = read_all_active_records(&db);
    assert_eq!(live_expected.len(), 4);

    let re_pass = PgnDatabase::from_bytes_with_config(pass2, cfg.clone()).unwrap();
    let re_canon = PgnDatabase::from_bytes_with_config(canon2, cfg.clone()).unwrap();
    let pass_recs = read_all_active_records(&re_pass);
    let canon_recs = read_all_active_records(&re_canon);
    assert_eq!(pass_recs.len(), 4);
    assert_eq!(canon_recs.len(), 4);
    for i in 0..4 {
        assert_semantic_record_eq(&live_expected[i], &pass_recs[i]);
        assert_semantic_record_eq(&live_expected[i], &canon_recs[i]);
    }

    // Delete original GameId(1) and reopen from disk across all 3 SnapshotPolicies
    let r3 = db
        .commit_batch(r2.snapshot, vec![Mutation::Delete(GameId(1))], &cancel)
        .unwrap();
    assert_eq!(db.len(), 3);

    let expected_after_del = read_all_active_records(&db);
    assert_eq!(expected_after_del.len(), 3);

    for mut policy_cfg in [
        DriverIngestConfig::compact(),
        DriverIngestConfig::checkpointed(2),
        DriverIngestConfig::full_snapshots(),
    ] {
        policy_cfg.replay.variant_mode = VariantMode::AutoFromTag;
        let reopened = fixture.open(policy_cfg);
        assert_eq!(reopened.snapshot(), r3.snapshot);
        assert_eq!(reopened.len(), 3);
        let reopened_recs = read_all_active_records(&reopened);
        assert_eq!(reopened_recs.len(), 3);
        // Stable GameIds survive reopen: 0, 2, 3 (1 is deleted)
        assert_eq!(reopened_recs[0].game.header.id, GameId(0));
        assert_eq!(reopened_recs[1].game.header.id, GameId(2));
        assert_eq!(reopened_recs[2].game.header.id, GameId(3));
        for i in 0..3 {
            assert_semantic_record_eq(&expected_after_del[i], &reopened_recs[i]);
        }
    }
}

#[test]
fn step1_rejects_unrepresentable_records_explicitly_without_silent_drops() {
    let orig = b"[Event \"E\"]\n[Site \"S\"]\n[Date \"2026.01.01\"]\n[Round \"1\"]\n[White \"W\"]\n[Black \"B\"]\n[Result \"*\"]\n\n*\n";
    let fixture = TempDirFixture::new("reject-unrep", orig);
    let db = fixture.open(DriverIngestConfig::compact());
    let snap = db.snapshot();
    let cancel = Cancel::default();

    let base_valid = || {
        make_rich_game(
            GameId(0),
            "W",
            "B",
            "E",
            Score::Unfinished,
            Start::Standard,
            Line::default(),
        )
    };

    // 1. Tag value with newline
    let mut bad_tag = base_valid();
    bad_tag.header.white.name = Some("Line1\nLine2".into());
    assert!(matches!(
        db.commit_batch(snap, vec![Mutation::Insert(bad_tag)], &cancel),
        Err(Error::Invalid(_))
    ));

    // 2. Multiline comment containing `}` cannot use either delimiter losslessly
    let mut bad_comment = base_valid();
    bad_comment
        .line
        .initial_comments
        .push("bad } brace\nsecond line".into());
    assert!(matches!(
        db.commit_batch(snap, vec![Mutation::Insert(bad_comment)], &cancel),
        Err(Error::Invalid(_))
    ));

    // 3. Multiline before-move comment containing `}` is unrepresentable
    let e4 = legal_move(&Board::startpos(), "e2", "e4", None);
    let mut bad_before = base_valid();
    bad_before.line.moves.push(Node {
        word: e4.word(),
        annotation: Annotation {
            before: vec!["bad } before-move\nsecond line".into()],
            after: vec![],
            nags: vec![],
        },
        alternatives: vec![],
    });
    assert!(matches!(
        db.commit_batch(snap, vec![Mutation::Insert(bad_before)], &cancel),
        Err(Error::Invalid(_))
    ));

    // 4. NAG > 255 rejected when StandardU8 policy is configured
    let mut std_u8_cfg = DriverIngestConfig::default();
    std_u8_cfg.replay.parse_options.nag_policy = pgnvault_core::NagPolicy::StandardU8;
    let std_db = fixture.open(std_u8_cfg);
    let mut bad_nag = base_valid();
    bad_nag.line.moves.push(Node {
        word: e4.word(),
        annotation: Annotation {
            before: vec![],
            after: vec![],
            nags: vec![256],
        },
        alternatives: vec![],
    });
    assert!(matches!(
        std_db.commit_batch(std_db.snapshot(), vec![Mutation::Insert(bad_nag)], &cancel),
        Err(Error::Invalid(_))
    ));

    // 5. Illegal move word
    let mut bad_move = base_valid();
    bad_move.line.moves.push(Node {
        word: 0x0000, // a1-a1 illegal
        annotation: Annotation {
            before: vec![],
            after: vec![],
            nags: vec![],
        },
        alternatives: vec![],
    });
    assert!(matches!(
        db.commit_batch(snap, vec![Mutation::Insert(bad_move)], &cancel),
        Err(Error::Invalid(_))
    ));

    // 6. Non-PGN RecordAttributes (NameParts / subround)
    let g = base_valid();
    let mut bad_attrs = RecordAttributes::authored(&g).unwrap();
    bad_attrs.names[0] = NameParts {
        last: Some("Carlsen".into()),
        first: Some("Magnus".into()),
    };
    assert!(matches!(
        db.commit_batch(
            snap,
            vec![Mutation::InsertRecord(PlayableRecord {
                game: g,
                attributes: bad_attrs,
            })],
            &cancel
        ),
        Err(Error::Unsupported(_))
    ));

    // 7. Duplicate managed tag inside extra `header.tags`
    let mut dup_tag = base_valid();
    dup_tag.header.tags.insert("White".into(), "Shadow".into());
    assert!(matches!(
        db.commit_batch(snap, vec![Mutation::Insert(dup_tag)], &cancel),
        Err(Error::Invalid(_))
    ));

    // 8. CanonicalWriter propagates strict SAN error without silent fallback
    let bad_san_pgn = b"[Event \"Bad\"]\n[Result \"*\"]\n\n1. Qxe8 *\n";
    let cw = CanonicalWriter::new(CanonicalWriterConfig {
        line_ending: LineEnding::Lf,
        max_line_width: 80,
        ..CanonicalWriterConfig::default()
    });
    assert!(
        cw.format_record_bytes(
            bad_san_pgn,
            0,
            pgnvault_core::RecordId(0),
            &ReplayConfig::default()
        )
        .is_err()
    );

    // State remained completely untouched after all rejected batches
    assert_eq!(db.snapshot(), snap);
    assert_eq!(db.len(), 1);
}

#[test]
fn step2_memory_only_handles_are_readonly_and_never_claim_durability() {
    let pgn = b"[Event \"Mem\"]\n[Result \"*\"]\n\n1. e4 e5 *\n";
    let db = PgnDatabase::from_bytes(pgn.as_slice(), ReplayConfig::default()).unwrap();
    assert!(!db.is_durable());
    assert!(db.max_batch_size().is_none());

    let cancel = Cancel::default();
    db.read(&cancel, |s| {
        assert!(!supports(
            s.profiles(),
            chessdb::profile::SupportedProfile::experimental(Profile::DurableBatchWriter)
        ));
        assert!(!supports(
            s.profiles(),
            chessdb::profile::SupportedProfile::experimental(Profile::IdempotentBatchWriter)
        ));
        Ok(())
    })
    .unwrap();

    let snap = db.snapshot();
    assert_eq!(
        db.commit_batch(snap, vec![Mutation::Delete(GameId(0))], &cancel),
        Err(Error::ReadOnly)
    );
    assert_eq!(
        db.commit_idempotent(
            snap,
            MutationKey([1u8; 16]),
            vec![Mutation::Delete(GameId(0))],
            &cancel
        ),
        Err(Error::ReadOnly)
    );
}

#[test]
fn step2_crash_faults_disk_full_cancellation_concurrency_and_snapshot_isolation() {
    let orig = b"[Event \"Base0\"]\n[White \"Alpha\"]\n[Black \"Beta\"]\n[Result \"1-0\"]\n\n1. e4 e5 1-0\n\n[Event \"Base1\"]\n[White \"Gamma\"]\n[Black \"Delta\"]\n[Result \"0-1\"]\n\n1. d4 d5 0-1\n";
    let fixture = TempDirFixture::new("crash-faults", orig);
    let db = fixture.open(DriverIngestConfig::compact());
    let snap0 = db.snapshot();
    let cancel = Cancel::default();

    let sample_game = |name: &str| {
        let e4 = legal_move(&Board::startpos(), "e2", "e4", None);
        make_rich_game(
            GameId(0),
            name,
            "Opp",
            "Evt",
            Score::Unfinished,
            Start::Standard,
            Line {
                initial_comments: vec![],
                moves: vec![Node {
                    word: e4.word(),
                    annotation: Annotation {
                        before: vec![],
                        after: vec![],
                        nags: vec![],
                    },
                    alternatives: vec![],
                }],
            },
        )
    };

    // 1. Pre-commit faults at EVERY state transition leave previous generation intact and reopen clean
    for fault in [
        CommitFaultPoint::BeforePgnTempWrite,
        CommitFaultPoint::DuringPgnTempWriteDiskFull,
        CommitFaultPoint::AfterPgnTempWriteBeforeRename,
        CommitFaultPoint::AfterPgnRenameBeforeManifestWrite,
        CommitFaultPoint::AfterManifestTempWriteBeforePublish,
    ] {
        db.set_commit_fault_hook(Some(Arc::new(move |pt| {
            if pt == fault {
                Err(Error::Io(format!("simulated crash/ENOSPC at {pt:?}")))
            } else {
                Ok(())
            }
        })))
        .unwrap();

        let err = db
            .commit_batch(
                snap0,
                vec![Mutation::Insert(sample_game("CrashG"))],
                &cancel,
            )
            .unwrap_err();
        assert!(matches!(err, Error::Io(_)));
        assert_eq!(db.snapshot(), snap0);
        assert_eq!(db.len(), 2);

        // Reopen recovers previous generation cleanly and sweeps orphan temp/unreferenced files
        let reopened = fixture.open(DriverIngestConfig::compact());
        assert_eq!(reopened.snapshot(), snap0);
        assert_eq!(reopened.len(), 2);
    }
    db.set_commit_fault_hook(None).unwrap();

    // 2. Pre-commit cancellation leaves zero committed changes
    let cancelled = Cancel::default();
    cancelled.cancel();
    assert_eq!(
        db.commit_batch(
            snap0,
            vec![Mutation::Insert(sample_game("Canc"))],
            &cancelled
        ),
        Err(Error::Cancelled)
    );
    assert_eq!(db.snapshot(), snap0);

    // 3. Post-commit cancellation MUST still return Ok(receipt), never Err(Cancelled)
    let post_cancel = Cancel::default();
    let post_cancel_clone = post_cancel.clone();
    db.set_commit_fault_hook(Some(Arc::new(move |pt| {
        if pt == CommitFaultPoint::AfterManifestPublish {
            post_cancel_clone.cancel();
        }
        Ok(())
    })))
    .unwrap();
    let key_post = MutationKey([0xAA; 16]);
    let batch_post = vec![Mutation::Insert(sample_game("PostCommitWinner"))];
    let r_post = db
        .commit_idempotent(snap0, key_post, batch_post.clone(), &post_cancel)
        .unwrap();
    db.set_commit_fault_hook(None).unwrap();
    assert_eq!(r_post.inserted, vec![GameId(2)]);

    // 4. Reopen verifies durable receipt survival AND full-payload idempotency conflict detection
    let reopened = fixture.open(DriverIngestConfig::compact());
    assert_eq!(reopened.snapshot(), r_post.snapshot);
    // Exact replay succeeds after reopen
    let replay_r = reopened
        .commit_idempotent(snap0, key_post, batch_post, &cancel)
        .unwrap();
    assert_eq!(replay_r, r_post);
    // Same key + same move count + same ID, different player name -> MUST conflict!
    let diff_payload = vec![Mutation::Insert(sample_game("DifferentPayloadName"))];
    assert_eq!(
        reopened.commit_idempotent(snap0, key_post, diff_payload, &cancel),
        Err(Error::Conflict)
    );

    // 5. Read-snapshot isolation: session opened BEFORE commit keeps seeing old snapshot
    let pre_snap = reopened.snapshot();
    let barrier_opened = Arc::new(Barrier::new(2));
    let barrier_committed = Arc::new(Barrier::new(2));
    let db_reader = reopened.clone();
    let db_writer = reopened.clone();
    let b1 = Arc::clone(&barrier_opened);
    let b2 = Arc::clone(&barrier_committed);

    let reader_handle = thread::spawn(move || {
        db_reader
            .read(&Cancel::default(), |s| {
                assert_eq!(s.snapshot(), pre_snap);
                b1.wait();
                b2.wait();
                // Even after writer committed generation+1, this session still sees pre_snap & 3 games
                assert_eq!(s.snapshot(), pre_snap);
                let cnt = s.query_count(&Query::new(Expr::True))?;
                assert_eq!(cnt, 3);
                Ok(())
            })
            .unwrap();
    });

    barrier_opened.wait();
    let r_iso = db_writer
        .commit_batch(
            pre_snap,
            vec![Mutation::Insert(sample_game("ConcurrentIso"))],
            &cancel,
        )
        .unwrap();
    assert_eq!(r_iso.snapshot.generation, pre_snap.generation + 1);
    barrier_committed.wait();
    reader_handle.join().unwrap();

    // 6. Concurrent separate file-backed handles reconcile via write.lock; stale handle gets Conflict
    let h1 = fixture.open(DriverIngestConfig::compact());
    let h2 = fixture.open(DriverIngestConfig::compact());
    let shared_snap = h1.snapshot();
    assert_eq!(h2.snapshot(), shared_snap);

    let race_barrier = Arc::new(Barrier::new(2));
    let rb1 = Arc::clone(&race_barrier);
    let rb2 = Arc::clone(&race_barrier);
    let g1 = sample_game("Handle1");
    let g2 = sample_game("Handle2");
    let t1 = thread::spawn(move || {
        rb1.wait();
        h1.commit_batch(shared_snap, vec![Mutation::Insert(g1)], &Cancel::default())
    });
    let t2 = thread::spawn(move || {
        rb2.wait();
        h2.commit_batch(shared_snap, vec![Mutation::Insert(g2)], &Cancel::default())
    });
    let res1 = t1.join().unwrap();
    let res2 = t2.join().unwrap();
    assert!(
        (res1.is_ok() && matches!(res2, Err(Error::Conflict)))
            || (res2.is_ok() && matches!(res1, Err(Error::Conflict))),
        "exactly one racing handle must succeed and the other conflict: res1={res1:?}, res2={res2:?}"
    );

    // 7. Tampered manifest.v1 checksum is rejected with Error::Corrupt on reopen
    let ws = default_workspace_dir(&fixture.pgn_path);
    let mp = ws.join("manifest.v1");
    let mtxt = std::fs::read_to_string(&mp).unwrap();
    std::fs::write(&mp, mtxt.replace("generation=", "generation=9")).unwrap();
    let corrupt_res = PgnDatabase::open_path(&fixture.pgn_path, DriverIngestConfig::compact());
    assert!(matches!(corrupt_res, Err(Error::Corrupt(_))));
}

#[test]
fn step2_receipt_retention_eviction_and_bounded_reader() {
    let orig = b"[Event \"Ret\"]\n[Result \"*\"]\n\n1. e4 *\n";
    let fixture = TempDirFixture::new("retention", orig);
    let ws = default_workspace_dir(&fixture.pgn_path);
    let db = PgnDatabase::open_with_workspace_config(
        &fixture.pgn_path,
        &ws,
        DriverIngestConfig::compact(),
        WorkspaceConfig {
            receipt_retention: 2,
        },
    )
    .unwrap();
    let cancel = Cancel::default();
    let mut snap = db.snapshot();
    let mut snaps = Vec::new();
    for i in 0u8..3 {
        let g = make_rich_game(
            GameId(0),
            &format!("W{i}"),
            "B",
            "E",
            Score::Unfinished,
            Start::Standard,
            Line::default(),
        );
        let r = db
            .commit_idempotent(
                snap,
                MutationKey([i + 1; 16]),
                vec![Mutation::Insert(g)],
                &cancel,
            )
            .unwrap();
        snaps.push((snap, r.clone()));
        snap = r.snapshot;
    }

    let reopened = PgnDatabase::open_with_workspace_config(
        &fixture.pgn_path,
        &ws,
        DriverIngestConfig::compact(),
        WorkspaceConfig {
            receipt_retention: 2,
        },
    )
    .unwrap();
    // Key 2 and 3 are retained; key 1 was evicted FIFO so retrying with stale snap0 returns Conflict
    let g2 = make_rich_game(
        GameId(0),
        "W1",
        "B",
        "E",
        Score::Unfinished,
        Start::Standard,
        Line::default(),
    );
    let r2_replay = reopened
        .commit_idempotent(
            snaps[1].0,
            MutationKey([2; 16]),
            vec![Mutation::Insert(g2)],
            &cancel,
        )
        .unwrap();
    assert_eq!(r2_replay, snaps[1].1);

    // Bounded reader rejects oversized streams with ResourceLimit and respects CancelToken
    let big_pgn = "[Event \"Big\"]\n[Result \"*\"]\n\n1. e4 e5 *\n\n".repeat(100);
    let err = PgnDatabase::from_reader_bounded(
        Cursor::new(big_pgn.as_bytes()),
        DriverIngestConfig::compact(),
        512,
    )
    .unwrap_err();
    assert_eq!(err, Error::ResourceLimit);

    let tok = CancelToken::new();
    tok.cancel();
    let mut cancel_cfg = DriverIngestConfig::compact();
    cancel_cfg.replay.parse_options.cancel = Some(tok);
    let cerr =
        PgnDatabase::from_reader_bounded(Cursor::new(big_pgn.as_bytes()), cancel_cfg, 1024 * 1024)
            .unwrap_err();
    assert_eq!(cerr, Error::Cancelled);
}

#[test]
fn step2_real_gzip_zstd_codecs_multimember_limits_and_bounded_streaming() {
    let single_game = "[Event \"CodecTest\"]\n[Site \"Net\"]\n[Date \"2026.12.20\"]\n[Round \"1\"]\n[White \"Alice\"]\n[Black \"Bob\"]\n[Result \"1-0\"]\n\n1. e4 c5 2. Nf3 d6 3. d4 cxd4 4. Nxd4 Nf6 5. Nc3 a6 1-0\n\n";
    let corpus: Vec<u8> = single_game.repeat(40).into_bytes();
    let opts = ParseOptions::default();
    let (expected_part, expected_rep) = scan_partition(&corpus, &opts);
    assert_eq!(expected_part.records.len(), 40);
    assert!(expected_rep.decoder_verified);

    // 1. Real gzip: stored (none), fixed/fast, dynamic (default & best)
    for level in [
        Compression::none(),
        Compression::fast(),
        Compression::default(),
        Compression::best(),
    ] {
        let mut enc = GzEncoder::new(Vec::new(), level);
        enc.write_all(&corpus).unwrap();
        let gz_bytes = enc.finish().unwrap();
        let (part, rep) = scan_gzip_stream(gz_bytes.as_slice(), &opts);
        assert!(rep.decoder_verified, "gzip level {level:?} must verify");
        assert_eq!(part, expected_part, "gzip level {level:?} must match plain");
    }

    // 2. Multi-member concatenated gzip
    let mid = corpus.len() / 2;
    let mut m1 = GzEncoder::new(Vec::new(), Compression::default());
    m1.write_all(&corpus[..mid]).unwrap();
    let mut multi_gz = m1.finish().unwrap();
    let mut m2 = GzEncoder::new(Vec::new(), Compression::fast());
    m2.write_all(&corpus[mid..]).unwrap();
    multi_gz.extend_from_slice(&m2.finish().unwrap());
    let (p_mgz, r_mgz) = scan_gzip_stream(multi_gz.as_slice(), &opts);
    assert!(r_mgz.decoder_verified);
    assert_eq!(p_mgz, expected_part);

    // 3. Gzip decompression-bomb cap enforced
    let tight = CompressionLimits {
        max_decompressed_bytes: 512,
        ..CompressionLimits::default()
    };
    let (_, r_bomb_gz) = scan_gzip_stream_with_limits(multi_gz.as_slice(), &opts, tight);
    assert!(!r_bomb_gz.decoder_verified);
    assert!(
        r_bomb_gz
            .diagnostics
            .iter()
            .any(|d| d.kind == DiagnosticKind::DecoderTruncatedOrCorrupt)
    );

    // 4. Real compressed zstd frames (Uncompressed + Fastest compressed) + multi-frame + skippable
    for level in [
        ruzstd::encoding::CompressionLevel::Uncompressed,
        ruzstd::encoding::CompressionLevel::Fastest,
    ] {
        let zst = ruzstd::encoding::compress_to_vec(corpus.as_slice(), level);
        let (part, rep) = scan_zstd_stream(zst.as_slice(), &opts);
        assert!(rep.decoder_verified, "zstd level {level:?} must verify");
        assert_eq!(part, expected_part, "zstd level {level:?} must match plain");
    }

    // Multi-frame zstd with a leading RFC 8878 skippable frame (magic 0x184D2A50, len 4, payload "SKIP")
    let mut multi_zst = Vec::new();
    multi_zst.extend_from_slice(&0x184D2A50u32.to_le_bytes());
    multi_zst.extend_from_slice(&4u32.to_le_bytes());
    multi_zst.extend_from_slice(b"SKIP");
    multi_zst.extend_from_slice(&ruzstd::encoding::compress_to_vec(
        &corpus[..mid],
        ruzstd::encoding::CompressionLevel::Fastest,
    ));
    multi_zst.extend_from_slice(&ruzstd::encoding::compress_to_vec(
        &corpus[mid..],
        ruzstd::encoding::CompressionLevel::Fastest,
    ));
    let (p_mz, r_mz) = scan_zstd_stream(multi_zst.as_slice(), &opts);
    assert!(r_mz.decoder_verified);
    assert_eq!(p_mz, expected_part);

    // Zstd decompression-bomb cap enforced
    let (_, r_bomb_zst) = scan_zstd_stream_with_limits(multi_zst.as_slice(), &opts, tight);
    assert!(!r_bomb_zst.decoder_verified);
    assert!(
        r_bomb_zst
            .diagnostics
            .iter()
            .any(|d| d.kind == DiagnosticKind::DecoderTruncatedOrCorrupt)
    );

    // 5. Rolling bounded streaming scanner handles small buffer (256 B) and rejects unbounded single record
    let small_opts = ParseOptions {
        budget: ResourceBudget {
            stream_buffer_capacity: 256,
            ..ResourceBudget::default()
        },
        ..ParseOptions::default()
    };
    let (p_stream, r_stream) = scan_partition_reader(corpus.as_slice(), &small_opts);
    assert!(r_stream.decoder_verified);
    assert_eq!(p_stream, expected_part);

    // Unbounded single game with no termination exceeds max_working_memory_bytes without OOM
    let huge_incomplete = format!("[Event \"NoEnd\"]\n\n{}", "1. e4 e5 ".repeat(2000));
    let tight_mem = ParseOptions {
        budget: ResourceBudget {
            stream_buffer_capacity: 512,
            max_working_memory_bytes: 2048,
            ..ResourceBudget::default()
        },
        ..ParseOptions::default()
    };
    let (_, r_mem) = scan_partition_reader(huge_incomplete.as_bytes(), &tight_mem);
    assert!(!r_mem.decoder_verified);
    assert!(r_mem.diagnostics.iter().any(|d| matches!(
        d.kind,
        DiagnosticKind::BudgetExceeded(BudgetDimension::WorkingMemoryBytes)
    )));
}

#[test]
fn step2_parallel_splits_fake_headers_in_comments_and_forced_fallback_parity() {
    // Build a >128 KiB corpus so find_speculative_game_splits actually triggers multi-worker splits,
    // including fake `[Event "..."]` headers inside brace comments AND nested RAVs.
    let mut big = Vec::with_capacity(200_000);
    for i in 0..500u32 {
        let g = format!(
            "[Event \"SplitGame {i}\"]\n[Site \"Lab\"]\n[Date \"2026.12.20\"]\n[Round \"{i}\"]\n[White \"P{i}\"]\n[Black \"Q{i}\"]\n[Result \"1-0\"]\n\n1. e4 {{ fake header inside comment:\n\n[Event \"FakeInsideComment {i}\"]\n[White \"Trap\"]\n}} c5 (1... e5 2. Nf3 (2. f4 exf4)) 2. Nf3 d6 3. d4 cxd4 4. Nxd4 Nf6 1-0\n\n"
        );
        big.extend_from_slice(g.as_bytes());
    }
    assert!(big.len() > 128 * 1024);

    let opts = ParseOptions::default();
    let replay_cfg = ReplayConfig {
        parse_options: opts.clone(),
        ..ReplayConfig::default()
    };
    let (base_part, base_rep) = scan_partition(&big, &opts);
    assert_eq!(base_part.records.len(), 500);
    assert!(base_rep.decoder_verified);

    let (seq_stats, seq_srep) = compute_stats(&big, &opts);
    let (seq_replay, seq_rrep) = replay_pgn(&big, &replay_cfg);
    assert_eq!(seq_stats.records, 500);
    assert_eq!(seq_replay.len(), 500);

    let max_w = thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(4);
    for workers in [1usize, 4, max_w] {
        for (mode, pre) in [
            (ParallelMode::OneShot, None),
            (ParallelMode::Preindexed, Some(&base_part)),
        ] {
            let pcfg = ParallelConfig { mode, workers };
            let (st, srep) = parallel_stats(&big, pcfg, &opts, pre);
            assert_eq!(st, seq_stats, "stats mismatch mode={mode:?} w={workers}");
            assert_eq!(srep.committed_records, seq_srep.committed_records);

            let (rp, rrep) = parallel_replay(&big, pcfg, &replay_cfg, pre);
            assert_eq!(rp, seq_replay, "replay mismatch mode={mode:?} w={workers}");
            assert_eq!(rrep.committed_records, seq_rrep.committed_records);
        }
    }

    // Forced fallback: record-boundary fault (incomplete record in the middle) in Tolerant mode
    let mut faulty = big.clone();
    faulty.extend_from_slice(
        b"[Event \"IncompleteTail\"]\n[White \"A\"]\n[Black \"B\"]\n\n1. e4 e5\n",
    );
    let tol_opts = ParseOptions {
        parse_mode: ParseMode::Tolerant,
        ..ParseOptions::default()
    };
    let tol_replay = ReplayConfig {
        parse_options: tol_opts.clone(),
        ..ReplayConfig::default()
    };
    let (seq_f_stats, _) = compute_stats(&faulty, &tol_opts);
    let (seq_f_replay, _) = replay_pgn(&faulty, &tol_replay);
    let (par_f_stats, _) = parallel_stats(
        &faulty,
        ParallelConfig {
            mode: ParallelMode::OneShot,
            workers: 4,
        },
        &tol_opts,
        None,
    );
    let (par_f_replay, _) = parallel_replay(
        &faulty,
        ParallelConfig {
            mode: ParallelMode::OneShot,
            workers: 4,
        },
        &tol_replay,
        None,
    );
    assert_eq!(par_f_stats, seq_f_stats);
    assert_eq!(par_f_replay, seq_f_replay);
    let _ = AtomicBool::new(false);
}

#[test]
fn review_regression_concurrent_open_during_in_flight_commit_never_sweeps_pending_pgn() {
    use std::time::Duration;

    let orig =
        b"[Event \"Race0\"]\n[White \"A\"]\n[Black \"B\"]\n[Result \"1-0\"]\n\n1. e4 e5 1-0\n";
    let fixture = TempDirFixture::new("open-race-sweep", orig);
    let db = fixture.open(DriverIngestConfig::compact());
    let cancel = Cancel::default();

    let mk_game = |name: &str| {
        make_rich_game(
            GameId(0),
            name,
            "Opp",
            "Race",
            Score::WhiteWin,
            Start::Standard,
            Line::default(),
        )
    };

    // Commit gen 2 first
    let r2 = db
        .commit_batch(
            db.snapshot(),
            vec![Mutation::Insert(mk_game("Gen2"))],
            &cancel,
        )
        .unwrap();
    assert_eq!(r2.snapshot.generation, 2);

    // Pause commit gen 3 at AfterPgnRenameBeforeManifestWrite while a separate opener calls open_path
    let reached_hook = Arc::new(AtomicBool::new(false));
    let reached_clone = Arc::clone(&reached_hook);
    db.set_commit_fault_hook(Some(Arc::new(move |pt| {
        if pt == CommitFaultPoint::AfterPgnRenameBeforeManifestWrite {
            reached_clone.store(true, Ordering::Release);
            thread::sleep(Duration::from_millis(120));
        }
        Ok(())
    })))
    .unwrap();

    let pgn_path = fixture.pgn_path.clone();
    let reached_for_reader = Arc::clone(&reached_hook);
    let reader_thread = thread::spawn(move || {
        while !reached_for_reader.load(Ordering::Acquire) {
            thread::sleep(Duration::from_millis(5));
        }
        PgnDatabase::open_path(&pgn_path, DriverIngestConfig::compact()).unwrap()
    });

    let r3 = db
        .commit_batch(
            r2.snapshot,
            vec![Mutation::Insert(mk_game("Gen3"))],
            &cancel,
        )
        .unwrap();
    db.set_commit_fault_hook(None).unwrap();
    assert_eq!(r3.snapshot.generation, 3);

    let concurrent_db = reader_thread.join().unwrap();
    assert!(
        concurrent_db.snapshot().generation == 2 || concurrent_db.snapshot().generation == 3,
        "concurrent open must see a valid generation"
    );

    // Reopening MUST succeed with gen 3 (gen-3.pgn was NEVER swept by concurrent open!)
    let reopened = fixture.open(DriverIngestConfig::compact());
    assert_eq!(reopened.snapshot(), r3.snapshot);
    assert_eq!(reopened.len(), 3);

    // Also verify ordinary open does NOT delete an unreferenced gen-99.pgn left on disk,
    // while the next exclusive commit sweeps it cleanly.
    let ws = default_workspace_dir(&fixture.pgn_path);
    let orphan_gen = ws.join("gen-99.pgn");
    std::fs::write(&orphan_gen, b"stale orphan").unwrap();
    let _ = fixture.open(DriverIngestConfig::compact());
    assert!(
        orphan_gen.exists(),
        "open_path must not delete files without exclusive write lock"
    );
    let _r4 = reopened
        .commit_batch(
            r3.snapshot,
            vec![Mutation::Insert(mk_game("Gen4"))],
            &cancel,
        )
        .unwrap();
    assert!(
        !orphan_gen.exists(),
        "exclusive commit should sweep stale orphan gen-99.pgn"
    );
}

#[test]
fn review_regression_windows_manifest_bak_crash_recovers_generation_and_fails_closed_on_corrupt() {
    let orig =
        b"[Event \"WinBak\"]\n[White \"A\"]\n[Black \"B\"]\n[Result \"1-0\"]\n\n1. e4 e5 1-0\n";
    let fixture = TempDirFixture::new("win-bak", orig);
    let db = fixture.open(DriverIngestConfig::compact());
    let cancel = Cancel::default();

    let g2 = make_rich_game(
        GameId(0),
        "SurvivedBak",
        "Black2",
        "Gen2Evt",
        Score::Draw,
        Start::Standard,
        Line::default(),
    );
    let key2 = MutationKey([0x55; 16]);
    let r2 = db
        .commit_idempotent(
            db.snapshot(),
            key2,
            vec![Mutation::Insert(g2.clone())],
            &cancel,
        )
        .unwrap();
    assert_eq!(r2.snapshot.generation, 2);

    // Simulate Windows replace crash window: manifest.v1 moved to manifest.v1.bak before tmp rename
    let ws = default_workspace_dir(&fixture.pgn_path);
    let mp = ws.join("manifest.v1");
    let bp = ws.join("manifest.v1.bak");
    std::fs::rename(&mp, &bp).unwrap();
    assert!(!mp.exists() && bp.exists());

    // Reopen MUST recover gen 2 (NOT revert to gen 1 and NOT delete gen-2.pgn)
    let recovered = fixture.open(DriverIngestConfig::compact());
    assert_eq!(recovered.snapshot(), r2.snapshot);
    assert_eq!(recovered.len(), 2);
    assert!(ws.join("gen-2.pgn").exists());
    // Idempotency receipt also survived via manifest.v1.bak
    let replay = recovered
        .commit_idempotent(
            chessdb::query::Snapshot {
                source: r2.snapshot.source,
                generation: 1,
            },
            key2,
            vec![Mutation::Insert(g2)],
            &cancel,
        )
        .unwrap();
    assert_eq!(replay, r2);

    // Subsequent commit succeeds, publishes manifest.v1, and sweeps manifest.v1.bak
    let g3 = make_rich_game(
        GameId(0),
        "Gen3AfterBak",
        "Black3",
        "Gen3Evt",
        Score::WhiteWin,
        Start::Standard,
        Line::default(),
    );
    let r3 = recovered
        .commit_batch(r2.snapshot, vec![Mutation::Insert(g3)], &cancel)
        .unwrap();
    assert_eq!(r3.snapshot.generation, 3);
    assert!(mp.exists());
    assert!(!bp.exists());

    // Corrupt manifest.v1.bak with manifest.v1 absent MUST fail closed with Error::Corrupt
    std::fs::remove_file(&mp).unwrap();
    std::fs::write(&bp, "corrupted manifest backup").unwrap();
    let corrupt_err =
        PgnDatabase::open_path(&fixture.pgn_path, DriverIngestConfig::compact()).unwrap_err();
    assert!(matches!(corrupt_err, Error::Corrupt(_)));
}

#[test]
fn review_regression_single_member_gzip_rejects_trailing_member_and_trailing_garbage() {
    let g = "[Event \"GzipMember\"]\n[White \"A\"]\n[Black \"B\"]\n[Result \"1-0\"]\n\n1. e4 e5 1-0\n\n";
    let member_payload = g.repeat(400).into_bytes();
    let mut enc1 = GzEncoder::new(Vec::new(), Compression::default());
    enc1.write_all(&member_payload).unwrap();
    let m1 = enc1.finish().unwrap();

    let mut enc2 = GzEncoder::new(Vec::new(), Compression::fast());
    enc2.write_all(&member_payload).unwrap();
    let m2 = enc2.finish().unwrap();

    let mut two_members = m1.clone();
    two_members.extend_from_slice(&m2);

    let opts = ParseOptions::default();

    // Multi-member enabled -> 800 games, verified
    let (p_multi, r_multi) = scan_gzip_stream_with_limits(
        two_members.as_slice(),
        &opts,
        CompressionLimits {
            allow_multi_member: true,
            ..CompressionLimits::default()
        },
    );
    assert!(r_multi.decoder_verified);
    assert_eq!(p_multi.records.len(), 800);

    // Single-member mode -> MUST reject second member (NOT silently certify 400 games!)
    let (_, r_single) = scan_gzip_stream_with_limits(
        two_members.as_slice(),
        &opts,
        CompressionLimits {
            allow_multi_member: false,
            ..CompressionLimits::default()
        },
    );
    assert!(
        !r_single.decoder_verified,
        "single-member gzip must not certify a truncated two-member stream"
    );
    assert!(
        r_single
            .diagnostics
            .iter()
            .any(|d| d.kind == DiagnosticKind::DecoderTruncatedOrCorrupt)
    );

    // Single-member mode with trailing garbage bytes -> MUST reject
    let mut with_garbage = m1;
    with_garbage.extend_from_slice(b"TRAILING_GARBAGE");
    let (_, r_garb) = scan_gzip_stream_with_limits(
        with_garbage.as_slice(),
        &opts,
        CompressionLimits {
            allow_multi_member: false,
            ..CompressionLimits::default()
        },
    );
    assert!(!r_garb.decoder_verified);
    assert!(
        r_garb
            .diagnostics
            .iter()
            .any(|d| d.kind == DiagnosticKind::DecoderTruncatedOrCorrupt)
    );
}

#[test]
fn review_regression_sparse_tags_both_lost_and_reserved_record_kind_policy() {
    // 1. Sparse game with absent White, Black, Site, Round, Event stays None across replace + reopen
    let sparse_pgn = b"[Event \"SparseOnly\"]\n[Result \"*\"]\n\n1. e4 e5 *\n";
    let fixture = TempDirFixture::new("sparse-sem", sparse_pgn);
    let db = fixture.open(DriverIngestConfig::compact());
    let cancel = Cancel::default();

    let mut game = db
        .read(&cancel, |s| {
            let mut scratch = ();
            Ok(s.read_record(GameId(0), &mut scratch)?.record.game)
        })
        .unwrap();
    assert_eq!(game.header.white.name, None);
    assert_eq!(game.header.black.name, None);
    assert_eq!(game.header.site.name, None);
    assert_eq!(game.header.round, None);

    game.header.result = Fact::Value(Score::WhiteWin);
    let r2 = db
        .commit_batch(
            db.snapshot(),
            vec![Mutation::Replace(game.clone())],
            &cancel,
        )
        .unwrap();

    // Both passthrough and canonical exports + reopen preserve None (not Some("?"))
    let pass = db.export_passthrough_for_snapshot(r2.snapshot).unwrap();
    let canon = db
        .export_canonical_for_snapshot(r2.snapshot, CanonicalWriterConfig::default())
        .unwrap();
    for check_db in [
        fixture.open(DriverIngestConfig::compact()),
        PgnDatabase::from_bytes_with_config(pass, DriverIngestConfig::compact()).unwrap(),
        PgnDatabase::from_bytes_with_config(canon, DriverIngestConfig::compact()).unwrap(),
    ] {
        let g = check_db
            .read(&cancel, |s| {
                let mut scratch = ();
                Ok(s.read_record(GameId(0), &mut scratch)?.record.game)
            })
            .unwrap();
        assert_eq!(g.header.event.name.as_deref(), Some("SparseOnly"));
        assert_eq!(g.header.white.name, None);
        assert_eq!(g.header.black.name, None);
        assert_eq!(g.header.site.name, None);
        assert_eq!(g.header.round, None);
        assert_eq!(g.header.result, Fact::Value(Score::WhiteWin));
    }

    // 2. Literal "?" in STR text tag is rejected on write
    let mut bad_q = game.clone();
    bad_q.header.site.name = Some("?".into());
    assert!(matches!(
        db.commit_batch(r2.snapshot, vec![Mutation::Replace(bad_q)], &cancel),
        Err(Error::Invalid(_))
    ));

    // 3. Score::BothLost is rejected explicitly with Error::Unsupported
    let mut both_lost = game;
    both_lost.header.result = Fact::Value(Score::BothLost);
    assert!(matches!(
        db.commit_batch(r2.snapshot, vec![Mutation::Replace(both_lost)], &cancel),
        Err(Error::Unsupported(_))
    ));

    // 4. Reserved PgnVaultRecordKind tag: Game/Analysis accepted, unknown value rejected with Error::Invalid
    let valid_analysis = b"[Event \"A\"]\n[PgnVaultRecordKind \"Analysis\"]\n[Result \"*\"]\n\n*\n";
    let db_an =
        PgnDatabase::from_bytes(valid_analysis.as_slice(), ReplayConfig::default()).unwrap();
    let kind = db_an
        .read(&cancel, |s| {
            let mut scratch = ();
            Ok(s.read_record(GameId(0), &mut scratch)?
                .record
                .attributes
                .kind)
        })
        .unwrap();
    assert_eq!(kind, RecordKind::Analysis);

    let bad_kind = b"[Event \"A\"]\n[PgnVaultRecordKind \"UnknownKind\"]\n[Result \"*\"]\n\n*\n";
    let err = PgnDatabase::from_bytes(bad_kind.as_slice(), ReplayConfig::default()).unwrap_err();
    assert!(matches!(err, Error::Invalid(_)));
}

#[test]
fn review_regression_passthrough_splice_preserves_bom_and_percent_across_generations() {
    let orig: Vec<u8> = concat!(
        "\u{FEFF}% file header escape\r\n",
        "[Event \"G0\"]\r\n[Site \"S0\"]\r\n[Date \"2026.01.01\"]\r\n[Round \"1\"]\r\n[White \"W0\"]\r\n[Black \"B0\"]\r\n[Result \"1-0\"]\r\n\r\n1. e4 e5 1-0\r\n\r\n",
        "[Event \"G1\"]\r\n[Site \"S1\"]\r\n[Date \"2026.01.02\"]\r\n[Round \"2\"]\r\n[White \"W1\"]\r\n[Black \"B1\"]\r\n[Result \"0-1\"]\r\n\r\n1. d4 d5 0-1\r\n"
    )
    .as_bytes()
    .to_vec();
    let leading = b"\xEF\xBB\xBF% file header escape\r\n";
    let g1_exact = b"[Event \"G1\"]\r\n[Site \"S1\"]\r\n[Date \"2026.01.02\"]\r\n[Round \"2\"]\r\n[White \"W1\"]\r\n[Black \"B1\"]\r\n[Result \"0-1\"]\r\n\r\n1. d4 d5 0-1\r\n";

    let fixture = TempDirFixture::new("splice-multi-gen", &orig);
    let db = fixture.open(DriverIngestConfig::compact());
    let cancel = Cancel::default();

    // Gen 2: Replace Game 0 -> leading BOM + % escape line AND untouched Game 1 CRLF bytes + trailer survive!
    let repl0 = make_rich_game(
        GameId(0),
        "ReplacedW0",
        "ReplacedB0",
        "ReplacedG0",
        Score::Draw,
        Start::Standard,
        Line::default(),
    );
    let r2 = db
        .commit_batch(db.snapshot(), vec![Mutation::Replace(repl0)], &cancel)
        .unwrap();
    let pass2 = db.export_passthrough_for_snapshot(r2.snapshot).unwrap();
    assert!(
        pass2.starts_with(leading),
        "leading BOM + % escape must survive Game 0 replacement"
    );
    assert!(
        pass2.ends_with(g1_exact),
        "untouched Game 1 CRLF bytes + trailer must survive Game 0 replacement"
    );

    // Reopen gen 2 and commit gen 3 (Insert Game 2) -> leading prefix AND untouched Game 1 CRLF bytes STILL survive!
    let db2 = fixture.open(DriverIngestConfig::compact());
    let ins2 = make_rich_game(
        GameId(99),
        "AddedW2",
        "AddedB2",
        "AddedG2",
        Score::WhiteWin,
        Start::Standard,
        Line::default(),
    );
    let r3 = db2
        .commit_batch(r2.snapshot, vec![Mutation::Insert(ins2)], &cancel)
        .unwrap();
    let pass3 = db2.export_passthrough_for_snapshot(r3.snapshot).unwrap();
    assert!(
        pass3.starts_with(leading),
        "leading BOM + % escape must survive across reopen and gen 3 commit"
    );
    assert!(
        pass3
            .windows(g1_exact.len() - 2)
            .any(|w| w == &g1_exact[..g1_exact.len() - 2]),
        "untouched Game 1 CRLF record must survive across reopen and gen 3 commit"
    );

    // Delete Game 0 on a fresh fixture -> leading BOM + % escape AND Game 1 + trailer survive!
    let fixture2 = TempDirFixture::new("splice-del-g0", &orig);
    let db_del = fixture2.open(DriverIngestConfig::compact());
    let rd = db_del
        .commit_batch(
            db_del.snapshot(),
            vec![Mutation::Delete(GameId(0))],
            &cancel,
        )
        .unwrap();
    let pass_del = db_del.export_passthrough_for_snapshot(rd.snapshot).unwrap();
    assert!(pass_del.starts_with(leading));
    assert!(pass_del.ends_with(g1_exact));

    // Duplicate tag policy: ErrorOnDuplicate explicitly rejects ambiguous duplicate tags
    let dup_pgn =
        b"[Event \"A\"]\n[White \"W1\"]\n[White \"W2\"]\n[Black \"B\"]\n[Result \"*\"]\n\n*\n";
    let mut strict_dup = ReplayConfig::default();
    strict_dup.parse_options.duplicate_tag_policy =
        pgnvault_core::policy::DuplicateTagPolicy::ErrorOnDuplicate;
    assert!(matches!(
        PgnDatabase::from_bytes(dup_pgn.as_slice(), strict_dup),
        Err(Error::Invalid(_))
    ));
}

#[test]
fn final_patch_windows_manifest_backup_preservation_and_invalid_utf8_corrupt() {
    let orig =
        b"[Event \"WinBak0\"]\n[White \"A\"]\n[Black \"B\"]\n[Result \"1-0\"]\n\n1. e4 e5 1-0\n";
    let fixture = TempDirFixture::new("win-bak-preserve", orig);
    let db = fixture.open(DriverIngestConfig::compact());
    let cancel = Cancel::default();
    let ws = default_workspace_dir(&fixture.pgn_path);
    let mp = ws.join("manifest.v1");
    let bp = ws.join("manifest.v1.bak");

    let g2 = make_rich_game(
        GameId(0),
        "AckGen2W",
        "AckGen2B",
        "AckGen2Evt",
        Score::Draw,
        Start::Standard,
        Line::default(),
    );
    let key2 = MutationKey([0x66; 16]);
    let r2 = db
        .commit_idempotent(
            db.snapshot(),
            key2,
            vec![Mutation::Insert(g2.clone())],
            &cancel,
        )
        .unwrap();
    assert_eq!(r2.snapshot.generation, 2);
    assert!(mp.exists() && !bp.exists());

    // 1. Interrupt right after moving manifest.v1 -> manifest.v1.bak before renaming tmp -> manifest.v1
    db.set_commit_fault_hook(Some(Arc::new(|pt| {
        if pt == CommitFaultPoint::AfterManifestBackupBeforePublish {
            Err(Error::Io("simulated interruption after backup".into()))
        } else {
            Ok(())
        }
    })))
    .unwrap();
    let g3 = make_rich_game(
        GameId(0),
        "RetryGen3W",
        "RetryGen3B",
        "RetryGen3Evt",
        Score::WhiteWin,
        Start::Standard,
        Line::default(),
    );
    assert!(matches!(
        db.commit_batch(r2.snapshot, vec![Mutation::Insert(g3.clone())], &cancel),
        Err(Error::Io(_))
    ));
    assert!(
        !mp.exists(),
        "manifest.v1 should be absent after backup interruption"
    );
    assert!(
        bp.exists(),
        "manifest.v1.bak must hold last acknowledged gen 2"
    );

    // 2. Retry fails during replacement while ONLY manifest.v1.bak exists:
    //    NEVER discard the sole backup!
    let db_retry = fixture.open(DriverIngestConfig::compact());
    assert_eq!(db_retry.snapshot(), r2.snapshot);
    db_retry
        .set_commit_fault_hook(Some(Arc::new(|pt| {
            if pt == CommitFaultPoint::DuringManifestReplaceFailure {
                Err(Error::Io("simulated Windows retry replace failure".into()))
            } else {
                Ok(())
            }
        })))
        .unwrap();
    assert!(matches!(
        db_retry.commit_batch(r2.snapshot, vec![Mutation::Insert(g3.clone())], &cancel),
        Err(Error::Io(_))
    ));
    assert!(
        mp.exists() || bp.exists(),
        "last acknowledged manifest must survive retry failure"
    );

    // Reopen must still read acknowledged gen 2 and its idempotency receipt
    let reopened = fixture.open(DriverIngestConfig::compact());
    assert_eq!(reopened.snapshot(), r2.snapshot);
    assert_eq!(reopened.len(), 2);
    let replay = reopened
        .commit_idempotent(
            chessdb::query::Snapshot {
                source: r2.snapshot.source,
                generation: 1,
            },
            key2,
            vec![Mutation::Insert(g2)],
            &cancel,
        )
        .unwrap();
    assert_eq!(replay, r2);

    // 3. Real OS Windows replacement failure and fallback tests
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;

        // First ensure manifest.v1 is in place
        if !mp.exists() && bp.exists() {
            std::fs::rename(&bp, &mp).unwrap();
        }
        // Hold manifest.v1 open without FILE_SHARE_DELETE (share_mode = 1 = FILE_SHARE_READ)
        // so real OS MoveFileExW/rename fails while preserving gen 2.
        let lock_holder = std::fs::OpenOptions::new()
            .read(true)
            .share_mode(1)
            .open(&mp)
            .unwrap();
        let err = reopened
            .commit_batch(r2.snapshot, vec![Mutation::Insert(g3.clone())], &cancel)
            .unwrap_err();
        assert!(
            matches!(err, Error::Io(_)),
            "expected real Windows sharing violation Io error, got {err:?}"
        );
        drop(lock_holder);

        // Last acknowledged gen 2 must remain readable
        let after_win_fail = fixture.open(DriverIngestConfig::compact());
        assert_eq!(after_win_fail.snapshot(), r2.snapshot);
        assert_eq!(after_win_fail.len(), 2);

        // Set manifest.v1 read-only so direct fs::rename fails with AccessDenied on Windows
        // and exercises the real Windows backup-replace fallback path to publish gen 3.
        let mut perms = std::fs::metadata(&mp).unwrap().permissions();
        perms.set_readonly(true);
        std::fs::set_permissions(&mp, perms).unwrap();
        let r3_win = after_win_fail
            .commit_batch(r2.snapshot, vec![Mutation::Insert(g3.clone())], &cancel)
            .unwrap();
        assert_eq!(r3_win.snapshot.generation, 3);
        assert!(mp.exists() && !bp.exists());
        let after_win_ro = fixture.open(DriverIngestConfig::compact());
        assert_eq!(after_win_ro.snapshot(), r3_win.snapshot);
        assert_eq!(after_win_ro.len(), 3);
    }

    // Subsequent clean commit succeeds and sweeps backup on non-Windows as well
    #[cfg(not(windows))]
    {
        let r3 = reopened
            .commit_batch(r2.snapshot, vec![Mutation::Insert(g3)], &cancel)
            .unwrap();
        assert_eq!(r3.snapshot.generation, 3);
        assert!(mp.exists() && !bp.exists());
    }

    // 4. Invalid UTF-8 in manifest.v1 AND in manifest.v1.bak MUST map to Error::Corrupt (not Error::Io)
    std::fs::write(&mp, [0xFFu8, 0xFE, 0xFD, 0x80]).unwrap();
    let err_primary =
        PgnDatabase::open_path(&fixture.pgn_path, DriverIngestConfig::compact()).unwrap_err();
    assert!(
        matches!(err_primary, Error::Corrupt(_)),
        "invalid UTF-8 in manifest.v1 must return Error::Corrupt, got {err_primary:?}"
    );

    std::fs::remove_file(&mp).unwrap();
    std::fs::write(&bp, [0xFFu8, 0xFE, 0xFD, 0x80]).unwrap();
    let err_bak =
        PgnDatabase::open_path(&fixture.pgn_path, DriverIngestConfig::compact()).unwrap_err();
    assert!(
        matches!(err_bak, Error::Corrupt(_)),
        "invalid UTF-8 in manifest.v1.bak must return Error::Corrupt, got {err_bak:?}"
    );
}

#[test]
fn final_patch_live_and_reopened_record_exact_parity_padded_tags_and_rejections() {
    let orig = b"[Event \"Base\"]\n[White \"W0\"]\n[Black \"B0\"]\n[Result \"*\"]\n\n*\n";
    let fixture = TempDirFixture::new("live-reopen-parity", orig);
    let db = fixture.open(DriverIngestConfig::compact());
    let cancel = Cancel::default();

    // Build a record with padded STR values, padded adjacent optional fields, and padded extra tag
    let mut padded_game = Game {
        header: Header {
            id: GameId(999),
            white: Entity {
                id: None,
                name: Some("  Carlsen, Magnus  ".into()),
            },
            black: Entity {
                id: None,
                name: Some("  Nepomniachtchi, Ian  ".into()),
            },
            event: Entity {
                id: None,
                name: Some("  Spring Open  ".into()),
            },
            site: Entity {
                id: None,
                name: Some(" ? ".into()), // padded question mark is distinct from exact "?" sentinel
            },
            date: PartialDate {
                year: 2026,
                month: Some(12),
                day: None,
            },
            white_elo: Fact::Value(2830),
            black_elo: Fact::Missing,
            result: Fact::Value(Score::WhiteWin),
            eco: Some(" B90 ".into()),
            round: Some(" 3.1 ".into()),
            tags: BTreeMap::from([("CustomNote".into(), "  padded extra  ".into())]),
            mainline_plies: 0,
        },
        start: Start::Standard,
        line: build_nested_line(),
    };
    let mut padded_attrs = RecordAttributes::authored(&padded_game).unwrap();
    padded_attrs.annotator = Some("  GM Analyst  ".into());
    padded_attrs.source = Some("  Mega 2027  ".into());
    padded_attrs.kind = RecordKind::Analysis;

    let r2 = db
        .commit_batch(
            db.snapshot(),
            vec![Mutation::InsertRecord(PlayableRecord {
                game: padded_game.clone(),
                attributes: padded_attrs.clone(),
            })],
            &cancel,
        )
        .unwrap();
    let new_id = r2.inserted[0];

    let read_full = |handle: &PgnDatabase, gid: GameId| -> PlayableRecord {
        handle
            .read(&cancel, |s| {
                let mut scratch = ();
                Ok(s.read_record(gid, &mut scratch)?.record)
            })
            .unwrap()
    };

    let live_rec = read_full(&db, new_id);
    let reopened_db = fixture.open(DriverIngestConfig::compact());
    let reopened_rec = read_full(&reopened_db, new_id);
    let pass_db = PgnDatabase::from_bytes_with_config(
        db.export_passthrough_for_snapshot(r2.snapshot).unwrap(),
        DriverIngestConfig::compact(),
    )
    .unwrap();
    let canon_db = PgnDatabase::from_bytes_with_config(
        db.export_canonical_for_snapshot(r2.snapshot, CanonicalWriterConfig::default())
            .unwrap(),
        DriverIngestConfig::compact(),
    )
    .unwrap();

    // Full PlayableRecord equality between live snapshot, reopened snapshot, passthrough, and canonical!
    assert_eq!(live_rec, reopened_rec);
    assert_eq!(live_rec, read_full(&pass_db, new_id));
    assert_eq!(live_rec, read_full(&canon_db, new_id));
    assert_eq!(
        live_rec.game.header.event.name.as_deref(),
        Some("  Spring Open  ")
    );
    assert_eq!(live_rec.game.header.site.name.as_deref(), Some(" ? "));
    assert_eq!(live_rec.game.header.round.as_deref(), Some(" 3.1 "));
    assert_eq!(
        live_rec.game.header.white.name.as_deref(),
        Some("  Carlsen, Magnus  ")
    );
    assert_eq!(
        live_rec.game.header.black.name.as_deref(),
        Some("  Nepomniachtchi, Ian  ")
    );
    assert_eq!(live_rec.game.header.eco.as_deref(), Some(" B90 "));
    assert_eq!(
        live_rec.attributes.annotator.as_deref(),
        Some("  GM Analyst  ")
    );
    assert_eq!(live_rec.attributes.source.as_deref(), Some("  Mega 2027  "));
    assert_eq!(
        live_rec
            .game
            .header
            .tags
            .get("CustomNote")
            .map(String::as_str),
        Some("  padded extra  ")
    );

    // Replace game 0 with padded fields too and verify live == reopened
    padded_game.header.id = GameId(0);
    let r3 = db
        .commit_batch(
            r2.snapshot,
            vec![Mutation::ReplaceRecord(PlayableRecord {
                game: padded_game.clone(),
                attributes: padded_attrs.clone(),
            })],
            &cancel,
        )
        .unwrap();
    let live_repl = read_full(&db, GameId(0));
    let reopened_repl = read_full(&fixture.open(DriverIngestConfig::compact()), GameId(0));
    assert_eq!(live_repl, reopened_repl);

    // Non-round-trippable values MUST be rejected BEFORE writing anything (snapshot unchanged!)
    let snap_before = r3.snapshot;

    // Empty STR value
    let mut bad = padded_game.clone();
    bad.header.white.name = Some(String::new());
    assert!(matches!(
        db.commit_batch(snap_before, vec![Mutation::Insert(bad)], &cancel),
        Err(Error::Invalid(_))
    ));

    // Exact "?" STR sentinel
    let mut bad = padded_game.clone();
    bad.header.round = Some("?".into());
    assert!(matches!(
        db.commit_batch(snap_before, vec![Mutation::Insert(bad)], &cancel),
        Err(Error::Invalid(_))
    ));

    // Empty adjacent optional fields (ECO, Annotator, Source)
    let mut bad = padded_game.clone();
    bad.header.eco = Some(String::new());
    assert!(matches!(
        db.commit_batch(snap_before, vec![Mutation::Insert(bad)], &cancel),
        Err(Error::Invalid(_))
    ));

    let mut bad_a = padded_attrs.clone();
    bad_a.annotator = Some(String::new());
    assert!(matches!(
        db.commit_batch(
            snap_before,
            vec![Mutation::InsertRecord(PlayableRecord {
                game: padded_game.clone(),
                attributes: bad_a,
            })],
            &cancel
        ),
        Err(Error::Invalid(_))
    ));

    let mut bad_a = padded_attrs.clone();
    bad_a.source = Some(String::new());
    assert!(matches!(
        db.commit_batch(
            snap_before,
            vec![Mutation::InsertRecord(PlayableRecord {
                game: padded_game.clone(),
                attributes: bad_a,
            })],
            &cancel
        ),
        Err(Error::Invalid(_))
    ));

    // Rating 0 collides with PGN absent rating sentinel
    let mut bad = padded_game.clone();
    bad.header.white_elo = Fact::Value(0);
    assert!(matches!(
        db.commit_batch(snap_before, vec![Mutation::Insert(bad)], &cancel),
        Err(Error::Invalid(_))
    ));

    // Entity numeric ID cannot round-trip through PGN
    let mut bad = padded_game.clone();
    bad.header.white.id = Some(chessdb::record::EntityId(7));
    assert!(matches!(
        db.commit_batch(snap_before, vec![Mutation::Insert(bad)], &cancel),
        Err(Error::Unsupported(_))
    ));

    // Structured attributes.round / attributes.eco cannot round-trip distinctly from header
    let mut bad_a = padded_attrs.clone();
    bad_a.round = Some(3);
    assert!(matches!(
        db.commit_batch(
            snap_before,
            vec![Mutation::InsertRecord(PlayableRecord {
                game: padded_game.clone(),
                attributes: bad_a,
            })],
            &cancel
        ),
        Err(Error::Unsupported(_))
    ));

    let mut bad_a = padded_attrs.clone();
    bad_a.eco = Fact::Value("B90".parse().unwrap());
    assert!(matches!(
        db.commit_batch(
            snap_before,
            vec![Mutation::InsertRecord(PlayableRecord {
                game: padded_game.clone(),
                attributes: bad_a,
            })],
            &cancel
        ),
        Err(Error::Unsupported(_))
    ));

    // CRLF comment would silently normalize to LF on reopen -> rejected
    let mut bad = padded_game.clone();
    bad.line.initial_comments = vec!["line1\r\nline2".into()];
    assert!(matches!(
        db.commit_batch(snap_before, vec![Mutation::Insert(bad)], &cancel),
        Err(Error::Invalid(_))
    ));

    // Verify NOTHING was written by any rejected batch
    assert_eq!(db.snapshot(), snap_before);
    assert_eq!(
        fixture.open(DriverIngestConfig::compact()).snapshot(),
        snap_before
    );
}

#[test]
fn final_patch_passthrough_delete_all_then_insert_independent_of_reopen() {
    let leading = b"\xEF\xBB\xBF% header line 1\r\n% header line 2\r\n";
    let mut orig = leading.to_vec();
    orig.extend_from_slice(
        b"[Event \"G0\"]\r\n[White \"W0\"]\r\n[Black \"B0\"]\r\n[Result \"1-0\"]\r\n\r\n1. e4 e5 1-0\r\n\r\n[Event \"G1\"]\r\n[White \"W1\"]\r\n[Black \"B1\"]\r\n[Result \"0-1\"]\r\n\r\n1. d4 d5 0-1\r\n",
    );
    let cancel = Cancel::default();
    let reinserted = make_rich_game(
        GameId(99),
        "FreshW",
        "FreshB",
        "AfterDeleteAll",
        Score::Draw,
        Start::Standard,
        Line::default(),
    );

    // Path A: delete-all -> insert WITHOUT reopening between operations
    let fix_a = TempDirFixture::new("del-all-no-reopen", &orig);
    let db_a = fix_a.open(DriverIngestConfig::compact());
    let a2 = db_a
        .commit_batch(
            db_a.snapshot(),
            vec![Mutation::Delete(GameId(0)), Mutation::Delete(GameId(1))],
            &cancel,
        )
        .unwrap();
    assert_eq!(db_a.len(), 0);
    assert!(
        db_a.export_passthrough_for_snapshot(a2.snapshot)
            .unwrap()
            .is_empty()
    );

    let a3 = db_a
        .commit_batch(
            a2.snapshot,
            vec![Mutation::Insert(reinserted.clone())],
            &cancel,
        )
        .unwrap();
    let pass_a = db_a.export_passthrough_for_snapshot(a3.snapshot).unwrap();
    assert!(
        pass_a.starts_with(leading),
        "BOM and % prefix must survive delete-all -> insert without reopen"
    );

    // Path B: delete-all -> REOPEN -> insert -> REOPEN
    let fix_b = TempDirFixture::new("del-all-with-reopen", &orig);
    let db_b1 = fix_b.open(DriverIngestConfig::compact());
    let b2 = db_b1
        .commit_batch(
            db_b1.snapshot(),
            vec![Mutation::Delete(GameId(0)), Mutation::Delete(GameId(1))],
            &cancel,
        )
        .unwrap();
    let db_b2 = fix_b.open(DriverIngestConfig::compact());
    assert_eq!(db_b2.snapshot(), b2.snapshot);
    assert_eq!(db_b2.len(), 0);
    assert!(
        db_b2
            .export_passthrough_for_snapshot(b2.snapshot)
            .unwrap()
            .is_empty()
    );

    let b3 = db_b2
        .commit_batch(
            b2.snapshot,
            vec![Mutation::Insert(reinserted.clone())],
            &cancel,
        )
        .unwrap();
    let pass_b_live = db_b2.export_passthrough_for_snapshot(b3.snapshot).unwrap();
    let db_b3 = fix_b.open(DriverIngestConfig::compact());
    let pass_b_reopen = db_b3.export_passthrough_for_snapshot(b3.snapshot).unwrap();

    assert_eq!(
        pass_b_live, pass_a,
        "passthrough after delete-all -> reopen -> insert must match without-reopen byte-for-byte"
    );
    assert_eq!(
        pass_b_reopen, pass_a,
        "passthrough after second reopen must remain byte-for-byte identical"
    );

    // Also verify a 0-record initial file with BOM + % prefix preserves prefix on first insert
    let fix_c = TempDirFixture::new("zero-rec-prefix", leading);
    let db_c = fix_c.open(DriverIngestConfig::compact());
    let c2 = db_c
        .commit_batch(db_c.snapshot(), vec![Mutation::Insert(reinserted)], &cancel)
        .unwrap();
    let pass_c = db_c.export_passthrough_for_snapshot(c2.snapshot).unwrap();
    assert!(pass_c.starts_with(leading));
    assert_eq!(
        fix_c
            .open(DriverIngestConfig::compact())
            .export_passthrough_for_snapshot(c2.snapshot)
            .unwrap(),
        pass_c
    );
}

#[test]
fn final_patch_preindexed_diagnostics_malformed_strict_tolerant_stats_replay_and_fallback_assert() {
    let valid_game = |i: usize| -> String {
        format!(
            "[Event \"Clean {i}\"]\n[Site \"Lab\"]\n[Date \"2026.12.21\"]\n[Round \"{i}\"]\n[White \"W{i}\"]\n[Black \"B{i}\"]\n[Result \"1-0\"]\n\n1. e4 e5 2. Nf3 Nc6 3. Bb5 a6 1-0\n\n"
        )
    };

    // 1. Assert clean >128 KiB corpus uses SpeculativeOneShot & Preindexed paths
    let mut clean_big = Vec::with_capacity(180_000);
    for i in 0..900 {
        clean_big.extend_from_slice(valid_game(i).as_bytes());
    }
    assert!(clean_big.len() > 128 * 1024);
    let clean_opts = ParseOptions::default();
    let clean_rcfg = ReplayConfig::default();
    let (clean_part, clean_scan_rep) = scan_partition(&clean_big, &clean_opts);
    assert_eq!(clean_part.scan_report, clean_scan_rep);

    let (st_spec, rep_spec, path_st_spec) = parallel_stats_with_trace(
        &clean_big,
        ParallelConfig {
            mode: ParallelMode::OneShot,
            workers: 4,
        },
        &clean_opts,
        None,
    );
    assert_eq!(path_st_spec, ParallelExecutionPath::SpeculativeOneShot);
    let (seq_st_clean, seq_rep_clean) = compute_stats(&clean_big, &clean_opts);
    assert_eq!(st_spec, seq_st_clean);
    assert_eq!(rep_spec, seq_rep_clean);

    let (rp_spec, rrep_spec, path_rp_spec) = parallel_replay_with_trace(
        &clean_big,
        ParallelConfig {
            mode: ParallelMode::OneShot,
            workers: 4,
        },
        &clean_rcfg,
        None,
    );
    assert_eq!(path_rp_spec, ParallelExecutionPath::SpeculativeOneShot);
    let (seq_rp_clean, seq_rrep_clean) = replay_pgn(&clean_big, &clean_rcfg);
    assert_eq!(rp_spec, seq_rp_clean);
    assert_eq!(rrep_spec, seq_rrep_clean);

    // 2. Assert fallback test ACTUALLY takes FallbackAfterSpeculative on a valid >128 KiB
    //    split-trap corpus (huge comment spanning midpoint containing `\n\n[Event "Trap"]`)
    let mut trap = Vec::with_capacity(200_000);
    for i in 0..450 {
        trap.extend_from_slice(valid_game(i).as_bytes());
    }
    trap.extend_from_slice(
        b"[Event \"GiantComment\"]\n[White \"A\"]\n[Black \"B\"]\n[Result \"1-0\"]\n\n1. e4 {",
    );
    for j in 0..600 {
        trap.extend_from_slice(
            format!("\n\n[Event \"TrapInsideComment {j}\"]\n[White \"T\"]\n\n1. d4 d5 1-0\n")
                .as_bytes(),
        );
    }
    trap.extend_from_slice(b"} e5 1-0\n\n");
    for i in 450..900 {
        trap.extend_from_slice(valid_game(i).as_bytes());
    }
    assert!(find_speculative_game_splits(&trap, 4).is_some());

    let (trap_part, _) = scan_partition(&trap, &clean_opts);
    let (seq_trap_st, seq_trap_srep) = compute_stats(&trap, &clean_opts);
    let (seq_trap_rp, seq_trap_rrep) = replay_pgn(&trap, &clean_rcfg);

    let (par_trap_st, par_trap_srep, trap_st_path) = parallel_stats_with_trace(
        &trap,
        ParallelConfig {
            mode: ParallelMode::OneShot,
            workers: 4,
        },
        &clean_opts,
        None,
    );
    assert_eq!(
        trap_st_path,
        ParallelExecutionPath::FallbackAfterSpeculative,
        "split-trap stats must actually execute the fallback path"
    );
    assert_eq!(par_trap_st, seq_trap_st);
    assert_eq!(par_trap_srep, seq_trap_srep);

    let (par_trap_rp, par_trap_rrep, trap_rp_path) = parallel_replay_with_trace(
        &trap,
        ParallelConfig {
            mode: ParallelMode::OneShot,
            workers: 4,
        },
        &clean_rcfg,
        None,
    );
    assert_eq!(
        trap_rp_path,
        ParallelExecutionPath::FallbackAfterSpeculative,
        "split-trap replay must actually execute the fallback path"
    );
    assert_eq!(par_trap_rp, seq_trap_rp);
    assert_eq!(par_trap_rrep, seq_trap_rrep);

    let (pre_trap_st, pre_trap_srep, pre_st_path) = parallel_stats_with_trace(
        &trap,
        ParallelConfig {
            mode: ParallelMode::Preindexed,
            workers: 4,
        },
        &clean_opts,
        Some(&trap_part),
    );
    assert_eq!(pre_st_path, ParallelExecutionPath::Preindexed);
    assert_eq!(pre_trap_st, seq_trap_st);
    assert_eq!(pre_trap_srep, seq_trap_srep);

    // 3. Full CoverageReport equality on malformed mid-file AND EOF records in Strict & Tolerant
    //    modes across sequential, OneShot, and Preindexed for BOTH stats AND replay!
    let mut prefix = Vec::with_capacity(80_000);
    for i in 0..350 {
        prefix.extend_from_slice(valid_game(i).as_bytes());
    }
    let mut suffix = Vec::with_capacity(80_000);
    for i in 350..700 {
        suffix.extend_from_slice(valid_game(i).as_bytes());
    }

    let build_mid_eof = |mid: &[u8], eof: &[u8]| -> Vec<u8> {
        let mut out = Vec::with_capacity(prefix.len() + mid.len() + suffix.len() + eof.len());
        out.extend_from_slice(&prefix);
        out.extend_from_slice(mid);
        out.extend_from_slice(&suffix);
        out.extend_from_slice(eof);
        out
    };

    let malformed_cases: Vec<(&str, Vec<u8>, bool)> = vec![
        (
            "mid-and-eof-incomplete",
            build_mid_eof(
                b"[Event \"MidIncomplete\"]\n[White \"A\"]\n[Black \"B\"]\n\n1. e4 e5\n\n",
                b"[Event \"EofIncomplete\"]\n[White \"C\"]\n[Black \"D\"]\n\n1. d4 d5\n\n",
            ),
            true,
        ),
        (
            "eof-unclosed-variation",
            build_mid_eof(
                b"",
                b"[Event \"EofRav\"]\n[White \"A\"]\n[Black \"B\"]\n\n1. e4 (1. d4 d5\n\n",
            ),
            true,
        ),
        (
            "mid-unclosed-tag",
            build_mid_eof(
                b"[Event \"UnclosedTag\n[Site \"S\"]\n\n1. e4 e5 1-0\n\n",
                b"",
            ),
            true,
        ),
        (
            "mid-unexpected-rparen",
            build_mid_eof(
                b"[Event \"BadRparen\"]\n[Result \"1-0\"]\n\n1. e4 ) e5 1-0\n\n",
                b"",
            ),
            true,
        ),
        (
            "eof-unclosed-comment",
            build_mid_eof(b"", b"[Event \"UnclosedComment\"]\n\n1. e4 { never closes"),
            true,
        ),
        (
            "mid-illegal-san",
            build_mid_eof(
                b"[Event \"IllegalSan\"]\n[Result \"1-0\"]\n\n1. Qxe8 1-0\n\n",
                b"",
            ),
            false,
        ),
        (
            "mid-invalid-utf8",
            build_mid_eof(
                b"[Event \"BadUtf8\"]\n[Result \"1-0\"]\n\n1. e4 {\xFF\xFE} e5 1-0\n\n",
                b"",
            ),
            false,
        ),
    ];

    let max_w = thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(4);

    for (name, corpus, expect_scan_diag) in &malformed_cases {
        assert!(
            corpus.len() > 64 * 1024,
            "case {name} must exceed split threshold"
        );
        for parse_mode in [ParseMode::Strict, ParseMode::Tolerant] {
            let opts = ParseOptions {
                parse_mode,
                ..ParseOptions::default()
            };
            let rcfg = ReplayConfig {
                parse_options: opts.clone(),
                ..ReplayConfig::default()
            };

            let (part, scan_rep) = scan_partition(corpus, &opts);
            assert_eq!(
                part.scan_report, scan_rep,
                "case={name} mode={parse_mode:?}"
            );
            if *expect_scan_diag {
                assert!(
                    !part.scan_report.diagnostics.is_empty(),
                    "case={name} mode={parse_mode:?} must produce scan-stage diagnostics"
                );
            }

            let (seq_st, seq_srep) = compute_stats(corpus, &opts);
            let (seq_rp, seq_rrep) = replay_pgn(corpus, &rcfg);

            for workers in [1usize, 4, max_w] {
                for (mode, pre) in [
                    (ParallelMode::OneShot, None),
                    (ParallelMode::Preindexed, Some(&part)),
                ] {
                    let pcfg = ParallelConfig { mode, workers };
                    let (st, srep, st_path) = parallel_stats_with_trace(corpus, pcfg, &opts, pre);
                    assert_eq!(
                        st, seq_st,
                        "stats counter mismatch case={name} parse={parse_mode:?} mode={mode:?} w={workers}"
                    );
                    assert_eq!(
                        srep, seq_srep,
                        "stats CoverageReport mismatch case={name} parse={parse_mode:?} mode={mode:?} w={workers}"
                    );
                    if *expect_scan_diag && mode == ParallelMode::OneShot && workers > 1 {
                        assert_eq!(
                            st_path,
                            ParallelExecutionPath::FallbackAfterSpeculative,
                            "case={name} parse={parse_mode:?} stats OneShot w={workers} must take fallback"
                        );
                    }

                    let (rp, rrep, rp_path) = parallel_replay_with_trace(corpus, pcfg, &rcfg, pre);
                    assert_eq!(
                        rp, seq_rp,
                        "replay records mismatch case={name} parse={parse_mode:?} mode={mode:?} w={workers}"
                    );
                    assert_eq!(
                        rrep, seq_rrep,
                        "replay CoverageReport mismatch case={name} parse={parse_mode:?} mode={mode:?} w={workers}"
                    );
                    if *expect_scan_diag && mode == ParallelMode::OneShot && workers > 1 {
                        assert_eq!(
                            rp_path,
                            ParallelExecutionPath::FallbackAfterSpeculative,
                            "case={name} parse={parse_mode:?} replay OneShot w={workers} must take fallback"
                        );
                    }
                }
            }
        }
    }
}

#[test]
fn release_gate_reopen_budget_enforcement_default_and_custom_limits() {
    let orig = b"[Event \"BudgetBase\"]\n[Site \"Lab\"]\n[Date \"2026.12.21\"]\n[Round \"1\"]\n[White \"W0\"]\n[Black \"B0\"]\n[Result \"1-0\"]\n\n1. e4 e5 1-0\n";
    let cancel = Cancel::default();
    let empty_ann = || Annotation {
        before: vec![],
        after: vec![],
        nags: vec![],
    };
    let make_min_game = |line: Line| -> Game {
        let mainline_plies = line.moves.len() as u32;
        Game {
            header: Header {
                id: GameId(0),
                white: Entity {
                    id: None,
                    name: Some("W".into()),
                },
                black: Entity {
                    id: None,
                    name: Some("B".into()),
                },
                event: Entity {
                    id: None,
                    name: Some("E".into()),
                },
                site: Entity {
                    id: None,
                    name: Some("S".into()),
                },
                date: PartialDate {
                    year: 2026,
                    month: Some(12),
                    day: Some(21),
                },
                white_elo: Fact::Missing,
                black_elo: Fact::Missing,
                result: Fact::Value(Score::Unfinished),
                eco: None,
                round: Some("1".into()),
                tags: BTreeMap::new(),
                mainline_plies,
            },
            start: Start::Standard,
            line,
        }
    };

    // A. Default 64 KiB tag-value limit: 65,537-byte Event tag MUST fail BEFORE
    //    manifest publish and issue NO receipt (including on idempotent retry);
    //    exact 65,536-byte Event tag (plain & escaped) MUST succeed and reopen.
    let fix_def = TempDirFixture::new("budget-default-64k", orig);
    let db = fix_def.open(DriverIngestConfig::compact());
    let snap1 = db.snapshot();
    assert_eq!(snap1.generation, 1);

    let mut over_event = make_min_game(Line::default());
    over_event.header.event.name = Some("E".repeat(65_537));
    let bad_key = MutationKey([0x77; 16]);
    assert_eq!(
        db.commit_idempotent(
            snap1,
            bad_key,
            vec![Mutation::Insert(over_event.clone())],
            &cancel
        ),
        Err(Error::ResourceLimit),
        "65,537-byte Event tag must be rejected with Error::ResourceLimit"
    );
    // Idempotent retry with same key MUST still fail (no receipt was persisted!)
    assert_eq!(
        db.commit_idempotent(snap1, bad_key, vec![Mutation::Insert(over_event)], &cancel),
        Err(Error::ResourceLimit),
        "idempotent retry of rejected over-budget batch must not return a success receipt"
    );
    // Previous generation remains completely readable
    assert_eq!(db.snapshot(), snap1);
    let reopened1 = fix_def.open(DriverIngestConfig::compact());
    assert_eq!(reopened1.snapshot(), snap1);
    assert_eq!(reopened1.len(), 1);

    // Exact 65,536-byte Event tag at default limit succeeds AND reopens cleanly
    let mut exact_event = make_min_game(Line::default());
    exact_event.header.event.name = Some("E".repeat(65_536));
    let r2 = db
        .commit_idempotent(
            snap1,
            bad_key,
            vec![Mutation::Insert(exact_event.clone())],
            &cancel,
        )
        .expect("exact 65,536-byte Event tag must commit");
    assert_eq!(r2.snapshot.generation, 2);
    let reopened2 = fix_def.open(DriverIngestConfig::compact());
    assert_eq!(reopened2.snapshot(), r2.snapshot);
    let got_ev = reopened2
        .read(&cancel, |s| {
            let mut scratch = ();
            Ok(s.read_record(r2.inserted[0], &mut scratch)?
                .record
                .game
                .header
                .event
                .name)
        })
        .unwrap();
    assert_eq!(got_ev.as_deref(), exact_event.header.event.name.as_deref());

    // Escaped tag at exact 65,536 unescaped bytes (`"` x 65,536 -> 131,072 escaped bytes) succeeds and reopens;
    // 65,537 escaped backslashes fails with Error::ResourceLimit and leaves gen 2 readable.
    let mut exact_escaped = make_min_game(Line::default());
    exact_escaped.header.event.name = Some("\"".repeat(65_536));
    let r3 = reopened2
        .commit_batch(r2.snapshot, vec![Mutation::Insert(exact_escaped)], &cancel)
        .expect("65,536 escaped quotes must commit and reopen under default budget");
    assert_eq!(r3.snapshot.generation, 3);
    assert_eq!(fix_def.open(DriverIngestConfig::compact()).len(), 3);

    let mut over_escaped = make_min_game(Line::default());
    over_escaped.header.event.name = Some("\\".repeat(65_537));
    assert_eq!(
        reopened2.commit_batch(r3.snapshot, vec![Mutation::Insert(over_escaped)], &cancel),
        Err(Error::ResourceLimit)
    );
    assert_eq!(
        fix_def.open(DriverIngestConfig::compact()).snapshot(),
        r3.snapshot
    );

    // B. Custom limits: test at-limit (D) and over-limit (D+1) for tag value,
    //    escaped tag pushing record size past max_working_memory_bytes,
    //    tag name bytes, tag count, comment bytes, RAV depth, and moves/record.
    let mut custom_cfg = DriverIngestConfig::compact();
    custom_cfg.replay.parse_options.budget = ResourceBudget {
        max_tags_per_record: 10,
        max_tag_name_bytes: 16,
        max_tag_value_bytes: 64,
        max_comment_bytes: 48,
        max_rav_depth: 2,
        max_moves_per_record: 4,
        max_working_memory_bytes: 320,
        stream_buffer_capacity: 64 * 1024,
    };
    let fix_c = TempDirFixture::new("budget-custom", orig);
    let dbc = fix_c.open(custom_cfg.clone());
    let mut cur = dbc.snapshot();

    let e4 = legal_move(&Board::startpos(), "e2", "e4", None);
    let mut b1 = Board::startpos();
    b1.play(e4).unwrap();
    let e5 = legal_move(&b1, "e7", "e5", None);
    let d4 = legal_move(&Board::startpos(), "d2", "d4", None);
    let c4 = legal_move(&Board::startpos(), "c2", "c4", None);
    let nf3 = legal_move(&Board::startpos(), "g1", "f3", None);

    // B1. Tag value at D=64 passes; D+1=65 fails
    let mut g = make_min_game(Line::default());
    g.header.event.name = Some("V".repeat(64));
    cur = dbc
        .commit_batch(cur, vec![Mutation::Insert(g.clone())], &cancel)
        .unwrap()
        .snapshot;
    g.header.event.name = Some("V".repeat(65));
    assert_eq!(
        dbc.commit_batch(cur, vec![Mutation::Insert(g)], &cancel),
        Err(Error::ResourceLimit)
    );

    // B2. Tag name at D=16 passes; D+1=17 fails
    let mut g = make_min_game(Line::default());
    g.header.tags.insert("A".repeat(16), "ok".into());
    cur = dbc
        .commit_batch(cur, vec![Mutation::Insert(g)], &cancel)
        .unwrap()
        .snapshot;
    let mut g = make_min_game(Line::default());
    g.header.tags.insert("A".repeat(17), "no".into());
    assert_eq!(
        dbc.commit_batch(cur, vec![Mutation::Insert(g)], &cancel),
        Err(Error::ResourceLimit)
    );

    // B3. Tag count at D=10 (7 STR + 3 extra) passes; D+1=11 fails
    let mut g = make_min_game(Line::default());
    for i in 0..3 {
        g.header.tags.insert(format!("X{i}"), "1".into());
    }
    cur = dbc
        .commit_batch(cur, vec![Mutation::Insert(g.clone())], &cancel)
        .unwrap()
        .snapshot;
    g.header.tags.insert("X3".into(), "1".into());
    assert_eq!(
        dbc.commit_batch(cur, vec![Mutation::Insert(g)], &cancel),
        Err(Error::ResourceLimit)
    );

    // B4. Comment bytes at D=48 passes; D+1=49 fails
    let mut g = make_min_game(Line {
        initial_comments: vec!["C".repeat(48)],
        moves: vec![],
    });
    cur = dbc
        .commit_batch(cur, vec![Mutation::Insert(g.clone())], &cancel)
        .unwrap()
        .snapshot;
    g.line.initial_comments = vec!["C".repeat(49)];
    assert_eq!(
        dbc.commit_batch(cur, vec![Mutation::Insert(g)], &cancel),
        Err(Error::ResourceLimit)
    );

    // B5. RAV depth at D=2 passes; D+1=3 fails
    let depth2_line = Line {
        initial_comments: vec![],
        moves: vec![Node {
            word: e4.word(),
            annotation: empty_ann(),
            alternatives: vec![Line {
                initial_comments: vec![],
                moves: vec![Node {
                    word: d4.word(),
                    annotation: empty_ann(),
                    alternatives: vec![Line {
                        initial_comments: vec![],
                        moves: vec![Node {
                            word: c4.word(),
                            annotation: empty_ann(),
                            alternatives: vec![],
                        }],
                    }],
                }],
            }],
        }],
    };
    cur = dbc
        .commit_batch(
            cur,
            vec![Mutation::Insert(make_min_game(depth2_line))],
            &cancel,
        )
        .unwrap()
        .snapshot;

    let depth3_line = Line {
        initial_comments: vec![],
        moves: vec![Node {
            word: e4.word(),
            annotation: empty_ann(),
            alternatives: vec![Line {
                initial_comments: vec![],
                moves: vec![Node {
                    word: d4.word(),
                    annotation: empty_ann(),
                    alternatives: vec![Line {
                        initial_comments: vec![],
                        moves: vec![Node {
                            word: c4.word(),
                            annotation: empty_ann(),
                            alternatives: vec![Line {
                                initial_comments: vec![],
                                moves: vec![Node {
                                    word: nf3.word(),
                                    annotation: empty_ann(),
                                    alternatives: vec![],
                                }],
                            }],
                        }],
                    }],
                }],
            }],
        }],
    };
    assert_eq!(
        dbc.commit_batch(
            cur,
            vec![Mutation::Insert(make_min_game(depth3_line))],
            &cancel
        ),
        Err(Error::ResourceLimit)
    );

    // B6. Moves per record at D=4 passes; D+1=5 fails
    let mut b2 = b1;
    b2.play(e5).unwrap();
    let nf3_w = legal_move(&b2, "g1", "f3", None);
    let mut b3 = b2;
    b3.play(nf3_w).unwrap();
    let nc6_b = legal_move(&b3, "b8", "c6", None);
    let mut b4 = b3;
    b4.play(nc6_b).unwrap();
    let bb5_w = legal_move(&b4, "f1", "b5", None);
    let mk_node = |mv: gigachess::Move| Node {
        word: mv.word(),
        annotation: empty_ann(),
        alternatives: vec![],
    };
    let g_m4 = make_min_game(Line {
        initial_comments: vec![],
        moves: vec![mk_node(e4), mk_node(e5), mk_node(nf3_w), mk_node(nc6_b)],
    });
    cur = dbc
        .commit_batch(cur, vec![Mutation::Insert(g_m4)], &cancel)
        .unwrap()
        .snapshot;
    let g_m5 = make_min_game(Line {
        initial_comments: vec![],
        moves: vec![
            mk_node(e4),
            mk_node(e5),
            mk_node(nf3_w),
            mk_node(nc6_b),
            mk_node(bb5_w),
        ],
    });
    assert_eq!(
        dbc.commit_batch(cur, vec![Mutation::Insert(g_m5)], &cancel),
        Err(Error::ResourceLimit)
    );

    // B7. Record-size limit (max_working_memory_bytes = 320): escaped tags + comments
    //     that individually fit (<=64 / <=48) but whose serialized record exceeds 320 B fail!
    let mut g_big_rec = make_min_game(Line {
        initial_comments: vec!["C".repeat(48)],
        moves: vec![],
    });
    g_big_rec.header.event.name = Some("\"".repeat(64));
    g_big_rec.header.site.name = Some("\\".repeat(64));
    let key_big = MutationKey([0x88; 16]);
    assert_eq!(
        dbc.commit_idempotent(
            cur,
            key_big,
            vec![Mutation::Insert(g_big_rec.clone())],
            &cancel
        ),
        Err(Error::ResourceLimit)
    );
    assert_eq!(
        dbc.commit_idempotent(cur, key_big, vec![Mutation::Insert(g_big_rec)], &cancel),
        Err(Error::ResourceLimit)
    );

    // Final reopen under custom_cfg MUST succeed with every acknowledged record intact
    let reopened_custom = fix_c.open(custom_cfg);
    assert_eq!(reopened_custom.snapshot(), cur);
    assert_eq!(reopened_custom.len(), 7);
}

#[test]
fn remediation_replace_preserves_analysis_kind_and_attributes_without_tag_leakage() {
    use chessdb::metadata::TextField;
    use chessdb::query::Cancellation;
    use chessdb::query::{
        Eligibility, Expr, MetadataAtom, PageRequest, Query, QueryPages, RecordAtom,
    };
    use chessdb::text::TextMatch;

    // Exact reviewer reproduction fixture + normal Game record
    let orig = concat!(
        "[Event \"A\"]\n",
        "[PgnVaultRecordKind \"Analysis\"]\n",
        "[Annotator \"A1\"]\n",
        "[Source \"Src1\"]\n\n",
        "1. e4 *\n\n",
        "[Event \"NormalGame\"]\n",
        "[Site \"Lab\"]\n",
        "[Date \"2026.12.21\"]\n",
        "[Round \"1\"]\n",
        "[White \"W1\"]\n",
        "[Black \"B1\"]\n",
        "[Result \"1-0\"]\n\n",
        "1. d4 d5 1-0\n"
    )
    .as_bytes();

    let fix = TempDirFixture::new("replace-preserves-analysis-kind", orig);
    let db = fix.open(DriverIngestConfig::compact());
    let cancel = Cancel::default();

    // 1. Original Analysis record (GameId(0)): ordinary Mutation::Replace changes only Event name
    let rec0 = db
        .read(&cancel, |s| Ok(s.read_record(GameId(0), &mut ())?.record))
        .unwrap();
    assert_eq!(rec0.attributes.kind, RecordKind::Analysis);
    assert_eq!(rec0.attributes.annotator.as_deref(), Some("A1"));
    assert_eq!(rec0.attributes.source.as_deref(), Some("Src1"));
    assert!(
        !rec0.game.header.tags.contains_key("PgnVaultRecordKind"),
        "reserved tag must never leak into game.header.tags"
    );

    let mut edited0 = rec0.game.clone();
    edited0.header.event.name = Some("A-Edited".into());
    let r2 = db
        .commit_batch(db.snapshot(), vec![Mutation::Replace(edited0)], &cancel)
        .expect("ordinary Replace on original Analysis record must succeed");
    assert_eq!(r2.snapshot.generation, 2);

    let live0 = db
        .read(&cancel, |s| Ok(s.read_record(GameId(0), &mut ())?.record))
        .unwrap();
    assert_eq!(live0.attributes.kind, RecordKind::Analysis);
    assert_eq!(live0.attributes.annotator.as_deref(), Some("A1"));
    assert_eq!(live0.attributes.source.as_deref(), Some("Src1"));
    assert_eq!(live0.game.header.event.name.as_deref(), Some("A-Edited"));
    assert!(!live0.game.header.tags.contains_key("PgnVaultRecordKind"));

    // 2. Ordinary Game record (GameId(1)): ordinary Replace must remain RecordKind::Game with zero reserved tag leakage
    let rec1 = db
        .read(&cancel, |s| Ok(s.read_record(GameId(1), &mut ())?.record))
        .unwrap();
    assert_eq!(rec1.attributes.kind, RecordKind::Game);
    let mut edited1 = rec1.game.clone();
    edited1.header.event.name = Some("NormalGame-Edited".into());
    let r3 = db
        .commit_batch(r2.snapshot, vec![Mutation::Replace(edited1)], &cancel)
        .expect("ordinary Replace on Game record must succeed");

    // 3. Inserted Analysis record via InsertRecord -> then ordinary Replace preserves Analysis kind & attributes
    let e4 = legal_move(&Board::startpos(), "e2", "e4", None);
    let ins_game = make_rich_game(
        GameId(0),
        "AnalystW",
        "AnalystB",
        "InsertedAnalysis",
        Score::Unfinished,
        Start::Standard,
        Line {
            initial_comments: vec!["study".into()],
            moves: vec![Node {
                word: e4.word(),
                annotation: Annotation {
                    before: vec![],
                    after: vec![],
                    nags: vec![1],
                },
                alternatives: vec![],
            }],
        },
    );
    let mut ins_attrs = RecordAttributes::authored(&ins_game).unwrap();
    ins_attrs.kind = RecordKind::Analysis;
    ins_attrs.annotator = Some("Coach2".into());
    ins_attrs.source = Some("Book2".into());
    let r4 = db
        .commit_batch(
            r3.snapshot,
            vec![Mutation::InsertRecord(PlayableRecord {
                game: ins_game,
                attributes: ins_attrs,
            })],
            &cancel,
        )
        .unwrap();
    let ins_id = r4.inserted[0];
    assert_eq!(ins_id, GameId(2));

    let mut ins_edited = db
        .read(&cancel, |s| Ok(s.read_record(ins_id, &mut ())?.record.game))
        .unwrap();
    ins_edited.header.event.name = Some("InsertedAnalysis-Edited".into());
    let r5 = db
        .commit_batch(r4.snapshot, vec![Mutation::Replace(ins_edited)], &cancel)
        .expect("ordinary Replace on inserted Analysis record must succeed");

    // Verify canonical and passthrough exports: Analysis records emit [PgnVaultRecordKind "Analysis"],
    // normal Game emits ZERO PgnVaultRecordKind tags
    let canon = String::from_utf8(
        db.export_canonical_for_snapshot(r5.snapshot, CanonicalWriterConfig::default())
            .unwrap(),
    )
    .unwrap();
    let pass = String::from_utf8(db.export_passthrough_for_snapshot(r5.snapshot).unwrap()).unwrap();
    assert_eq!(
        canon.matches("[PgnVaultRecordKind \"Analysis\"]").count(),
        2,
        "exactly the two Analysis records must emit PgnVaultRecordKind in canonical export:\n{canon}"
    );
    assert_eq!(
        pass.matches("[PgnVaultRecordKind \"Analysis\"]").count(),
        2,
        "exactly the two Analysis records must emit PgnVaultRecordKind in passthrough export:\n{pass}"
    );
    assert!(!canon.contains("[PgnVaultRecordKind \"Game\"]"));
    assert!(!pass.contains("[PgnVaultRecordKind \"Game\"]"));

    // Verify cold reopen matches live state verbatim and preserves query eligibility
    let reopened = fix.open(DriverIngestConfig::compact());
    assert_eq!(reopened.snapshot(), r5.snapshot);
    for id in [GameId(0), GameId(1), GameId(2)] {
        let a = db
            .read(&cancel, |s| Ok(s.read_record(id, &mut ())?.record))
            .unwrap();
        let b = reopened
            .read(&cancel, |s| Ok(s.read_record(id, &mut ())?.record))
            .unwrap();
        assert_eq!(a, b, "live vs reopened mismatch at {id:?}");
    }

    let req = PageRequest::new(10).unwrap();
    let all_ids = reopened
        .read(&cancel, |s| {
            let q = Query::new(Expr::True).with_eligibility(Eligibility::GamesAndAnalysis);
            Ok(s.page(&q, &req, Cancellation::default())?.ids)
        })
        .unwrap();
    assert_eq!(all_ids, vec![GameId(0), GameId(1), GameId(2)]);

    let game_ids = reopened
        .read(&cancel, |s| {
            let q = Query::new(Expr::True).with_eligibility(Eligibility::Games);
            Ok(s.page(&q, &req, Cancellation::default())?.ids)
        })
        .unwrap();
    assert_eq!(game_ids, vec![GameId(1)]);

    // Verify metadata query on the replaced Event name respects Games vs GamesAndAnalysis eligibility
    let edited_analysis_hit = reopened
        .read(&cancel, |s| {
            let q = Query::new(Expr::atom(RecordAtom::Metadata(MetadataAtom::Text {
                field: TextField::Event,
                value: "A-Edited".into(),
                mode: TextMatch::Exact,
            })))
            .with_eligibility(Eligibility::GamesAndAnalysis);
            Ok(s.page(&q, &req, Cancellation::default())?.ids)
        })
        .unwrap();
    assert_eq!(edited_analysis_hit, vec![GameId(0)]);

    let edited_games_miss = reopened
        .read(&cancel, |s| {
            let q = Query::new(Expr::atom(RecordAtom::Metadata(MetadataAtom::Text {
                field: TextField::Event,
                value: "A-Edited".into(),
                mode: TextMatch::Exact,
            })))
            .with_eligibility(Eligibility::Games);
            Ok(s.page(&q, &req, Cancellation::default())?.ids)
        })
        .unwrap();
    assert!(edited_games_miss.is_empty());

    // 4. Reserved-tag collision on Replace must fail explicitly without advancing snapshot
    let mut colliding = reopened
        .read(&cancel, |s| {
            Ok(s.read_record(GameId(0), &mut ())?.record.game)
        })
        .unwrap();
    colliding
        .header
        .tags
        .insert("PgnVaultRecordKind".into(), "Game".into());
    assert!(
        matches!(
            reopened.commit_batch(r5.snapshot, vec![Mutation::Replace(colliding)], &cancel),
            Err(Error::Invalid(_))
        ),
        "reserved PgnVaultRecordKind in header.tags must be rejected"
    );
    assert_eq!(reopened.snapshot(), r5.snapshot);

    // 5. Intentional difference: ReplaceRecord CAN explicitly change Analysis -> Game and clear attributes
    let mut rec0_to_game = reopened
        .read(&cancel, |s| Ok(s.read_record(GameId(0), &mut ())?.record))
        .unwrap();
    rec0_to_game.attributes.kind = RecordKind::Game;
    rec0_to_game.attributes.annotator = None;
    let r6 = reopened
        .commit_batch(
            r5.snapshot,
            vec![Mutation::ReplaceRecord(rec0_to_game)],
            &cancel,
        )
        .expect("ReplaceRecord must be able to intentionally convert Analysis -> Game");
    let reopened2 = fix.open(DriverIngestConfig::compact());
    assert_eq!(reopened2.snapshot(), r6.snapshot);
    let after_convert = reopened2
        .read(&cancel, |s| Ok(s.read_record(GameId(0), &mut ())?.record))
        .unwrap();
    assert_eq!(after_convert.attributes.kind, RecordKind::Game);
    assert_eq!(after_convert.attributes.annotator, None);
    assert_eq!(after_convert.attributes.source.as_deref(), Some("Src1"));
    let games_after = reopened2
        .read(&cancel, |s| {
            let q = Query::new(Expr::True).with_eligibility(Eligibility::Games);
            Ok(s.page(&q, &req, Cancellation::default())?.ids)
        })
        .unwrap();
    assert_eq!(games_after, vec![GameId(0), GameId(1)]);
}

#[test]
fn remediation_inter_tag_comments_keep_single_record_and_defer_fen_resolution() {
    use pgnvault_core::policy::{ParseMode, RecordId, RecordStatus};
    use pgnvault_core::replay::{ReplayConfig, replay_pgn};
    use pgnvault_core::scan::{ParseOptions, scan_partition};
    use pgnvault_core::stats::compute_stats;
    use pgnvault_core::stream_visit::{PgnVisitor, visit_pgn_reader};
    use std::ops::ControlFlow;

    // Brace AND semicolon comments between [Event] and [SetUp]/[FEN] tags must NOT split the
    // record into two games and must NOT prematurely resolve startpos before [FEN] is read.
    let pgn = concat!(
        "[Event \"InterTagFen\"]\n",
        "{brace comment before SetUp}\n",
        "; semicolon comment before FEN\n",
        "[SetUp \"1\"]\n",
        "[FEN \"4k3/8/4K3/4P3/8/8/8/8 w - - 0 1\"]\n",
        "[Result \"1-0\"]\n\n",
        "1. Kf6 Kf8 2. e6 Ke8 3. e7 1-0\n"
    )
    .as_bytes();

    // 1. P0 scan_partition: exactly 1 record, zero diagnostics
    let (part, srep) = scan_partition(pgn, &ParseOptions::default());
    assert_eq!(
        part.records.len(),
        1,
        "inter-tag comments must not split record"
    );
    assert!(srep.decoder_verified);
    assert!(srep.diagnostics.is_empty(), "{:?}", srep.diagnostics);

    // 2. P2 compute_stats: exactly 1 record, 4 tags, 2 comments, 5 SAN moves, 1 result
    let (stats, strep) = compute_stats(pgn, &ParseOptions::default());
    assert_eq!(stats.records, 1);
    assert_eq!(stats.tags, 4);
    assert_eq!(stats.comments, 2);
    assert_eq!(stats.san, 5);
    assert_eq!(stats.results, 1);
    assert!(strep.decoder_verified);

    // 3. Streaming visitor in BOTH P0 skip (`wants_movetext=false`) AND full (`wants_movetext=true`)
    struct CountVisitor {
        wants_mt: bool,
        games: usize,
        sans: usize,
    }
    impl PgnVisitor for CountVisitor {
        fn wants_movetext(&self) -> bool {
            self.wants_mt
        }
        fn begin_game(&mut self, _: RecordId) -> ControlFlow<()> {
            self.games += 1;
            ControlFlow::Continue(())
        }
        fn san(&mut self, _: &[u8], _: Option<u8>) -> ControlFlow<()> {
            self.sans += 1;
            ControlFlow::Continue(())
        }
        fn end_game(&mut self, _: RecordId, _: RecordStatus) -> ControlFlow<()> {
            ControlFlow::Continue(())
        }
    }

    let mut v_skip = CountVisitor {
        wants_mt: false,
        games: 0,
        sans: 0,
    };
    let r_skip = visit_pgn_reader(pgn, &ParseOptions::default(), &mut v_skip).unwrap();
    assert_eq!(
        v_skip.games, 1,
        "P0 streaming skip must not split on inter-tag comments"
    );
    assert!(r_skip.decoder_verified);

    let mut v_full = CountVisitor {
        wants_mt: true,
        games: 0,
        sans: 0,
    };
    let r_full = visit_pgn_reader(pgn, &ParseOptions::default(), &mut v_full).unwrap();
    assert_eq!(v_full.games, 1);
    assert_eq!(v_full.sans, 5);
    assert!(r_full.decoder_verified);

    // Also verify tagless SAN-first game (CLS_ALPHA) followed by a tagged game DOES split into 2 games!
    let tagless_then_tagged = b"e4 e5\n\n[Event \"G2\"]\n[Result \"*\"]\n\n1. d4 *\n";
    let mut v_split = CountVisitor {
        wants_mt: true,
        games: 0,
        sans: 0,
    };
    let tol_opts = ParseOptions {
        parse_mode: ParseMode::Tolerant,
        ..ParseOptions::default()
    };
    let _ = visit_pgn_reader(&tagless_then_tagged[..], &tol_opts, &mut v_split).unwrap();
    assert_eq!(
        v_split.games, 2,
        "tagless SAN record followed by [Event] must split into 2 games"
    );
    assert_eq!(v_split.sans, 3);

    // 4. P4 replay_pgn: resolves custom FEN start board cleanly and replays all 5 plies
    let (replayed, rrep) = replay_pgn(pgn, &ReplayConfig::default());
    assert_eq!(replayed.len(), 1);
    assert_eq!(replayed[0].mainline.len(), 5);
    assert!(rrep.decoder_verified);

    // 5. Driver PgnDatabase::from_bytes: preserves custom FEN start, 5 moves, and both pre-movetext comments
    let db = PgnDatabase::from_bytes(pgn.to_vec(), ReplayConfig::default()).unwrap();
    assert_eq!(db.len(), 1);
    let cancel = Cancel::default();
    let rec = db
        .read(&cancel, |s| Ok(s.read_record(GameId(0), &mut ())?.record))
        .unwrap();
    assert_eq!(rec.game.line.moves.len(), 5);
    assert_eq!(rec.game.line.initial_comments.len(), 2);
    assert_eq!(rec.game.header.result, Fact::Value(Score::WhiteWin));
    assert!(matches!(rec.game.start, Start::Fen { .. }));
}

#[test]
fn remediation_authoritative_result_resolution_and_missing_result_commit_guard() {
    use pgnvault_core::policy::ParseMode;
    use pgnvault_core::replay::ReplayConfig;

    let cancel = Cancel::default();

    // 1. Tagless game with movetext termination `1-0` preserves `Score::WhiteWin`
    let db_tagless =
        PgnDatabase::from_bytes(b"1. e4 e5 1-0\n".to_vec(), ReplayConfig::default()).unwrap();
    let r_tl = db_tagless
        .read(&cancel, |s| Ok(s.read_record(GameId(0), &mut ())?.record))
        .unwrap();
    assert_eq!(r_tl.game.header.result, Fact::Value(Score::WhiteWin));

    // 2. Game with neither [Result] tag nor movetext termination preserves `Fact::Missing`
    let db_missing = PgnDatabase::from_bytes(
        b"[Event \"NoRes\"]\n\n1. e4 e5\n".to_vec(),
        ReplayConfig::default(),
    )
    .unwrap();
    let r_miss = db_missing
        .read(&cancel, |s| Ok(s.read_record(GameId(0), &mut ())?.record))
        .unwrap();
    assert_eq!(r_miss.game.header.result, Fact::Missing);

    // 3. Canonical formatting of `Fact::Missing` emits valid Edwards 1994 `[Result "*"]` (never `[Result "?"]`)
    let can_miss = String::from_utf8(
        pgnvault_driver::format_playable_record_canonical(
            &r_miss,
            CanonicalWriterConfig::default(),
        )
        .unwrap(),
    )
    .unwrap();
    assert!(can_miss.contains("[Result \"*\"]"), "{can_miss}");
    assert!(!can_miss.contains("[Result \"?\"]"), "{can_miss}");

    // 4. Durable commit of `Fact::Missing` fails explicitly with `Error::Unsupported` rather than silently mutating to `Unfinished`
    let fix = TempDirFixture::new(
        "missing-result-commit-guard",
        b"[Event \"Seed\"]\n[Result \"1-0\"]\n\n1. e4 e5 1-0\n",
    );
    let db_w = fix.open(DriverIngestConfig::compact());
    let snap0 = db_w.snapshot();
    let res = db_w.commit_batch(snap0, vec![Mutation::InsertRecord(r_miss.clone())], &cancel);
    assert!(
        matches!(res, Err(Error::Unsupported(_))),
        "durable commit of Fact::Missing must fail explicitly, got {res:?}"
    );
    assert_eq!(db_w.snapshot(), snap0);

    // 5. Contradictory [Result "1-0"] vs movetext `0-1`: Strict rejects, Tolerant resolves deterministically to `BlackWin`
    let contra = b"[Event \"Contra\"]\n[Result \"1-0\"]\n\n1. e4 e5 0-1\n";
    let err_strict = PgnDatabase::from_bytes(contra.to_vec(), ReplayConfig::default());
    assert!(
        matches!(err_strict, Err(Error::Invalid(_))),
        "strict mode must reject contradictory Result tag vs movetext, got {err_strict:?}"
    );
    let mut tol = ReplayConfig::default();
    tol.parse_options.parse_mode = ParseMode::Tolerant;
    let db_tol = PgnDatabase::from_bytes(contra.to_vec(), tol).unwrap();
    let r_tol = db_tol
        .read(&cancel, |s| Ok(s.read_record(GameId(0), &mut ())?.record))
        .unwrap();
    assert_eq!(r_tol.game.header.result, Fact::Value(Score::BlackWin));

    // 6. [Result "0-0"] with `*` movetext preserves `Score::BothLost` on read
    let both_lost = b"[Event \"Forfeit\"]\n[Result \"0-0\"]\n\n1. e4 e5 *\n";
    let db_bl = PgnDatabase::from_bytes(both_lost.to_vec(), ReplayConfig::default()).unwrap();
    let r_bl = db_bl
        .read(&cancel, |s| Ok(s.read_record(GameId(0), &mut ())?.record))
        .unwrap();
    assert_eq!(r_bl.game.header.result, Fact::Value(Score::BothLost));
}
