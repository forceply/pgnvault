//! Same source harness built in both baseline and candidate. Timing excludes
//! fixture loading, canonical-byte verification and file writes.
use chessdb::record::{Cancel, Game, Line};
use pgnvault_core::{CanonicalWriterConfig, NullMovePolicy};
use pgnvault_driver::{
    PgnInterchangeConfig, read_pgn_games_bytes, write_pgn_game, write_pgn_movetext,
};
use std::{hint::black_box, time::Instant};

pub fn run(begin: impl FnOnce(), end: impl FnOnce() -> (u64, u64)) {
    let args: Vec<_> = std::env::args().collect();
    assert_eq!(args.len(), 4, "mode corpus output");
    let (mode, corpus, output) = (&args[1], &args[2], &args[3]);
    let bytes = std::fs::read(corpus).unwrap();
    let config = PgnInterchangeConfig::strict_canonical_interchange();
    let cancel = Cancel::default();
    let writer = CanonicalWriterConfig::default();
    let mut games = Vec::new();
    let parse = |games: &mut Vec<Game>| {
        read_pgn_games_bytes(&bytes, &config, &cancel, |g| {
            games.push(g);
            Ok(())
        })
        .unwrap()
    };
    let mut out = Vec::new();
    let elapsed = if mode == "parse" {
        begin();
        let start = Instant::now();
        let count = parse(&mut games);
        black_box(count);
        let elapsed = start.elapsed();
        let counts = end();
        // Complete logical output witness outside the timed parse region.
        for game in &games {
            write_pgn_game(
                game,
                &mut out,
                &writer,
                NullMovePolicy::AllowAnalysis,
                &cancel,
            )
            .unwrap();
        }
        (elapsed, counts)
    } else {
        parse(&mut games);
        begin();
        let start = Instant::now();
        for game in &games {
            match mode.as_str() {
                "document" => write_pgn_game(
                    game,
                    &mut out,
                    &writer,
                    NullMovePolicy::AllowAnalysis,
                    &cancel,
                )
                .unwrap(),
                "movetext" => {
                    write_pgn_movetext(
                        game,
                        &mut out,
                        &writer,
                        NullMovePolicy::AllowAnalysis,
                        true,
                        &cancel,
                    )
                    .unwrap();
                    out.push(b'\n'); // benchmark record boundary, outside PGN API contract
                }
                _ => panic!("unknown mode"),
            }
        }
        black_box(&out);
        (start.elapsed(), end())
    };
    fn plies(line: &Line) -> usize {
        line.moves.len()
            + line
                .moves
                .iter()
                .flat_map(|node| &node.alternatives)
                .map(plies)
                .sum::<usize>()
    }
    let plies: usize = games.iter().map(|g| plies(&g.line)).sum();
    std::fs::write(output, &out).unwrap();
    let (duration, (allocations, requested_bytes)) = elapsed;
    println!(
        "{{\"mode\":\"{mode}\",\"games\":{},\"plies\":{plies},\"bytes\":{},\"ns\":{},\"allocations\":{allocations},\"requested_bytes\":{requested_bytes}}}",
        games.len(),
        out.len(),
        duration.as_nanos()
    );
}

#[allow(dead_code)]
fn main() {
    run(|| {}, || (0, 0));
}
