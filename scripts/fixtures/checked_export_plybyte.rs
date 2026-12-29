// Same exact source injected into both isolated public PlyByte 0.3.0 trees.
// Calls the actual exported adapter, not a reimplementation.
use plybyte_core::{Cancel, Game, pgn::{read_pgn, write_pgn}};
use std::{hint::black_box, io::Cursor, time::Instant};
fn main() {
    let args: Vec<_> = std::env::args().collect();
    assert_eq!(args.len(), 4);
    let (mode, input, output) = (&args[1], &args[2], &args[3]);
    let bytes = std::fs::read(input).unwrap();
    let cancel = Cancel::default();
    let mut games: Vec<Game> = Vec::new();
    let mut out = Vec::new();
    let mut count = 0u64;
    let ns = if mode == "consumer-write" {
        read_pgn(Cursor::new(&bytes), &cancel, |game| { games.push(game); Ok(()) }).unwrap();
        count = games.len() as u64;
        let start = Instant::now();
        for game in &games {
            write_pgn(game, &mut out, &cancel).unwrap();
        }
        black_box(&out);
        start.elapsed().as_nanos()
    } else {
        assert_eq!(mode, "consumer-combined");
        let start = Instant::now();
        read_pgn(Cursor::new(&bytes), &cancel, |game| {
            write_pgn(&game, &mut out, &cancel)?;
            count += 1;
            Ok(())
        }).unwrap();
        black_box(&out);
        start.elapsed().as_nanos()
    };
    std::fs::write(output, &out).unwrap();
    println!("{{\"mode\":\"{mode}\",\"games\":{count},\"bytes\":{},\"ns\":{ns}}}",out.len());
}
