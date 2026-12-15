// Original independent benchmark adapter; no upstream parser implementation.
use bragd_gamefiles::chess::{scan::scan, Format};
use std::{fs::File,io::BufReader,sync::atomic::AtomicBool,time::Instant};
fn main() -> std::io::Result<()> {
    let path=std::env::args().nth(1).expect("input PGN");
    let now=Instant::now();
    let mut games=0u64; let mut plies=0u64; let mut fp=14695981039346656037u64;
    scan(BufReader::new(File::open(path)?), &AtomicBool::new(false), Format::Pgn, true, false, |h| {
        games+=1; plies+=u64::from(h.plies); fp=(fp^u64::from(h.plies)).wrapping_mul(1099511628211); true
    })?;
    println!("{{\"games\":{games},\"plies\":{plies},\"fingerprint\":{fp},\"ns\":{}}}",now.elapsed().as_nanos());
    Ok(())
}
