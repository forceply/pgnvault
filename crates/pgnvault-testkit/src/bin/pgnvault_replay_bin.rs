//! Minimal binary harness for matched `blocking-wait-v2` `A`/`A2`/`B` PGN replay benchmarking.
//! Emits canonical little-endian `moves2` bytes for all mainline plies (one u16 per ply,
//! 0xFFFE separator between games) to stdout so output digests can be matched across
//! independent implementations.

#![forbid(unsafe_code)]

use std::fs;
use std::io::{self, Write};

use pgnvault_core::policy::VariantMode;
use pgnvault_core::replay::{ReplayConfig, replay_pgn};
use pgnvault_core::scan::ParseOptions;

fn main() {
    let mut args = std::env::args().skip(1);
    let path = args
        .next()
        .expect("usage: pgnvault_replay_bin <corpus.pgn>");
    let data = fs::read(&path).expect("failed to read PGN corpus");

    let cfg = ReplayConfig {
        variant_mode: VariantMode::AutoFromTag,
        parse_options: ParseOptions::default(),
        ..ReplayConfig::default()
    };
    let (records, _) = replay_pgn(&data, &cfg);

    let mut out = io::BufWriter::with_capacity(1 << 20, io::stdout().lock());
    for rec in &records {
        out.write_all(&rec.moves2_mainline).unwrap();
        out.write_all(&0xFFFEu16.to_le_bytes()).unwrap();
    }
    out.flush().unwrap();
}
