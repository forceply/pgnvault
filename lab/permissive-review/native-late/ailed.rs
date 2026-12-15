// Original public API benchmark; no upstream implementation.
use ailed_soulsteal::game::{GameParser,chess::PgnParser};
use std::{fs::File,io::BufReader,time::Instant};
fn main()->std::io::Result<()> {
 let start=Instant::now();
 let file=File::open(std::env::args().nth(1).expect("PGN"))?;
 let mut games=0u64;let mut plies=0u64;let mut fp=14695981039346656037u64;
 for g in PgnParser.parse(Box::new(BufReader::new(file))) {
 let n=g.moves.len() as u64;games+=1;plies+=n;fp=(fp^n).wrapping_mul(1099511628211);
 }
 println!("{{\"games\":{games},\"plies\":{plies},\"fingerprint\":{fp},\"ns\":{}}}",start.elapsed().as_nanos());
 Ok(())
}
