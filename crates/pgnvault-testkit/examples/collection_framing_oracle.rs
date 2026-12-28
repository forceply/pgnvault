//! Independent-reader fixture output; test-only and not shipped in registry crates.
use chessdb::record::Cancel;
use pgnvault_core::{CanonicalWriterConfig, NullMovePolicy, writer::LineEnding};
use pgnvault_driver::{PgnInterchangeConfig, read_pgn_games_bytes, write_pgn_game};
fn main() {
    let input = b"[Event \"First\"]\n[Result \"*\"]\n\n1. e4 (1. d4 d5) e5 2. Nf3 *\n\n[Event \"Second\"]\n[Result \"1/2-1/2\"]\n\n1. c4 e5 2. Nc3 1/2-1/2\n\n[Event \"Third\"]\n[Result \"*\"]\n\n1. Nf3 d5 *\n";
    let path = std::env::args_os().nth(1).expect("output directory");
    let path = std::path::Path::new(&path);
    let cancel = Cancel::default();
    let mut games = Vec::new();
    read_pgn_games_bytes(
        input,
        &PgnInterchangeConfig::strict_canonical_interchange(),
        &cancel,
        |g| {
            games.push(g);
            Ok(())
        },
    )
    .unwrap();
    assert_eq!(games.len(), 3);
    for (name, line_ending) in [("lf.pgn", LineEnding::Lf), ("crlf.pgn", LineEnding::CrLf)] {
        let mut out = std::fs::File::create(path.join(name)).unwrap();
        let config = CanonicalWriterConfig {
            line_ending,
            ..Default::default()
        };
        for game in &games {
            write_pgn_game(
                game,
                &mut out,
                &config,
                NullMovePolicy::AllowAnalysis,
                &cancel,
            )
            .unwrap();
        }
    }
}
