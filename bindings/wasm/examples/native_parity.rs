//! Independent native reader/writer parity oracle for the browser package.
use chessdb::record::Cancel;
use pgnvault_core::{CanonicalWriterConfig, NullMovePolicy};
use pgnvault_driver::interchange::{PgnInterchangeConfig, read_pgn_games_bytes, write_pgn_game};
fn main() {
    let bytes = include_bytes!("../fixtures/native-parity.pgn");
    let mut games = Vec::new();
    let mut canonical = Vec::new();
    read_pgn_games_bytes(
        bytes,
        &PgnInterchangeConfig::default(),
        &Cancel::default(),
        |g| {
            let mut out = Vec::new();
            write_pgn_game(
                &g,
                &mut out,
                &CanonicalWriterConfig::default(),
                NullMovePolicy::AllowAnalysis,
                &Cancel::default(),
            )?;
            canonical.push(String::from_utf8(out).unwrap());
            games.push(g);
            Ok(())
        },
    )
    .unwrap();
    print!(
        "{}",
        serde_json::json!({"games":games,"canonical":canonical})
    );
}
