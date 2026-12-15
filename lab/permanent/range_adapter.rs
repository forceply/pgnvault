// Original benchmark-only adapter to pinned internal CBVault public range function.
#![allow(dead_code)]
#[path = "split.rs"]
mod split;
use std::io::{self, Write};
fn main() -> io::Result<()> {
    let path = std::env::args_os().nth(1).expect("input path");
    let input = std::fs::read(path)?;
    let ranges = split::split_game_ranges(&input);
    let mut out = io::BufWriter::new(io::stdout().lock());
    for range in ranges {
        if range.start >= range.end || range.end > input.len() {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "invalid range"));
        }
        out.write_all(&(range.start as u64).to_le_bytes())?;
        out.write_all(&(range.end as u64).to_le_bytes())?;
    }
    out.flush()
}
