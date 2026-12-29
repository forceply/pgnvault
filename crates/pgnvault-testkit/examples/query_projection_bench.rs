//! Exact same public query workloads for both binaries. The driver input is
//! admitted once per process; query timers exclude source ingestion but include
//! preparation as its own lane. Complete results are serialized outside timing.
use chessdb::MoveNumbering;
use chessdb::query::{
    BoardAtom, Cancellation, ExactPosition, Expr, MetadataAtom, PageRequest, PositionSearch, Query,
    QueryPages, RecordAtom, Sort, VariationScope, Window,
};
use chessdb::read::{
    Database, OpeningCount, OpeningPreparationLimits, OpeningRows, OpeningStatistics,
    PreparedOpeningExplorer, SearchCount,
};
use chessdb::record::Cancel;
use gigachess::{Board, san::san_to_move};
use pgnvault_driver::{DriverIngestConfig, PgnDatabase};
use std::{fmt::Debug, time::Instant};

fn report<T: Debug>(label: &str, elapsed: u128, value: &T) {
    // Canonical deterministic output bytes from Debug on the pinned API types;
    // independent process comparison is exact byte-for-byte, not merely count.
    let bytes = format!("{value:?}");
    let mut digest = 0xcbf29ce484222325u64;
    for byte in bytes.bytes() {
        digest = (digest ^ u64::from(byte)).wrapping_mul(0x100000001b3);
    }
    println!(
        "{label}\t{elapsed}\t{digest:016x}\t{}\t{bytes}",
        bytes.len()
    );
}

fn target(sans: &[&str]) -> ExactPosition {
    let mut board = Board::startpos();
    for san in sans {
        let mv = san_to_move(&board, san).unwrap();
        board.play(mv).unwrap();
    }
    ExactPosition::from_board(&board)
}

fn main() {
    let path = std::env::args().nth(1).expect("corpus");
    let bytes = std::fs::read(path).unwrap();
    let admit = Instant::now();
    let db = PgnDatabase::from_bytes_with_config(bytes, DriverIngestConfig::compact()).unwrap();
    report("admit", admit.elapsed().as_nanos(), &db.len());
    let cancel = Cancel::default();
    let target = target(&["e4", "e5", "Nf3", "Nc6", "Bb5"]);
    let win = Window::new(1, 60, 1, MoveNumbering::Fen, VariationScope::Mainline).unwrap();
    let q = Query::new(Expr::atom(RecordAtom::Exists(
        PositionSearch::new(Expr::atom(BoardAtom::Exact(target.clone())), win).unwrap(),
    )));
    let q_meta = Query::new(Expr::atom(RecordAtom::Metadata(MetadataAtom::Number {
        field: chessdb::metadata::NumberField::MainlinePlies,
        min: Some(20),
        max: None,
    })));
    let q_all = Query::new(Expr::True).with_sort(Sort::StrongestDescending);
    let req = PageRequest::new(50).unwrap().with_total();
    // Warm a metadata-only guard without running the measured replay lane.
    db.read(&cancel, |s| s.query_count(&q_meta)).unwrap();
    db.read(&cancel, |s| {
        let t = Instant::now();
        let count = s.query_count(&q)?;
        report("position-count", t.elapsed().as_nanos(), &count);
        let t = Instant::now();
        let page = s.page(&q, &req, Cancellation::default())?;
        report(
            "position-page",
            t.elapsed().as_nanos(),
            &(page.ids, page.exact_total),
        );
        let t = Instant::now();
        let st = s.opening_statistics(&q_all, &target)?;
        let rows = s.opening_rows(&q_all, &target, &req)?;
        let count = s.opening_count(&q_all, &target)?;
        report(
            "opening-ordinary",
            t.elapsed().as_nanos(),
            &(st, rows.rows, count),
        );
        let t = Instant::now();
        let prep = s.prepare_opening(&q_all, &target, OpeningPreparationLimits::default())?;
        let prep_ns = t.elapsed().as_nanos();
        let t = Instant::now();
        let st = s.prepared_opening_statistics(&prep)?;
        let rows = s.prepared_opening_rows(&prep, &q_all, &target, &req)?;
        let count = s.prepared_opening_count(&prep)?;
        let query_ns = t.elapsed().as_nanos();
        report("opening-prepare", prep_ns, &count);
        report("opening-prepared-query", query_ns, &(st, rows.rows, count));
        let t = Instant::now();
        let page = s.page(&q_meta, &req, Cancellation::default())?;
        report(
            "metadata-guard",
            t.elapsed().as_nanos(),
            &(page.ids, page.exact_total),
        );
        Ok(())
    })
    .unwrap();
}
