//! Deferred 10M-game resource qualification harness for PgnVault 0.2.0.
//!
//! Separately qualifies:
//! 1. Bounded streaming structural scan (10M games via `scan_partition_reader_with_observer`)
//! 2. Bounded streaming legal replay (10M games via `visit_pgn_reader` + `Board` + `moves2`)
//! 3. Bounded streaming compressed legal codecs (10M games via `CertifiedGzipReader` & `CertifiedZstdReader`)
//! 4. Bounded streaming native PGN writer (10M games via `NativePgnWriter` reused scratch)
//! 5. Separate `pgnvault-driver` (`PgnDatabase`) memory scaling measurement (10k / 50k / 100k)
//!    to document exact per-game RAM footprint and explicit scale ceiling without conflating
//!    streaming readiness with resident driver readiness.

#![forbid(unsafe_code)]

use std::fs;
use std::io::{self, Read, Write};
use std::ops::ControlFlow;
use std::path::PathBuf;
use std::time::Instant;

use flate2::Compression;
use flate2::write::GzEncoder;
use gigachess::san::san_to_move;
use gigachess::{Board, Variant};
use pgnvault_core::policy::{RecordId, RecordStatus, SuffixPolicy};
use pgnvault_core::san::resolve_san_strict_and_play_fast_bytes;
use pgnvault_core::scan::ParseOptions;
use pgnvault_core::source::{
    CertifiedGzipReader, CertifiedZstdReader, CompressionLimits,
    scan_partition_reader_with_observer,
};
use pgnvault_core::stream_visit::{PgnVisitor, visit_pgn_reader};
use pgnvault_core::{ChessBaseTagWriter, NativePgnWriter};
use pgnvault_driver::{DriverIngestConfig, PgnDatabase};

struct RepeatReader<'a> {
    chunk: &'a [u8],
    repeats_left: usize,
    offset: usize,
}

impl<'a> RepeatReader<'a> {
    fn new(chunk: &'a [u8], repeats: usize) -> Self {
        Self {
            chunk,
            repeats_left: repeats,
            offset: 0,
        }
    }
}

impl Read for RepeatReader<'_> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if self.repeats_left == 0 || self.chunk.is_empty() {
            return Ok(0);
        }
        let avail = self.chunk.len() - self.offset;
        let n = avail.min(buf.len());
        buf[..n].copy_from_slice(&self.chunk[self.offset..self.offset + n]);
        self.offset += n;
        if self.offset == self.chunk.len() {
            self.offset = 0;
            self.repeats_left -= 1;
        }
        Ok(n)
    }
}

fn read_vm_hwm_kib() -> u64 {
    let Ok(s) = fs::read_to_string("/proc/self/status") else {
        return 0;
    };
    for line in s.lines() {
        if let Some(rest) = line.strip_prefix("VmHWM:") {
            if let Some(tok) = rest.split_whitespace().next() {
                if let Ok(v) = tok.parse::<u64>() {
                    return v;
                }
            }
        }
    }
    0
}

fn read_vm_rss_kib() -> u64 {
    let Ok(s) = fs::read_to_string("/proc/self/status") else {
        return 0;
    };
    for line in s.lines() {
        if let Some(rest) = line.strip_prefix("VmRSS:") {
            if let Some(tok) = rest.split_whitespace().next() {
                if let Ok(v) = tok.parse::<u64>() {
                    return v;
                }
            }
        }
    }
    0
}

struct LegalCounter {
    games: u64,
    plies: u64,
    errors: u64,
    digest: u64,
    board: Board,
    fen_buf: Vec<u8>,
    has_fen: bool,
    failed: bool,
}

impl LegalCounter {
    fn new() -> Self {
        Self {
            games: 0,
            plies: 0,
            errors: 0,
            digest: 14_695_981_039_346_656_037,
            board: Board::startpos(),
            fen_buf: Vec::new(),
            has_fen: false,
            failed: false,
        }
    }
}

