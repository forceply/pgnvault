#![forbid(unsafe_code)]
use chessdb::{
    GameId,
    query::{Expr, PageRequest, Query, QueryPages},
    read::{Database, RecordRead},
    record::{Cancel, Game},
};
use gigachess::Board;
use pgnvault_core::{
    AnnotationPayload, AttachmentPoint, BorrowedLexEvent, ByteSpan, CanonicalWriter,
    CanonicalWriterConfig, CommentStyle, DiagnosticKind, LexEvent, LexMode, NullMovePolicy,
    ParseMode, ParseOptions, PgnVisitor, PublisherAnnotation, PublisherDialect, RecordId,
    RecordStatus, ReplayConfig, lex_record_with_dialect, record_layout,
    replay_movetext_with_dialect, replay_pgn_with_dialect, visit_pgn_bytes_with_dialect,
    visit_pgn_reader_with_dialect, visit_record_normalized_with_dialect,
};
use pgnvault_driver::{
    DiskIndexConfig, DiskIndexError, DiskIndexedPgnDatabase, DriverIngestConfig, PgnDatabase,
    PgnInterchangeConfig, build_disk_index_with_dialect, read_movetext_game_with_dialect,
    read_pgn_games_bytes_with_dialect, read_pgn_games_with_dialect,
    replay_config_fingerprint_with_dialect, write_pgn_game, write_pgn_movetext,
};
use std::{
    io::{self, Read},
    ops::ControlFlow,
};
const PGN: &str = "[Event \"Synthetic\"]\r\n[Result \"*\"]\r\n\r\n1. d4 d5 2. c4 e6 -/+ (2... c6 = quiet 3. Nc3) 3. Nc3 Nf6 =, quiet 4. Nf3 Be7 ∞ D $65535 *\r\n";
struct Chunk<'a> {
    bytes: &'a [u8],
    first: Option<usize>,
    cap: usize,
}
impl Read for Chunk<'_> {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        let n = out
            .len()
            .min(self.bytes.len())
            .min(self.first.take().unwrap_or(self.cap));
        out[..n].copy_from_slice(&self.bytes[..n]);
        self.bytes = &self.bytes[n..];
        Ok(n)
    }
}
fn games(bytes: &[u8], dialect: &PublisherDialect) -> Vec<Game> {
    let mut result = vec![];
    read_pgn_games_bytes_with_dialect(
        bytes,
        &PgnInterchangeConfig::default(),
        dialect,
        &Cancel::default(),
        |g| {
            result.push(g);
            Ok(())
        },
    )
    .unwrap();
    result
}
#[test]
fn exact_catalog_and_no_implicit_prose() {
    let d = PublisherDialect::with_words(&["quiet", "plan", "quiet"]).unwrap();
    assert_eq!(d.words(), &["plan", "quiet"]);
    for (s, code) in [
        ("=", 10),
        ("=,", 10),
        ("+=", 14),
        ("+/=", 14),
        ("=+", 15),
        ("=/+", 15),
        ("+/-", 16),
        ("-/+", 17),
        ("+-", 18),
        ("-+", 19),
        ("∞", 13),
        ("±", 16),
        ("∓", 17),
        ("⩲", 14),
        ("⩱", 15),
    ] {
        assert_eq!(
            d.classify(s.as_bytes()),
            Some(PublisherAnnotation::Nag(code)),
            "{s}"
        );
    }
    for s in [
        "-", "-/", "~", "N", "D", "Z", ",", ":", "⌓", "□", "quiet", "plan:",
    ] {
        assert_eq!(
            d.classify(s.as_bytes()),
            Some(PublisherAnnotation::Raw),
            "{s}"
        )
    }
    for s in [
        "Qz9", "other", "1-0", "0-0", "O-O", "--", "Z0", "e4", "e8=Q", "quietly", "!", "$10",
    ] {
        assert!(d.classify(s.as_bytes()).is_none(), "{s}")
    }
    assert!(PublisherDialect::standard().classify(b"quiet").is_none());
    assert!(PublisherDialect::with_words(&["Qz9"]).is_err());
    assert!(PublisherDialect::with_words(&["bxc"]).is_err());
    assert!(PublisherDialect::with_words(&["ab"]).is_err());
    assert!(PublisherDialect::with_words(&["quiet"; 33]).is_err());
}
#[derive(Default)]
struct Visitor {
    marks: Vec<(PublisherAnnotation, Vec<u8>, ByteSpan)>,
    moves: Vec<Vec<u8>>,
}
impl PgnVisitor for Visitor {
    fn publisher_annotation(
        &mut self,
        k: PublisherAnnotation,
        r: &[u8],
        span: ByteSpan,
    ) -> ControlFlow<()> {
        self.marks.push((k, r.to_vec(), span));
        ControlFlow::Continue(())
    }
    fn san(&mut self, s: &[u8], _: Option<u8>) -> ControlFlow<()> {
        self.moves.push(s.to_vec());
        ControlFlow::Continue(())
    }
}
#[test]
fn lexical_owned_borrowed_resident_and_every_chunk_split_match() {
    let d = PublisherDialect::with_words(&["quiet"]).unwrap();
    let opts = ParseOptions::default();
    let b = PGN.as_bytes();
    let lex =
        lex_record_with_dialect(b, 0, Some(RecordId(0)), LexMode::Normalized, &opts, &d).unwrap();
    let mut marks = vec![];
    for e in lex.events {
        match e {
            LexEvent::Nag { code, raw, span } if d.classify(raw.as_bytes()).is_some() => {
                marks.push((PublisherAnnotation::Nag(code), raw.into_bytes(), span))
            }
            LexEvent::Comment {
                style: CommentStyle::Publisher,
                text,
                span,
            } => marks.push((PublisherAnnotation::Raw, text.into_bytes(), span)),
            _ => {}
        }
    }
    for (_, raw, span) in &marks {
        assert_eq!(raw, &b[span.start as usize..span.end as usize]);
    }
    let mut bv = Vec::new();
    let mut diags = vec![];
    visit_record_normalized_with_dialect::<(), _>(
        b,
        0,
        Some(RecordId(0)),
        &opts,
        &d,
        &mut diags,
        |e, _| {
            match e {
                BorrowedLexEvent::Nag { code, raw, span }
                    if d.classify(raw.as_bytes()).is_some() =>
                {
                    bv.push((
                        PublisherAnnotation::Nag(code),
                        raw.as_bytes().to_vec(),
                        span,
                    ))
                }
                BorrowedLexEvent::Comment {
                    style: CommentStyle::Publisher,
                    text,
                    span,
                } => bv.push((PublisherAnnotation::Raw, text.as_bytes().to_vec(), span)),
                _ => {}
            }
            Ok(())
        },
    )
    .unwrap();
    assert_eq!(marks, bv);
    let mut baseline = Visitor::default();
    let rep = visit_pgn_bytes_with_dialect(b, &opts, &d, &mut baseline);
    assert_eq!(rep.error_records, 0);
    assert_eq!(baseline.marks, marks);
    for split in 1..b.len() {
        let mut v = Visitor::default();
        let rep = visit_pgn_reader_with_dialect(
            Chunk {
                bytes: b,
                first: Some(split),
                cap: b.len(),
            },
            &opts,
            &d,
            &mut v,
        )
        .unwrap();
        assert_eq!(rep.error_records, 0, "split {split}");
        assert_eq!(v.marks, marks, "split {split}");
        assert_eq!(v.moves, baseline.moves, "split {split}");
    }
    let mut v = Visitor::default();
    visit_pgn_reader_with_dialect(
        Chunk {
            bytes: b,
            first: None,
            cap: 1,
        },
        &opts,
        &d,
        &mut v,
    )
    .unwrap();
    assert_eq!(v.marks, marks);
    assert_eq!(v.moves, baseline.moves);
}
#[test]
fn publisher_full_tree_roundtrip_and_default_policy_independence() {
    let d = PublisherDialect::with_words(&["quiet"]).unwrap();
    let cfg = ReplayConfig::interchange();
    let (r, report) = replay_pgn_with_dialect(PGN.as_bytes(), &cfg, &d);
    assert!(report.diagnostics.is_empty(), "{:?}", report.diagnostics);
    assert_eq!(r[0].moves2_mainline.len(), 16);
    assert_eq!(r[0].variations.len(), 1);
    assert!(r[0].annotations.iter().any(|a| a.point
        == AttachmentPoint::AfterMove {
            ply: 4,
            branch_id: 0
        }
        && a.kind == AnnotationPayload::Nag(17)));
    let baseline = games(PGN.as_bytes(), &d);
    let g = &baseline[0];
    assert_eq!(g.line.moves.len(), 8);
    assert_eq!(g.line.moves[3].annotation.nags, vec![17]);
    assert_eq!(
        g.line.moves[3].alternatives[0].moves[0].annotation.nags,
        vec![10]
    );
    assert_eq!(
        g.line.moves[3].alternatives[0].moves[0].annotation.after,
        vec!["quiet"]
    );
    assert_eq!(g.line.moves[5].annotation.nags, vec![10]);
    assert!(g.line.moves[5].annotation.after.contains(&"quiet".into()));
    assert_eq!(g.line.moves[7].annotation.nags, vec![13, 65535]);
    for split in 1..PGN.len() {
        let mut observed = vec![];
        read_pgn_games_with_dialect(
            Chunk {
                bytes: PGN.as_bytes(),
                first: Some(split),
                cap: PGN.len(),
            },
            &PgnInterchangeConfig::default(),
            &d,
            &Cancel::default(),
            |g| {
                observed.push(g);
                Ok(())
            },
        )
        .unwrap();
        assert_eq!(observed, baseline, "split {split}");
    }
    let mut out = Vec::new();
    write_pgn_game(
        g,
        &mut out,
        &CanonicalWriterConfig::default(),
        NullMovePolicy::AllowAnalysis,
        &Cancel::default(),
    )
    .unwrap();
    let mut canon = vec![];
    pgnvault_driver::read_pgn_games_bytes(
        &out,
        &PgnInterchangeConfig::default(),
        &Cancel::default(),
        |g| {
            canon.push(g);
            Ok(())
        },
    )
    .unwrap();
    assert_eq!(canon, baseline);
    let simple = CanonicalWriter::new(CanonicalWriterConfig::default())
        .format_record_bytes_with_dialect(PGN.as_bytes(), 0, RecordId(0), &cfg, &d)
        .unwrap();
    let text = String::from_utf8(simple).unwrap();
    assert!(text.contains("$17"));
    assert!(text.contains("{quiet}"));
    assert!(text.contains("$10"));
    let (_, default_report) = pgnvault_core::replay_pgn(PGN.as_bytes(), &cfg);
    assert!(
        default_report
            .diagnostics
            .iter()
            .any(|d| d.kind == DiagnosticKind::SanMalformed)
    );
    let bad = b"1. e4 Qz9 2. Nf3 *";
    assert!(replay_movetext_with_dialect(bad, &Board::startpos(), &cfg, &d).is_err());
    let mut tol = cfg.clone();
    tol.parse_options.parse_mode = ParseMode::Tolerant;
    let recovered = replay_movetext_with_dialect(bad, &Board::startpos(), &tol, &d).unwrap();
    assert!(
        recovered
            .diagnostics
            .iter()
            .any(|d| d.kind == DiagnosticKind::SanMalformed)
    );
    assert!(matches!(
        recovered.status,
        RecordStatus::RecoveredWithErrors(_)
    ));
}
#[test]
fn bare_fragment_and_source_layout() {
    let d = PublisherDialect::with_words(&["quiet"]).unwrap();
    let cfg = ReplayConfig::interchange();
    let b = gigachess::fen::parse_fen("4k3/8/8/8/8/8/p7/4K3 b - - 0 37").unwrap();
    let text = b"37... a1=Q+ -/+ quiet";
    let r = replay_movetext_with_dialect(text, &b, &cfg, &d).unwrap();
    assert_eq!(r.moves2_mainline.len(), 2);
    assert_eq!(r.status, RecordStatus::Incomplete);
    assert_eq!(r.annotations[0].kind, AnnotationPayload::Nag(17));
    let g = read_movetext_game_with_dialect(
        text,
        &b,
        &PgnInterchangeConfig::default(),
        &d,
        &Cancel::default(),
    )
    .unwrap();
    assert_eq!(g.line.moves.len(), 1);
    assert_eq!(g.start.board().unwrap(), b);
    assert_eq!(g.line.moves[0].annotation.nags, vec![17]);
    let mut output = vec![];
    write_pgn_movetext(
        &g,
        &mut output,
        &CanonicalWriterConfig::default(),
        NullMovePolicy::AllowAnalysis,
        false,
        &Cancel::default(),
    )
    .unwrap();
    assert_eq!(
        String::from_utf8(output).unwrap(),
        "37... a1=Q+ $17 {quiet}"
    );
    assert!(
        read_movetext_game_with_dialect(
            b"[Event \"x\"] 1. e4",
            &Board::startpos(),
            &PgnInterchangeConfig::default(),
            &d,
            &Cancel::default()
        )
        .is_err()
    );
    assert!(
        read_movetext_game_with_dialect(
            b"1. e4 * 1. d4 *",
            &Board::startpos(),
            &PgnInterchangeConfig::default(),
            &d,
            &Cancel::default()
        )
        .is_err()
    );
    let x=b"[Event \"one\"]\r\n; inter-tag note\r\n[White \"two\"]\r\n{before}\r\n1. e4 ; newline\r\ne5 *";
    let layout = record_layout(x, 19, None, &ParseOptions::default()).unwrap();
    assert_eq!(layout.tags.len(), 2);
    assert_eq!(
        &x[(layout.body_start - 19) as usize..],
        b"{before}\r\n1. e4 ; newline\r\ne5 *"
    );
    for tag in layout.tags {
        assert_eq!(x[(tag.span.start - 19) as usize], b'[');
        assert_eq!(x[(tag.span.end - 20) as usize], b']');
    }
}
#[test]
fn opt_in_budget_and_cancellation_are_explicit() {
    let d = PublisherDialect::with_words(&["quiet"]).unwrap();
    let b = b"1. e4 quiet e5 *";
    let mut opts = ParseOptions::default();
    opts.budget.max_comment_bytes = 4;
    assert!(
        lex_record_with_dialect(b, 0, None, LexMode::Normalized, &opts, &d)
            .unwrap_err()
            .iter()
            .any(|d| matches!(d.kind, DiagnosticKind::BudgetExceeded(_)))
    );
    let mut v = Visitor::default();
    let r = visit_pgn_bytes_with_dialect(b, &opts, &d, &mut v);
    assert!(
        r.diagnostics
            .iter()
            .any(|d| matches!(d.kind, DiagnosticKind::BudgetExceeded(_)))
    );
    opts.budget.max_comment_bytes = 5;
    opts.budget.max_moves_per_record = 2;
    assert!(lex_record_with_dialect(b, 0, None, LexMode::Normalized, &opts, &d).is_ok());
    let mut v = Visitor::default();
    assert_eq!(
        visit_pgn_bytes_with_dialect(b, &opts, &d, &mut v).error_records,
        0
    );
    let token = pgnvault_core::CancelToken::new();
    token.cancel();
    opts.cancel = Some(token);
    assert!(lex_record_with_dialect(b, 0, None, LexMode::Normalized, &opts, &d).is_err());
    let mut v = Visitor::default();
    assert!(visit_pgn_bytes_with_dialect(b, &opts, &d, &mut v).cancelled);
}
#[test]
fn resident_and_disk_index_admission_and_passthrough() {
    use std::fs;
    let d = PublisherDialect::with_words(&["quiet"]).unwrap();
    let cfg = ReplayConfig::interchange();
    let ingest = DriverIngestConfig {
        replay: cfg.clone(),
        ..DriverIngestConfig::compact()
    };
    let db =
        PgnDatabase::from_bytes_with_dialect(PGN.as_bytes().to_vec(), ingest, d.clone()).unwrap();
    let snap = db.snapshot();
    assert_eq!(
        db.export_passthrough_for_snapshot(snap).unwrap(),
        PGN.as_bytes()
    );
    let c = Cancel::default();
    let native = db.read(&c, |s| s.read_record(GameId(0), &mut ())).unwrap();
    assert_eq!(native.record.game.line.moves[3].annotation.nags, vec![17]);
    let emitted = db
        .export_canonical_for_snapshot(snap, CanonicalWriterConfig::default())
        .unwrap();
    let canon = String::from_utf8(emitted).unwrap();
    assert!(canon.contains("$17"));
    assert!(canon.contains("{quiet}"));
    let folder = std::env::temp_dir().join(format!("pgnvault-publisher-{}", std::process::id()));
    let _ = fs::remove_dir_all(&folder);
    fs::create_dir_all(&folder).unwrap();
    let source = folder.join("input.pgn");
    let sidecar = folder.join("input.pvidx");
    fs::write(&source, PGN).unwrap();
    let dcfg = DiskIndexConfig {
        replay_config: cfg.clone(),
        ..Default::default()
    };
    build_disk_index_with_dialect(&source, &sidecar, &dcfg, &d, &c).unwrap();
    assert!(matches!(
        DiskIndexedPgnDatabase::open(&source, &sidecar, cfg.clone(), &c),
        Err(DiskIndexError::ConfigMismatch)
    ));
    assert!(matches!(
        DiskIndexedPgnDatabase::open_with_dialect(
            &source,
            &sidecar,
            cfg.clone(),
            PublisherDialect::standard(),
            &c
        ),
        Err(DiskIndexError::ConfigMismatch)
    ));
    let disk =
        DiskIndexedPgnDatabase::open_with_dialect(&source, &sidecar, cfg.clone(), d.clone(), &c)
            .unwrap();
    let loaded = disk
        .read(&c, |s| s.read_record(GameId(0), &mut ()))
        .unwrap();
    assert_eq!(loaded.record, native.record);
    let q = Query::new(Expr::True);
    let page = PageRequest::new(10).unwrap();
    assert_eq!(
        db.read(&c, |s| s.page(
            &q,
            &page,
            chessdb::query::Cancellation::default()
        ))
        .unwrap()
        .ids,
        disk.read(&c, |s| s.page(
            &q,
            &page,
            chessdb::query::Cancellation::default()
        ))
        .unwrap()
        .ids
    );
    assert_ne!(
        replay_config_fingerprint_with_dialect(&cfg, &d),
        pgnvault_driver::replay_config_fingerprint(&cfg)
    );
    assert_eq!(fs::read(&source).unwrap(), PGN.as_bytes());
    drop(disk);
    fs::remove_dir_all(&folder).unwrap();
}

