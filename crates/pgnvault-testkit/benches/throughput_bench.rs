//! Zero-dependency release benchmark harness measuring `pgnvault-core` (`P0`–`P8`)
//! and `pgnvault-driver` (`Q0`–`Q3`) throughput on a deterministically generated
//! multi-thousand-game PGN corpus.
//!
//! Run with:
//!   cargo bench -p pgnvault-testkit --bench throughput_bench
//!
//! Optional environment variables:
//!   PGNVAULT_BENCH_GAMES=4000   (default: 4000 games)
//!   PGNVAULT_BENCH_ROUNDS=7     (default: 7 timed rounds after 1 warmup round)

#![forbid(unsafe_code)]

use std::hint::black_box;
use std::time::{Duration, Instant};

use chessdb::MoveNumbering;
use chessdb::annotation::{
    Criterion as AnnCriterion, Inventory, Predicate as AnnPredicate, Scope as AnnScope,
};
use chessdb::metadata::{Score, TextField};
use chessdb::query::{
    BoardAtom, Cancellation, ExactPosition, Expr, MetadataAtom, PageRequest, PositionSearch, Query,
    QueryPages, RecordAtom, Sort, VariationScope, Window,
};
use chessdb::read::{
    Database, OpeningPreparationLimits, OpeningRows, OpeningStatistics, PreparedOpeningExplorer,
    SearchCount,
};
use chessdb::record::Cancel;
use chessdb::text::TextMatch;
use gigachess::Board;
use pgnvault_core::lex::lex_record;
use pgnvault_core::parallel::{ParallelConfig, ParallelMode, parallel_replay, parallel_stats};
use pgnvault_core::policy::{LexMode, VariantMode};
use pgnvault_core::replay::{ReplayConfig, replay_pgn};
use pgnvault_core::scan::{ParseOptions, extract_record_tags, scan_partition};
use pgnvault_core::source::scan_partition_reader;
use pgnvault_core::stats::compute_stats;
use pgnvault_core::writer::{CanonicalWriter, CanonicalWriterConfig, PassthroughWriter};
use pgnvault_driver::PgnDatabase;
use pgnvault_testkit::expect::legal_move;

/// 6 distinct, 100% legal template games covering openings, transpositions,
/// comments, symbolic/numeric NAGs, and nested RAV variations.
const TEMPLATES: [(&str, &str); 6] = [
    // 0: Ruy Lopez with comments + symbolic/numeric NAGs
    (
        "1-0",
        "1. e4 e5 2. Nf3 Nc6 3. Bb5 a6 4. Ba4 Nf6 5. O-O Be7 6. Re1 b5 7. Bb3 d6 \
         8. c3 O-O 9. h3 Na5 10. Bc2 c5 11. d4 Qc7 {Chigorin structure} 12. Nbd2! \
         cxd4 13. cxd4 Nc6 14. Nb3 a5 15. Be3 a4 16. Nbd2 Bd7 $1 1-0",
    ),
    // 1: Queen's Gambit Declined (transposition A: d4 Nf6 c4 e6) + RAV + Indian comment
    (
        "1-0",
        "1. d4 Nf6 2. c4 e6 {Indian transpose} (2... g6 3. Nc3 Bg7 4. e4 d6) \
         3. Nc3 d5 4. Bg5 Be7 5. e3 O-O 6. Nf3 Nbd7 7. Rc1 c6 8. Bd3 dxc4 \
         9. Bxc4 Nd5 10. Bxe7 Qxe7 11. O-O Nxc3 12. Rxc3 e5 1-0",
    ),
    // 2: English -> QGD (transposition B: c4 e6 d4 Nf6) + NAG $1
    (
        "0-1",
        "1. c4 e6 2. d4 Nf6 $1 3. Nf3 d5 4. Nc3 Be7 5. Bf4 O-O 6. e3 c5 \
         7. dxc5 Bxc5 8. Qc2 Nc6 9. a3 Qa5 10. Rd1 Be7 11. Nd2 e5 12. Bg5 d4 0-1",
    ),
    // 3: Sicilian Najdorf with sibling + nested RAVs
    (
        "1/2-1/2",
        "1. e4 c5 2. Nf3 d6 3. d4 cxd4 4. Nxd4 Nf6 5. Nc3 a6 \
         6. Be3 (6. Bg5 e6 7. f4 Be7 (7... Qb6 8. Qd2 Qxb2)) (6. Be2 e5 7. Nb3 Be7) \
         6... e5 7. Nb3 Be6 8. f3 Be7 9. Qd2 O-O 10. O-O-O Nbd7 1/2-1/2",
    ),
    // 4: French Winawer with capture/check SAN & comments
    (
        "1-0",
        "1. e4 e6 2. d4 d5 3. Nc3 Bb4 4. e5 c5 5. a3 Bxc3+ 6. bxc3 Ne7 \
         7. Qg4 Qc7 {poisoned pawn} 8. Qxg7 Rg8 9. Qxh7 cxd4 10. Ne2 Nbc6 \
         11. f4 Bd7 12. Qd3 dxc3 13. Nxc3 a6 1-0",
    ),
    // 5: Italian Giuoco Piano with star termination
    (
        "*",
        "1. e4 e5 2. Nf3 Nc6 3. Bc4 Bc5 4. c3 Nf6 5. d3 d6 6. O-O a6 \
         7. Bb3 Ba7 8. Nbd2 O-O 9. h3 h6 10. Re1 Re8 11. Nf1 Be6 12. Ng3!? *",
    ),
];

