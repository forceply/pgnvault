// Original benchmark adapter; public CBVault/ChessDB APIs only.
use cbvault::bridge::Database;
use chessdb::{
    query::{ExactPosition, Expr, PageRequest, Query, Sort},
    read::{Database as ReadDatabase, OpeningCount, OpeningRows, OpeningStatistics,
        OpeningPreparationLimits, PreparedOpeningExplorer, PreparedOpening},
    record::Cancel,
};
use gigachess::Board;
use std::time::Instant;

fn main() {
    let args: Vec<_> = std::env::args().collect();
    let mode = &args[1];
    let db = Database::open(&args[2]).unwrap();
    let target = ExactPosition::from_board(&Board::startpos());
    let query = Query::new(Expr::True).with_sort(Sort::Id);
    let cancel = Cancel::default();
    let (count, stats, page1, page2) = if mode == "prepared" {
        let t = Instant::now();
        let handle = ReadDatabase::read(&db, &cancel, |s|
            PreparedOpeningExplorer::prepare_opening(s,&query,&target,OpeningPreparationLimits::default())).unwrap();
        eprintln!("prep_ns={} retained_bytes={}",t.elapsed().as_nanos(),handle.retained_bytes());
        let count = ReadDatabase::read(&db,&cancel,|s| PreparedOpeningExplorer::prepared_opening_count(s,&handle)).unwrap();
        let stats = ReadDatabase::read(&db,&cancel,|s| PreparedOpeningExplorer::prepared_opening_statistics(s,&handle)).unwrap();
        let p1 = ReadDatabase::read(&db,&cancel,|s| PreparedOpeningExplorer::prepared_opening_rows(s,&handle,&query,&target,&PageRequest::new(25).unwrap())).unwrap();
        let p2 = p1.page.next.clone().map(|cursor| ReadDatabase::read(&db,&cancel,|s|
            PreparedOpeningExplorer::prepared_opening_rows(s,&handle,&query,&target,&PageRequest::new(25).unwrap().after(cursor))).unwrap());
        (count,stats,p1,p2)
    } else {
        assert_eq!(mode,"ordinary");
        let count = ReadDatabase::read(&db,&cancel,|s| OpeningCount::opening_count(s,&query,&target)).unwrap();
        let stats = ReadDatabase::read(&db,&cancel,|s| OpeningStatistics::opening_statistics(s,&query,&target)).unwrap();
        let p1 = ReadDatabase::read(&db,&cancel,|s| OpeningRows::opening_rows(s,&query,&target,&PageRequest::new(25).unwrap())).unwrap();
        let p2 = p1.page.next.clone().map(|cursor| ReadDatabase::read(&db,&cancel,|s|
            OpeningRows::opening_rows(s,&query,&target,&PageRequest::new(25).unwrap().after(cursor))).unwrap());
        (count,stats,p1,p2)
    };
    assert_eq!(count,stats.total);
    println!("total\t{count}");
    for (next, bucket) in stats.continuations {
        let key = next.map(|m| format!("{m:04x}")).unwrap_or_else(|| "terminal".into());
        println!("bucket\t{key}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",bucket.count,bucket.white_wins,bucket.black_wins,bucket.draws,bucket.both_lost,bucket.unfinished,bucket.unscored);
    }
    for (page, data) in std::iter::once((1,page1)).chain(page2.map(|x|(2,x))) {
        for row in data.rows {
            let key=row.next.map(|m|format!("{m:04x}")).unwrap_or_else(||"terminal".into());
            println!("row\t{page}\t{}\t{}\t{key}",row.id.0,row.ply);
        }
    }
}
