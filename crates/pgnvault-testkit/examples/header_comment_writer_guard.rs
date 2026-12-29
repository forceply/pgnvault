//! Paired same-runtime serialization guard, without timing source preparation or parsing.
use chessdb::record::Cancel;
use pgnvault_core::writer::CanonicalWriter;
use pgnvault_core::{
    CanonicalWriterConfig, NullMovePolicy, ParseOptions, ReplayConfig, scan_partition,
};
use pgnvault_driver::{PgnInterchangeConfig, read_pgn_games_bytes, write_pgn_game};
use std::{hint::black_box, io::Write, time::Instant};

fn main() {
    let mut args = std::env::args().skip(1);
    let source_path = args.next().expect("source PGN");
    let prefix = args.next().expect("untimed parity output prefix");
    let samples: usize = args.next().unwrap().parse().unwrap();
    let real = std::fs::read(source_path).unwrap();
    let mut rich = String::new();
    for i in 0..25_000 {
        let body = match i % 3 {
            0 => "1. e4 $1 {Opening note} (1. d4 d5 {queen pawns}) e5 2. Nf3 Nc6 *",
            1 => "1. d4 d5 2. c4 {queen gambit} e6 (2... dxc4 {alternate}) 3. Nc3 Nf6 *",
            _ => "1. Nf3 d5 {response} 2. g3 c5 3. Bg2 $14 Nc6 *",
        };
        use std::fmt::Write as _;
        writeln!(
            rich,
            "[Event \"Fixture {i}\"]\n[White \"Player {}\"]\n[Result \"*\"]\n\n{body}\n",
            i % 101
        )
        .unwrap();
    }
    for (label, bytes, expected) in [
        ("real10k", real.as_slice(), 10_000),
        ("authored25k", rich.as_bytes(), 25_000),
    ] {
        let (partition, report) = scan_partition(bytes, &ParseOptions::default());
        assert_eq!(partition.records.len(), expected);
        assert_eq!(report.error_records, 0);
        let cancel = Cancel::default();
        let config = PgnInterchangeConfig::default();
        let mut games = Vec::new();
        read_pgn_games_bytes(bytes, &config, &cancel, |g| {
            games.push(g);
            Ok(())
        })
        .unwrap();
        assert_eq!(games.len(), expected);
        let canonical = CanonicalWriterConfig::default();
        let writer = CanonicalWriter::new(canonical);
        let replay = ReplayConfig::interchange();
        for lane in ["source", "game"] {
            let emit = |mut output: Option<&mut std::fs::File>| {
                let mut total = 0usize;
                for (i, rec) in partition.records.iter().enumerate() {
                    let out = if lane == "source" {
                        writer
                            .format_record_bytes(
                                &bytes[rec.trimmed_range.start as usize
                                    ..rec.trimmed_range.end as usize],
                                rec.trimmed_range.start,
                                rec.id,
                                &replay,
                            )
                            .unwrap()
                    } else {
                        let mut out = Vec::new();
                        write_pgn_game(
                            &games[i],
                            &mut out,
                            &canonical,
                            NullMovePolicy::AllowAnalysis,
                            &cancel,
                        )
                        .unwrap();
                        out
                    };
                    total += black_box(out.len());
                    if let Some(ref mut f) = output {
                        f.write_all(&out).unwrap();
                    }
                    black_box(out);
                }
                total
            };
            let mut f = std::fs::File::create(format!("{prefix}-{label}-{lane}.pgn")).unwrap();
            let total = emit(Some(&mut f));
            drop(f);
            let start = Instant::now();
            black_box(emit(None));
            black_box(start.elapsed());
            for _ in 0..samples {
                let start = Instant::now();
                let got = emit(None);
                let elapsed = start.elapsed().as_nanos();
                assert_eq!(got, total);
                println!("{label},{lane},{expected},{total},{elapsed}");
            }
        }
    }
}