const PLAYERS_W: [&str; 8] = [
    "Alpha",
    "Carlsen",
    "Nakamura",
    "Caruana",
    "Nepomniachtchi",
    "Ding",
    "Gukesh",
    "Praggnanandhaa",
];
const PLAYERS_B: [&str; 8] = [
    "Beta",
    "Firouzja",
    "Keymer",
    "Abdusattorov",
    "Erigaisi",
    "So",
    "Anand",
    "Giri",
];
const EVENTS: [&str; 4] = [
    "PgnVault Open",
    "Jerusalem Masters",
    "Candidates Classic",
    "Speed Chess Cup",
];
const SITES: [&str; 4] = ["Jerusalem", "Wijk aan Zee", "Stavanger", "Reykjavik"];

fn generate_corpus(num_games: usize) -> Vec<u8> {
    // ~450 bytes per game average
    let mut out = String::with_capacity(num_games * 480);
    for i in 0..num_games {
        let (result, movetext) = TEMPLATES[i % TEMPLATES.len()];
        let white = PLAYERS_W[i % PLAYERS_W.len()];
        let black = PLAYERS_B[(i / 3) % PLAYERS_B.len()];
        let event = EVENTS[i % EVENTS.len()];
        let site = SITES[(i / 5) % SITES.len()];
        let year = 2018 + (i % 9);
        let month = 1 + (i % 12);
        let day = 1 + (i % 28);
        let w_elo = 2400 + ((i * 17) % 450);
        let b_elo = 2400 + ((i * 23) % 450);
        let round = 1 + (i % 11);

        out.push_str(&format!(
            "[Event \"{event}\"]\n\
             [Site \"{site}\"]\n\
             [Date \"{year}.{month:02}.{day:02}\"]\n\
             [Round \"{round}\"]\n\
             [White \"{white}\"]\n\
             [Black \"{black}\"]\n\
             [Result \"{result}\"]\n\
             [WhiteElo \"{w_elo}\"]\n\
             [BlackElo \"{b_elo}\"]\n\
             \n\
             {movetext}\n\n"
        ));
    }
    out.into_bytes()
}

struct BenchResult {
    name: &'static str,
    median_ms: f64,
    min_ms: f64,
    max_ms: f64,
    mib_per_s: f64,
    games_per_s: f64,
    extra: String,
}