#[test]
fn strict_bare_and_opt_in_incomplete_header_result() {
    use pgnvault_core::{CastlingNotation, replay_movetext};
    use pgnvault_driver::{
        read_movetext_game, read_movetext_game_with_dialect_and_castling_notation,
    };
    let board = Board::startpos();
    let d = PublisherDialect::standard();
    let mut ic = PgnInterchangeConfig::default();
    assert!(replay_movetext(b"1. e4 =", &board, &ReplayConfig::interchange()).is_err());
    for invalid in [b"1. e4 * e5 *".as_slice(), b"1. e4 * *".as_slice()] {
        assert!(replay_movetext(invalid, &board, &ReplayConfig::interchange()).is_err());
        assert!(
            replay_movetext_with_dialect(invalid, &board, &ReplayConfig::interchange(), &d)
                .is_err()
        );
        assert!(read_movetext_game(invalid, &board, &ic, &Cancel::default()).is_err());
    }
    assert!(read_movetext_game(b"1. e4 =", &board, &ic, &Cancel::default()).is_err());
    let empty = read_movetext_game(b"", &board, &ic, &Cancel::default()).unwrap();
    assert!(empty.line.moves.is_empty());
    let alias = b"1. e4 e5 2. Nf3 Nc6 3. Bc4 Nf6 4. 0-0 =";
    assert!(read_movetext_game_with_dialect(alias, &board, &ic, &d, &Cancel::default()).is_err());
    let g = read_movetext_game_with_dialect_and_castling_notation(
        alias,
        &board,
        &ic,
        &d,
        CastlingNotation::Tolerant,
        &Cancel::default(),
    )
    .unwrap();
    assert_eq!(g.line.moves.len(), 7);
    assert_eq!(g.line.moves[6].annotation.nags, vec![10]);
    let mut absent = vec![];
    ic.require_termination = false;
    pgnvault_driver::read_pgn_games_bytes(
        b"[Result \"*\"]\n\n1. e4",
        &ic,
        &Cancel::default(),
        |g| {
            absent.push(g);
            Ok(())
        },
    )
    .unwrap();
    assert_eq!(
        absent[0].header.result,
        chessdb::metadata::Fact::Value(chessdb::metadata::Score::Unfinished)
    );
    let mut marked = vec![];
    pgnvault_driver::read_pgn_games_bytes(
        b"[Result \"*\"]\n\n1. e4 *",
        &ic,
        &Cancel::default(),
        |g| {
            marked.push(g);
            Ok(())
        },
    )
    .unwrap();
    assert_eq!(absent, marked);
    assert!(
        pgnvault_driver::read_pgn_games_bytes(
            b"[Result \"1-0\"]\n\n1. e4 *",
            &ic,
            &Cancel::default(),
            |_| Ok(())
        )
        .is_err()
    );
}
#[test]
fn cumulative_publisher_budget_cannot_be_evaded_by_small_tokens() {
    let b = b"1. e4 = = e5 *";
    let d = PublisherDialect::standard();
    let mut opts = ParseOptions::default();
    opts.budget.max_working_memory_bytes = 129;
    let e = lex_record_with_dialect(b, 0, None, LexMode::Normalized, &opts, &d).unwrap_err();
    assert!(e.iter().any(|d| matches!(
        d.kind,
        DiagnosticKind::BudgetExceeded(pgnvault_core::BudgetDimension::WorkingMemoryBytes)
    )));
    let mut v = Visitor::default();
    let report = visit_pgn_bytes_with_dialect(b, &opts, &d, &mut v);
    assert!(report.diagnostics.iter().any(|d| matches!(
        d.kind,
        DiagnosticKind::BudgetExceeded(pgnvault_core::BudgetDimension::WorkingMemoryBytes)
    )));
    let mut diags = vec![];
    assert!(
        visit_record_normalized_with_dialect::<(), _>(
            b,
            0,
            None,
            &opts,
            &d,
            &mut diags,
            |_, _| Ok(())
        )
        .is_err()
    );
    opts.budget.max_working_memory_bytes = 130;
    assert!(lex_record_with_dialect(b, 0, None, LexMode::Normalized, &opts, &d).is_ok());
    let mut v = Visitor::default();
    assert_eq!(
        visit_pgn_bytes_with_dialect(b, &opts, &d, &mut v).error_records,
        0
    );
    // A new record resets the annotation budget, including rolling reader boundaries.
    let b = b"1. e4 = * 1. d4 = *";
    opts.budget.max_working_memory_bytes = 65;
    let mut v = Visitor::default();
    let rep = visit_pgn_reader_with_dialect(
        Chunk {
            bytes: b,
            first: None,
            cap: 1,
        },
        &opts,
        &d,
        &mut v,
    )
    .unwrap();
    assert_eq!(rep.error_records, 0);
    assert_eq!(v.marks.len(), 2);
}
