//! Paired benchmark harness comparing `Compact`, `Checkpointed`, and `FullSnapshots`
//! on the same PGN snapshot for `Q0`–`Q3` latency, RSS (`VmHWM`), anchor counts,
//! and exact query-result parity.
//!
//! Run with:
//!   cargo bench -p pgnvault-testkit --bench snapshot_policy_bench
//!
//! Optional environment variables:
//!   PGNVAULT_POLICY_GAMES=500       (default: 500)
//!   PGNVAULT_POLICY_ROUNDS=5        (default: 5)
//!   PGNVAULT_POLICY_STRIDE=16       (default: 16)

#![forbid(unsafe_code)]

use std::fs;
use std::hint::black_box;
use std::time::{Duration, Instant};

use chessdb::MoveNumbering;
use chessdb::annotation::{
    Criterion as AnnCriterion, Inventory, Predicate as AnnPredicate, Scope as AnnScope,
};
use chessdb::metadata::{NumberField, PlayerSide, RatingKind, TextField};
use chessdb::query::{
    BoardAtom, Cancellation, ExactPosition, Expr, MetadataAtom, PageRequest, PositionSearch, Query,
    QueryPages, RecordAtom, VariationScope, Window,
};
use chessdb::read::{Database, SearchCount};
use chessdb::record::Cancel;
use chessdb::text::TextMatch;
use gigachess::Board;
use pgnvault_core::writer::CanonicalWriterConfig;
use pgnvault_driver::{DriverIngestConfig, PgnDatabase, SnapshotPolicy};
use pgnvault_testkit::expect::legal_move;

const SAMPLE_GAMES: [(&str, &str); 3] = [
    (
        "1-0",
        "1. e4 e5 2. Nf3 Nc6 3. Bb5 a6 4. Ba4 Nf6 5. O-O Be7 6. Re1 b5 7. Bb3 d6 {Indian transpose} 1-0",
    ),
    (
        "0-1",
        "1. d4 Nf6 2. c4 e6 (2... g6 3. Nc3 Bg7 4. e4 d6) 3. Nc3 d5 4. Bg5 Be7 1-0",
    ),
    (
        "1/2-1/2",
        "1. e4 c5 2. Nf3 d6 3. d4 cxd4 4. Nxd4 Nf6 5. Nc3 a6 1/2-1/2",
    ),
];

fn build_corpus(games: usize) -> Vec<u8> {
    let mut out = Vec::with_capacity(games * 260);
    for i in 0..games {
        let (res, moves) = SAMPLE_GAMES[i % SAMPLE_GAMES.len()];
        let white = if i % 2 == 0 { "Alpha" } else { "Gamma" };
        let black = if i % 2 == 0 { "Beta" } else { "Delta" };
        let year = if i % 100 == 0 { 2026 } else { 2025 };
        let elo = if i % 100 == 0 { 2760 } else { 2450 };
        let line = format!(
            "[Event \"PolicyBench\"]\n[Site \"Jerusalem\"]\n[Date \"{}.12.20\"]\n[Round \"{}\"]\n[White \"{}\"]\n[Black \"{}\"]\n[WhiteElo \"{}\"]\n[Result \"{}\"]\n\n{}\n\n",
            year,
            i + 1,
            white,
            black,
            elo,
            res,
            moves
        );
        out.extend_from_slice(line.as_bytes());
    }
    out
}

fn read_vm_hwm_kib() -> u64 {
    let Ok(status) = fs::read_to_string("/proc/self/status") else {
        return 0;
    };
    for line in status.lines() {
        if let Some(rest) = line.strip_prefix("VmHWM:") {
            let digits: String = rest.chars().filter(|c| c.is_ascii_digit()).collect();
            if let Ok(kb) = digits.parse::<u64>() {
                return kb;
            }
        }
    }
    0
}

fn percentile_us(samples: &[Duration], pct: f64) -> f64 {
    if samples.is_empty() {
        return 0.0;
    }
    let mut sorted: Vec<f64> = samples.iter().map(|d| d.as_secs_f64() * 1e6).collect();
    sorted.sort_by(f64::total_cmp);
    let idx = ((sorted.len() - 1) as f64 * pct).round() as usize;
    sorted[idx.min(sorted.len() - 1)]
}