fn measure<F, R>(
    name: &'static str,
    rounds: usize,
    bytes: usize,
    games: usize,
    extra: String,
    mut f: F,
) -> BenchResult
where
    F: FnMut() -> R,
{
    // 1 warmup round
    black_box(f());

    let mut samples: Vec<Duration> = Vec::with_capacity(rounds);
    for _ in 0..rounds {
        let t0 = Instant::now();
        black_box(f());
        samples.push(t0.elapsed());
    }
    samples.sort_unstable();
    let median = samples[samples.len() / 2];
    let min = samples[0];
    let max = samples[samples.len() - 1];

    let secs = median.as_secs_f64().max(1e-9);
    let mib = (bytes as f64) / (1024.0 * 1024.0);
    BenchResult {
        name,
        median_ms: median.as_secs_f64() * 1000.0,
        min_ms: min.as_secs_f64() * 1000.0,
        max_ms: max.as_secs_f64() * 1000.0,
        mib_per_s: mib / secs,
        games_per_s: (games as f64) / secs,
        extra,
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

fn variation_target_board() -> Board {
    let mut b = Board::startpos();
    for (f, t) in [("d2", "d4"), ("g8", "f6"), ("c2", "c4"), ("g7", "g6")] {
        let mv = legal_move(&b, f, t, None);
        b.play(mv).unwrap();
    }
    b
}

fn main() {
    let num_games: usize = std::env::var("PGNVAULT_BENCH_GAMES")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(4_000);
    let rounds: usize = std::env::var("PGNVAULT_BENCH_ROUNDS")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(7)
        .max(3);
    let max_workers = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(4);

    let corpus = generate_corpus(num_games);
    let bytes = corpus.len();
    let mib = (bytes as f64) / (1024.0 * 1024.0);

    let opts = ParseOptions::default();
    let replay_cfg = ReplayConfig {
        variant_mode: VariantMode::AutoFromTag,
        parse_options: opts.clone(),
        ..ReplayConfig::default()
    };

    // Baseline verification & corpus summary
    let (partition, scan_rep) = scan_partition(&corpus, &opts);
    assert_eq!(partition.records.len(), num_games);
    assert!(scan_rep.decoder_verified);
    let (stats, _) = compute_stats(&corpus, &opts);
    let (replayed, replay_rep) = replay_pgn(&corpus, &replay_cfg);
    assert_eq!(replayed.len(), num_games);
    assert_eq!(replay_rep.error_records, 0);
    let total_mainline_plies: u64 = replayed.iter().map(|r| r.mainline.len() as u64).sum();

    println!("================================================================================");
    println!("PgnVault Release Throughput Benchmark (P0–P8 & Q0–Q3)");
    println!("================================================================================");
    println!(
        "Corpus: {} games | {:.2} MiB ({} bytes) | {} tags | {} SAN | {} comments | {} RAVs | {} mainline plies",
        stats.records,
        mib,
        bytes,
        stats.tags,
        stats.san,
        stats.comments,
        stats.variations,
        total_mainline_plies
    );
    println!(
        "Config: {} timed rounds (+1 warmup) | available_parallelism = {} | arch = {}",
        rounds,
        max_workers,
        std::env::consts::ARCH
    );
    println!("--------------------------------------------------------------------------------");

    let mut results: Vec<BenchResult> = Vec::new();

    // P0: Structural partition scan
    results.push(measure(
        "P0_scan_partition",
        rounds,
        bytes,
        num_games,
        String::new(),
        || {
            let (p, _) = scan_partition(&corpus, &opts);
            p.records.len()
        },
    ));

    // P1: Tag extraction across all records
    results.push(measure(
        "P1_extract_tags",
        rounds,
        bytes,
        num_games,
        String::new(),
        || {
            let mut count = 0usize;
            for rec in &partition.records {
                let slice =
                    &corpus[rec.trimmed_range.start as usize..rec.trimmed_range.end as usize];
                let (tags, _, _) =
                    extract_record_tags(slice, rec.trimmed_range.start, Some(rec.id), &opts)
                        .unwrap();
                count += tags.len();
            }
            count
        },
    ));

    // P2: Seven-counter stats
    results.push(measure(
        "P2_compute_stats",
        rounds,
        bytes,
        num_games,
        String::new(),
        || {
            let (st, _) = compute_stats(&corpus, &opts);
            st.san
        },
    ));

    // P3: Normalized lexical projection across all records
    results.push(measure(
        "P3_lex_normalized",
        rounds,
        bytes,
        num_games,
        String::new(),
        || {
            let mut evs = 0usize;
            for rec in &partition.records {
                let slice =
                    &corpus[rec.trimmed_range.start as usize..rec.trimmed_range.end as usize];
                let lexed = lex_record(
                    slice,
                    rec.trimmed_range.start,
                    Some(rec.id),
                    LexMode::Normalized,
                    &opts,
                )
                .unwrap();
                evs += lexed.events.len();
            }
            evs
        },
    ));

    // P4/P5: Full semantic mainline + RAV replay
    let p45 = measure(
        "P4_P5_replay_full",
        rounds,
        bytes,
        num_games,
        format!("{} plies", total_mainline_plies),
        || {
            let (recs, _) = replay_pgn(&corpus, &replay_cfg);
            recs.len()
        },
    );
    let p45_median = p45.median_ms;
    results.push(p45);

    // P6: PassthroughWriter
    results.push(measure(
        "P6_writer_passthrough",
        rounds,
        bytes,
        num_games,
        String::new(),
        || {
            let out = PassthroughWriter::reconstruct_partition(&corpus, &partition);
            out.len()
        },
    ));

    // P6: CanonicalWriter (all games)
    let canon_writer = CanonicalWriter::new(CanonicalWriterConfig::default());
    results.push(measure(
        "P6_writer_canonical",
        rounds,
        bytes,
        num_games,
        String::new(),
        || {
            let mut out_bytes = 0usize;
            for rec in &partition.records {
                let slice =
                    &corpus[rec.trimmed_range.start as usize..rec.trimmed_range.end as usize];
                let buf = canon_writer
                    .format_record_bytes(slice, rec.trimmed_range.start, rec.id, &replay_cfg)
                    .unwrap();
                out_bytes += buf.len();
            }
            out_bytes
        },
    ));

    // P7: Bounded streaming scan (64 KiB buffer)
    results.push(measure(
        "P7_stream_scan_64k",
        rounds,
        bytes,
        num_games,
        String::new(),
        || {
            let (p, _) = scan_partition_reader(corpus.as_slice(), &opts);
            p.records.len()
        },
    ));

    // P8: Parallel stats (1w vs 4w vs max, OneShot + Preindexed) with parity check
    let p8_st_1 = measure(
        "P8_par_stats_1w_oneshot",
        rounds,
        bytes,
        num_games,
        String::new(),
        || {
            let (st, _) = parallel_stats(
                &corpus,
                ParallelConfig {
                    mode: ParallelMode::OneShot,
                    workers: 1,
                },
                &opts,
                None,
            );
            assert_eq!(st, stats);
            st.san
        },
    );
    let st_1_ms = p8_st_1.median_ms;
    results.push(p8_st_1);

    let p8_st_max = measure(
        "P8_par_stats_max_oneshot",
        rounds,
        bytes,
        num_games,
        format!("w={max_workers}"),
        || {
            let (st, _) = parallel_stats(
                &corpus,
                ParallelConfig {
                    mode: ParallelMode::OneShot,
                    workers: max_workers,
                },
                &opts,
                None,
            );
            assert_eq!(st, stats);
            st.san
        },
    );
    let st_speedup = st_1_ms / p8_st_max.median_ms.max(1e-9);
    results.push(BenchResult {
        extra: format!("w={max_workers} ({st_speedup:.2}x vs 1w)"),
        ..p8_st_max
    });

    // P8: Parallel replay (OneShot & Preindexed at max workers)
    let p8_rp_one = measure(
        "P8_par_replay_max_oneshot",
        rounds,
        bytes,
        num_games,
        String::new(),
        || {
            let (recs, _) = parallel_replay(
                &corpus,
                ParallelConfig {
                    mode: ParallelMode::OneShot,
                    workers: max_workers,
                },
                &replay_cfg,
                None,
            );
            assert_eq!(recs.len(), num_games);
            recs.len()
        },
    );
    let rp_one_speedup = p45_median / p8_rp_one.median_ms.max(1e-9);
    results.push(BenchResult {
        extra: format!("w={max_workers} ({rp_one_speedup:.2}x vs seq)"),
        ..p8_rp_one
    });

    let p8_rp_pre = measure(
        "P8_par_replay_max_preidx",
        rounds,
        bytes,
        num_games,
        String::new(),
        || {
            let (recs, _) = parallel_replay(
                &corpus,
                ParallelConfig {
                    mode: ParallelMode::Preindexed,
                    workers: max_workers,
                },
                &replay_cfg,
                Some(&partition),
            );
            assert_eq!(recs.len(), num_games);
            recs.len()
        },
    );
    let rp_pre_speedup = p45_median / p8_rp_pre.median_ms.max(1e-9);
    results.push(BenchResult {
        extra: format!("w={max_workers} ({rp_pre_speedup:.2}x vs seq)"),
        ..p8_rp_pre
    });

    // Driver index load
    results.push(measure(
        "Driver_from_bytes_load",
        rounds,
        bytes,
        num_games,
        String::new(),
        || {
            let db = PgnDatabase::from_bytes(corpus.clone(), replay_cfg.clone()).unwrap();
            db.len()
        },
    ));

    // Build PgnDatabase once for Q0–Q3 benchmarks
    let db = PgnDatabase::from_bytes(corpus.clone(), replay_cfg.clone()).unwrap();
    let target_board = transposition_target_board();
    let target = ExactPosition::from_board(&target_board);
    let var_board = variation_target_board();
    let var_target = ExactPosition::from_board(&var_board);

    let win_main = Window::new(1, 30, 1, MoveNumbering::Fen, VariationScope::Mainline).unwrap();
    let win_all = Window::new(1, 30, 1, MoveNumbering::Fen, VariationScope::AllVariations).unwrap();

    // Q0: Metadata filter (White == "Carlsen" AND Score == WhiteWin)
    let q0 = Query::new(
        Expr::atom(RecordAtom::Metadata(MetadataAtom::Text {
            field: TextField::White,
            value: "Carlsen".into(),
            mode: TextMatch::Exact,
        }))
        .and(Expr::atom(RecordAtom::Metadata(MetadataAtom::Score(
            Score::WhiteWin,
        )))),
    );
    let q0_hits = db.read(&Cancel::default(), |s| s.query_count(&q0)).unwrap();
    results.push(measure(
        "Q0_metadata_count_page",
        rounds,
        bytes,
        num_games,
        format!("hits={q0_hits}"),
        || {
            db.read(&Cancel::default(), |s| {
                let p = s.page(
                    &q0,
                    &PageRequest::new(50).unwrap().with_total(),
                    Cancellation::default(),
                )?;
                Ok(p.exact_total.unwrap_or(0))
            })
            .unwrap()
        },
    ));

    // Q1: Mainline exact transposition position search
    let q1 = Query::new(Expr::atom(RecordAtom::Exists(
        PositionSearch::new(Expr::atom(BoardAtom::Exact(target.clone())), win_main).unwrap(),
    )));
    let q1_hits = db.read(&Cancel::default(), |s| s.query_count(&q1)).unwrap();
    results.push(measure(
        "Q1_exact_pos_mainline",
        rounds,
        bytes,
        num_games,
        format!("hits={q1_hits}"),
        || db.read(&Cancel::default(), |s| s.query_count(&q1)).unwrap(),
    ));

    // Q2: Variation-scoped exact position search (AllVariations)
    let q2 = Query::new(Expr::atom(RecordAtom::Exists(
        PositionSearch::new(Expr::atom(BoardAtom::Exact(var_target)), win_all).unwrap(),
    )));
    let q2_hits = db.read(&Cancel::default(), |s| s.query_count(&q2)).unwrap();
    results.push(measure(
        "Q2_exact_pos_all_ravs",
        rounds,
        bytes,
        num_games,
        format!("hits={q2_hits}"),
        || db.read(&Cancel::default(), |s| s.query_count(&q2)).unwrap(),
    ));

    // Q3: Compound metadata + board + annotation query
    let q3 = Query::new(
        Expr::atom(RecordAtom::Metadata(MetadataAtom::Score(Score::WhiteWin)))
            .and(Expr::atom(RecordAtom::Exists(
                PositionSearch::new(Expr::atom(BoardAtom::Exact(target.clone())), win_main)
                    .unwrap(),
            )))
            .and(Expr::atom(RecordAtom::Annotation(AnnPredicate::new(
                AnnScope::MainlineMove,
                AnnCriterion::Text {
                    value: "Indian".into(),
                    mode: TextMatch::Contains,
                },
            )))),
    )
    .with_annotation_inventory(Inventory::NativeSource);
    let q3_hits = db.read(&Cancel::default(), |s| s.query_count(&q3)).unwrap();
    results.push(measure(
        "Q3_compound_meta_pos_ann",
        rounds,
        bytes,
        num_games,
        format!("hits={q3_hits}"),
        || db.read(&Cancel::default(), |s| s.query_count(&q3)).unwrap(),
    ));

    // Q3: Opening explorer (ordinary stats + rows)
    let q_all = Query::new(Expr::True).with_sort(Sort::StrongestDescending);
    results.push(measure(
        "Q3_opening_ord_stats_rows",
        rounds,
        bytes,
        num_games,
        format!("hits={q1_hits}"),
        || {
            db.read(&Cancel::default(), |s| {
                let st = s.opening_statistics(&q_all, &target)?;
                let rows = s.opening_rows(&q_all, &target, &PageRequest::new(25).unwrap())?;
                Ok((st.total, rows.rows.len()))
            })
            .unwrap()
        },
    ));

    // Q3: Prepared opening explorer (prepare once, then query stats + ranked rows)
    let prepared = db
        .read(&Cancel::default(), |s| {
            s.prepare_opening(&q_all, &target, OpeningPreparationLimits::default())
        })
        .unwrap();
    results.push(measure(
        "Q3_opening_prepared_query",
        rounds,
        bytes,
        num_games,
        format!("hits={q1_hits}"),
        || {
            db.read(&Cancel::default(), |s| {
                let st = s.prepared_opening_statistics(&prepared)?;
                let rows = s.prepared_opening_rows(
                    &prepared,
                    &q_all,
                    &target,
                    &PageRequest::new(25).unwrap(),
                )?;
                Ok((st.total, rows.rows.len()))
            })
            .unwrap()
        },
    ));

    // Print aligned Markdown-friendly table
    println!(
        "{:<27} | {:>9} | {:>9} | {:>9} | {:>10} | {:>11} | Notes",
        "Benchmark", "Median ms", "Min ms", "Max ms", "MiB/s", "Games/s"
    );
    println!(
        "{:-<27}-+-{:-<9}-+-{:-<9}-+-{:-<9}-+-{:-<10}-+-{:-<11}-+-{:-<22}",
        "", "", "", "", "", "", ""
    );
    for r in &results {
        println!(
            "{:<27} | {:>9.3} | {:>9.3} | {:>9.3} | {:>10.2} | {:>11.0} | {}",
            r.name, r.median_ms, r.min_ms, r.max_ms, r.mib_per_s, r.games_per_s, r.extra
        );
    }
    println!("================================================================================");
}
