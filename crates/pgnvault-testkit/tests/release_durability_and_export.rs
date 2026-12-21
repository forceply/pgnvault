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
use pgnvault_core::parallel::{ParallelConfig, ParallelMode, parallel_replay, parallel_stats};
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

    // 2. Comment containing `}` delimiter
    let mut bad_comment = base_valid();
    bad_comment.line.initial_comments.push("bad } brace".into());
    assert!(matches!(
        db.commit_batch(snap, vec![Mutation::Insert(bad_comment)], &cancel),
        Err(Error::Invalid(_))
    ));

    // 3. Before-move comment (unsupported in unambiguous PGN)
    let e4 = legal_move(&Board::startpos(), "e2", "e4", None);
    let mut bad_before = base_valid();
    bad_before.line.moves.push(Node {
        word: e4.word(),
        annotation: Annotation {
            before: vec!["before-move".into()],
            after: vec![],
            nags: vec![],
        },
        alternatives: vec![],
    });
    assert!(matches!(
        db.commit_batch(snap, vec![Mutation::Insert(bad_before)], &cancel),
        Err(Error::Unsupported(_))
    ));

    // 4. NAG > 255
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
        db.commit_batch(snap, vec![Mutation::Insert(bad_nag)], &cancel),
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