fn main() {
    let games = std::env::var("PGNVAULT_POLICY_GAMES")
        .ok()
        .and_then(|v| v.parse::<usize>().ok())
        .filter(|&n| n > 0)
        .unwrap_or(500);
    let rounds = std::env::var("PGNVAULT_POLICY_ROUNDS")
        .ok()
        .and_then(|v| v.parse::<usize>().ok())
        .filter(|&n| n > 0)
        .unwrap_or(5);
    let stride = std::env::var("PGNVAULT_POLICY_STRIDE")
        .ok()
        .and_then(|v| v.parse::<u16>().ok())
        .filter(|&n| n > 0)
        .unwrap_or(16);

    let corpus = build_corpus(games);

    let mut target_board = Board::startpos();
    for (f, t) in [("e2", "e4"), ("e7", "e5"), ("g1", "f3"), ("b8", "c6")] {
        let mv = legal_move(&target_board, f, t, None);
        target_board.play(mv).unwrap();
    }
    let target = ExactPosition::from_board(&target_board);
    let win_main = Window::new(1, 30, 1, MoveNumbering::Fen, VariationScope::Mainline).unwrap();
    let win_all = Window::new(1, 30, 1, MoveNumbering::Fen, VariationScope::AllVariations).unwrap();

    let q0 = Query::new(Expr::atom(RecordAtom::Metadata(MetadataAtom::Text {
        field: TextField::White,
        value: "Alpha".into(),
        mode: TextMatch::Exact,
    })));
    let q1 = Query::new(Expr::atom(RecordAtom::Exists(
        PositionSearch::new(Expr::atom(BoardAtom::Exact(target.clone())), win_main).unwrap(),
    )));
    let q2 = Query::new(Expr::atom(RecordAtom::Exists(
        PositionSearch::new(Expr::atom(BoardAtom::Exact(target.clone())), win_all).unwrap(),
    )));
    let target_sel = target.clone();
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

    let q3_sel = Query::new(Expr::All(vec![
        Expr::atom(RecordAtom::Metadata(MetadataAtom::Text {
            field: TextField::White,
            value: "Alpha".into(),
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
            max: Some(2850),
        })),
        Expr::atom(RecordAtom::Exists(
            PositionSearch::new(Expr::atom(BoardAtom::Exact(target_sel)), win_main).unwrap(),
        )),
    ]));

    let configs = [
        ("compact", DriverIngestConfig::compact()),
        ("checkpointed", DriverIngestConfig::checkpointed(stride)),
        ("full_snapshots", DriverIngestConfig::full_snapshots()),
    ];

    let mut parity_ref: Option<(u64, u64, u64, u64, u64)> = None;

    println!(
        "policy,games,anchors,pruned_cand,vm_hwm_kib,q0_p50_us,q1_p50_us,q2_p50_us,q3_p50_us,q3_sel_p50_us,q3_sel_p95_us,exp_pass_ms,exp_canon_ms"
    );
    for (label, cfg) in configs {
        let db = PgnDatabase::from_bytes_with_config(corpus.as_slice(), cfg).unwrap();
        assert_eq!(db.source_bytes(), corpus.as_slice());

        let cancel = Cancel::default();
        let req = PageRequest::new(1000).unwrap();

        let parity = db
            .read(&cancel, |s| {
                let c0 = s.query_count(&q0)?;
                let c1 = s.query_count(&q1)?;
                let c2 = s.query_count(&q2)?;
                let c3 = s.query_count(&q3)?;
                let c3_sel = s.query_count(&q3_sel)?;
                Ok::<_, chessdb::record::Error>((c0, c1, c2, c3, c3_sel))
            })
            .unwrap();
        if let Some(expected) = parity_ref {
            assert_eq!(parity, expected, "parity mismatch for policy {label}");
        } else {
            parity_ref = Some(parity);
        }

        let pruned_cand = {
            let idx = db.metadata_index();
            let mut ids = idx.lookup_white_exact("Alpha").to_vec();
            let years = idx.lookup_year_range(2026, 2026);
            let elos = idx.lookup_white_elo_range(2700, 2850);
            ids.retain(|id| years.binary_search(id).is_ok() && elos.binary_search(id).is_ok());
            ids.len()
        };

        let mut d0 = Vec::with_capacity(rounds);
        let mut d1 = Vec::with_capacity(rounds);
        let mut d2 = Vec::with_capacity(rounds);
        let mut d3 = Vec::with_capacity(rounds);
        let mut d3_sel = Vec::with_capacity(rounds);
        let mut exp_pass = Vec::with_capacity(rounds);
        let mut exp_canon = Vec::with_capacity(rounds);
        let snap = db.snapshot();

        for _ in 0..rounds {
            let t0 = Instant::now();
            let p0 = db
                .read(&cancel, |s| s.page(&q0, &req, Cancellation::default()))
                .unwrap();
            black_box(&p0);
            d0.push(t0.elapsed());

            let t1 = Instant::now();
            let p1 = db
                .read(&cancel, |s| s.page(&q1, &req, Cancellation::default()))
                .unwrap();
            black_box(&p1);
            d1.push(t1.elapsed());

            let t2 = Instant::now();
            let p2 = db
                .read(&cancel, |s| s.page(&q2, &req, Cancellation::default()))
                .unwrap();
            black_box(&p2);
            d2.push(t2.elapsed());

            let t3 = Instant::now();
            let p3 = db
                .read(&cancel, |s| s.page(&q3, &req, Cancellation::default()))
                .unwrap();
            black_box(&p3);
            d3.push(t3.elapsed());

            let t3s = Instant::now();
            let p3s = db
                .read(&cancel, |s| s.page(&q3_sel, &req, Cancellation::default()))
                .unwrap();
            black_box(&p3s);
            d3_sel.push(t3s.elapsed());

            let tp = Instant::now();
            let out_p = db.export_passthrough_for_snapshot(snap).unwrap();
            black_box(&out_p);
            exp_pass.push(tp.elapsed());

            let tc = Instant::now();
            let out_c = db
                .export_canonical_for_snapshot(snap, CanonicalWriterConfig::default())
                .unwrap();
            black_box(&out_c);
            exp_canon.push(tc.elapsed());
        }

        let hwm = read_vm_hwm_kib();
        let policy_name = match db.snapshot_policy() {
            SnapshotPolicy::Compact => label,
            SnapshotPolicy::Checkpointed { .. } => label,
            SnapshotPolicy::FullSnapshots => label,
        };
        println!(
            "{},{},{},{},{},{:.1},{:.1},{:.1},{:.1},{:.1},{:.1},{:.2},{:.2}",
            policy_name,
            db.len(),
            db.anchor_count(),
            pruned_cand,
            hwm,
            percentile_us(&d0, 0.5),
            percentile_us(&d1, 0.5),
            percentile_us(&d2, 0.5),
            percentile_us(&d3, 0.5),
            percentile_us(&d3_sel, 0.5),
            percentile_us(&d3_sel, 0.95),
            percentile_us(&exp_pass, 0.5) / 1000.0,
            percentile_us(&exp_canon, 0.5) / 1000.0,
        );
    }
}