impl PgnVisitor for LegalCounter {
    #[inline(always)]
    fn wants_variations(&self) -> bool {
        false
    }
    #[inline(always)]
    fn begin_game(&mut self, _id: RecordId) -> ControlFlow<()> {
        self.has_fen = false;
        self.failed = false;
        ControlFlow::Continue(())
    }
    #[inline(always)]
    fn tag(&mut self, name: &[u8], raw_value: &[u8]) -> ControlFlow<()> {
        if name == b"FEN" {
            self.fen_buf.clear();
            self.fen_buf.extend_from_slice(raw_value);
            self.has_fen = true;
        }
        ControlFlow::Continue(())
    }
    #[inline(always)]
    fn begin_movetext(&mut self) -> ControlFlow<()> {
        if !self.has_fen {
            self.board = Board::startpos();
        } else if let Ok(s) = std::str::from_utf8(&self.fen_buf)
            && let Ok(b) = gigachess::fen::parse_fen_with_variant(s, Variant::Standard)
        {
            self.board = b;
        } else {
            self.errors += 1;
            self.failed = true;
        }
        ControlFlow::Continue(())
    }
    #[inline(always)]
    fn san(&mut self, san: &[u8], _sym: Option<u8>) -> ControlFlow<()> {
        if self.failed {
            return ControlFlow::Continue(());
        }
        match resolve_san_strict_and_play_fast_bytes(
            &mut self.board,
            san,
            SuffixPolicy::ValidatePresent,
        ) {
            Ok(res) => {
                self.plies += 1;
                self.digest =
                    (self.digest ^ u64::from(res.mv.word())).wrapping_mul(1_099_511_628_211);
            }
            Err(_) => {
                self.errors += 1;
                self.failed = true;
            }
        }
        ControlFlow::Continue(())
    }
    #[inline(always)]
    fn end_game(&mut self, _id: RecordId, _status: RecordStatus) -> ControlFlow<()> {
        self.games += 1;
        ControlFlow::Continue(())
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 3 {
        eprintln!("usage: pgnvault_10m_qual <mode> <corpus_100k.pgn> [repeats]");
        std::process::exit(2);
    }
    let mode = args[1].as_str();
    let corpus_path = PathBuf::from(&args[2]);
    let repeats: usize = args.get(3).and_then(|s| s.parse().ok()).unwrap_or(100);
    let data = fs::read(&corpus_path).expect("read corpus");

    match mode {
        "stream-scan-10m" => {
            let mut reader = RepeatReader::new(&data, repeats);
            let mut games = 0u64;
            let mut bytes = 0u64;
            let t0 = Instant::now();
            let (_, _, rep) = scan_partition_reader_with_observer(
                &mut reader,
                &ParseOptions::default(),
                |_, r| {
                    games += 1;
                    bytes += r.len() as u64;
                    ControlFlow::Continue(())
                },
            );
            let secs = t0.elapsed().as_secs_f64();
            let hwm = read_vm_hwm_kib();
            println!(
                "{{\"mode\":\"stream-scan-10m\",\"games\":{games},\"decoded_bytes\":{},\"record_bytes\":{bytes},\"errors\":{},\"wall_s\":{secs:.3},\"games_per_sec\":{:.1},\"peak_rss_kib\":{hwm}}}",
                rep.consumed_bytes,
                rep.error_records,
                games as f64 / secs
            );
        }
        "stream-legal-10m" => {
            let mut reader = RepeatReader::new(&data, repeats);
            let mut vis = LegalCounter::new();
            let t0 = Instant::now();
            let rep = visit_pgn_reader(&mut reader, &ParseOptions::default(), &mut vis)
                .expect("visit_pgn_reader");
            let secs = t0.elapsed().as_secs_f64();
            let hwm = read_vm_hwm_kib();
            println!(
                "{{\"mode\":\"stream-legal-10m\",\"games\":{},\"plies\":{},\"decoded_bytes\":{},\"errors\":{},\"digest\":{},\"wall_s\":{secs:.3},\"games_per_sec\":{:.1},\"peak_rss_kib\":{hwm}}}",
                vis.games,
                vis.plies,
                rep.consumed_bytes,
                vis.errors + rep.error_records,
                vis.digest,
                vis.games as f64 / secs
            );
        }
        "stream-gzip-10m" => {
            let mut enc = GzEncoder::new(Vec::new(), Compression::fast());
            enc.write_all(&data).expect("gz");
            let gz_member = enc.finish().expect("gz finish");
            let limits = CompressionLimits {
                max_decompressed_bytes: 16 * 1024 * 1024 * 1024,
                allow_multi_member: true,
                ..CompressionLimits::default()
            };
            let mut gz =
                CertifiedGzipReader::with_limits(RepeatReader::new(&gz_member, repeats), limits);
            let mut games = 0u64;
            let t0 = Instant::now();
            let (_, _, rep) =
                scan_partition_reader_with_observer(&mut gz, &ParseOptions::default(), |_, _| {
                    games += 1;
                    ControlFlow::Continue(())
                });
            let secs = t0.elapsed().as_secs_f64();
            let hwm = read_vm_hwm_kib();
            println!(
                "{{\"mode\":\"stream-gzip-10m\",\"games\":{games},\"compressed_bytes\":{},\"decoded_bytes\":{},\"errors\":{},\"wall_s\":{secs:.3},\"games_per_sec\":{:.1},\"peak_rss_kib\":{hwm}}}",
                gz_member.len() * repeats,
                rep.consumed_bytes,
                rep.error_records,
                games as f64 / secs
            );
        }
        "stream-zstd-10m" => {
            let zst_frame = ruzstd::encoding::compress_to_vec(
                data.as_slice(),
                ruzstd::encoding::CompressionLevel::Fastest,
            );
            let limits = CompressionLimits {
                max_decompressed_bytes: 16 * 1024 * 1024 * 1024,
                allow_multi_member: true,
                ..CompressionLimits::default()
            };
            let mut zst =
                CertifiedZstdReader::with_limits(RepeatReader::new(&zst_frame, repeats), limits);
            let mut games = 0u64;
            let t0 = Instant::now();
            let (_, _, rep) =
                scan_partition_reader_with_observer(&mut zst, &ParseOptions::default(), |_, _| {
                    games += 1;
                    ControlFlow::Continue(())
                });
            let secs = t0.elapsed().as_secs_f64();
            let hwm = read_vm_hwm_kib();
            println!(
                "{{\"mode\":\"stream-zstd-10m\",\"games\":{games},\"compressed_bytes\":{},\"decoded_bytes\":{},\"errors\":{},\"wall_s\":{secs:.3},\"games_per_sec\":{:.1},\"peak_rss_kib\":{hwm}}}",
                zst_frame.len() * repeats,
                rep.consumed_bytes,
                rep.error_records,
                games as f64 / secs
            );
        }
        "stream-native-writer-10m" => {
            // Stream 10,000,000 realistic 64-ply games through one reused NativePgnWriter
            let mut b = Board::startpos();
            let sans = [
                "e4", "e5", "Nf3", "Nc6", "Bb5", "a6", "Ba4", "Nf6", "O-O", "Be7", "Re1", "b5",
                "Bb3", "d6", "c3", "O-O", "h3", "Nb8", "d4", "Nbd7", "Nbd2", "Bb7", "Bc2", "Re8",
                "Nf1", "Bf8", "Ng3", "g6", "a4", "c5", "d5", "c4", "Bg5", "h6", "Be3", "Nc5",
                "Qd2", "Kh7", "Ra3", "Qd7", "Rea1", "Reb8", "axb5", "axb5", "Rxa8", "Rxa8", "Rxa8",
                "Bxa8", "Nh2", "Qa7", "Ng4", "Nxg4", "hxg4", "Qa1+", "Kh2", "Qxb2", "f4", "Bg7",
                "f5", "Nb3", "Bxb3", "Qxd2", "Bxd2", "cxb3",
            ];
            let mut moves = Vec::with_capacity(sans.len());
            for s in sans {
                let mv = san_to_move(&b, s).unwrap();
                let before = b;
                b.play(mv).unwrap();
                moves.push((before, mv, b));
            }
            let target_games = 10_000_000u64;
            let mut writer = NativePgnWriter::new();
            let mut out = Vec::with_capacity(8192);
            let mut total_bytes = 0u64;
            let t0 = Instant::now();
            for _ in 0..target_games {
                out.clear();
                writer.clear_annotations();
                {
                    let mut tags = ChessBaseTagWriter::new(&mut out);
                    tags.push_escaped_tag(b"[Event \"", "Scale 10M Test");
                    tags.push_escaped_tag(b"[Site \"", "Jerusalem");
                    tags.push_raw_tag(b"[Date \"", "2026.12.25");
                    tags.push_round_tag(1, 0);
                    tags.push_player_tag(b"[White \"", Some(("Morphy", "Paul")));
                    tags.push_player_tag(b"[Black \"", Some(("Anderssen", "Adolf")));
                    tags.push_raw_tag(b"[Result \"", "1/2-1/2");
                    tags.push_ascii_tag(b"[ECO \"", b"C95");
                    tags.push_u32_tag(b"[WhiteElo \"", 2700);
                    tags.push_u32_tag(b"[BlackElo \"", 2680);
                    tags.finish_tags();
                }
                let mut sink = writer.begin_fused_movetext(&mut out);
                for &(ref before, mv, ref after) in &moves {
                    sink.on_move_before(before, mv);
                    sink.on_move_after(after);
                }
                sink.finish().unwrap();
                NativePgnWriter::finish_result_bytes(&mut out, "1/2-1/2");
                total_bytes += out.len() as u64;
            }
            let secs = t0.elapsed().as_secs_f64();
            let hwm = read_vm_hwm_kib();
            println!(
                "{{\"mode\":\"stream-native-writer-10m\",\"games\":{target_games},\"plies\":{},\"emitted_bytes\":{total_bytes},\"writer_capacity_bytes\":{},\"wall_s\":{secs:.3},\"games_per_sec\":{:.1},\"peak_rss_kib\":{hwm}}}",
                target_games * moves.len() as u64,
                writer.capacity(),
                target_games as f64 / secs
            );
        }
        "driver-scaling" => {
            // Measure PgnDatabase::from_bytes_with_config(Compact) on 100k real games (full corpus)
            // in an isolated process so RSS delta is exact and uncontaminated by streaming.
            let rss_before = read_vm_rss_kib();
            let t0 = Instant::now();
            let db = PgnDatabase::from_bytes_with_config(data, DriverIngestConfig::compact())
                .expect("ingest 100k");
            let secs = t0.elapsed().as_secs_f64();
            let rss_after = read_vm_rss_kib();
            let hwm = read_vm_hwm_kib();
            let n = db.len() as u64;
            let live_delta_kib = rss_after.saturating_sub(rss_before);
            let bytes_per_game_live = (live_delta_kib * 1024) as f64 / n as f64;
            let bytes_per_game_peak = (hwm * 1024) as f64 / n as f64;
            println!(
                "{{\"mode\":\"driver-scaling\",\"games\":{n},\"wall_s\":{secs:.3},\"rss_before_kib\":{rss_before},\"rss_after_kib\":{rss_after},\"peak_rss_kib\":{hwm},\"live_bytes_per_game\":{bytes_per_game_live:.1},\"peak_bytes_per_game\":{bytes_per_game_peak:.1},\"projected_10m_live_gib\":{:.2},\"projected_10m_peak_gib\":{:.2}}}",
                bytes_per_game_live * 10_000_000.0 / (1024.0 * 1024.0 * 1024.0),
                bytes_per_game_peak * 10_000_000.0 / (1024.0 * 1024.0 * 1024.0)
            );
            drop(db);
        }
        other => {
            eprintln!("unknown mode: {other}");
            std::process::exit(2);
        }
    }
}
