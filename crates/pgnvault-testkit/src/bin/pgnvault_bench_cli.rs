//! Benchmark & semantic qualification CLI for paired `pgnvault-core` / `pgnvault-driver`
//! evaluation across 100k, 1M, and dense/messy/nonstandard-start corpora.
//!
//! Usage:
//!   `pgnvault_bench_cli <corpus.pgn> <mode> [resident|file]`
//!
//! Optional env:
//!   `PGNVAULT_WORKERS=<N>` (override worker count for parallel modes)

#![forbid(unsafe_code)]

use std::fs::{self, File};
use std::io::{BufReader, BufWriter, Write};
use std::ops::ControlFlow;
use std::path::PathBuf;
use std::thread;
use std::time::Instant;

use chessdb::metadata::{Fact, PartialDate, Score, TextField};
use chessdb::query::{
    BoardAtom, Cancellation, ExactPosition, Expr, MetadataAtom, PageRequest, PositionSearch, Query,
    QueryPages, RecordAtom, VariationScope, Window,
};
use chessdb::read::{
    Database, OpeningStatistics as OpeningStatisticsTrait, RecordRead, SearchCount,
};
use chessdb::record::{Annotation, Cancel, Entity, Error, Game, Header, Line, Node, Start};
use chessdb::text::TextMatch;
use chessdb::write::{DurableBatchWriter, Mutation};
use chessdb::{BorrowedMainline, MainlineView};
use chessdb::{GameId, MoveNumbering};
use flate2::Compression;
use flate2::write::GzEncoder;
use gigachess::{Board, Variant};
use pgnvault_core::lex::CommentStyle;
use pgnvault_core::parallel::{
    ParallelConfig, ParallelMode, find_speculative_game_splits, parallel_replay, parallel_stats,
};
use pgnvault_core::policy::{ParseMode, RecordId, RecordStatus, SuffixPolicy, VariantMode};
use pgnvault_core::replay::{ReplayConfig, replay_pgn};
use pgnvault_core::san::resolve_san_strict_and_play_fast_bytes;
use pgnvault_core::scan::{ParseOptions, scan_partition, scan_partition_with_observer};
use pgnvault_core::source::{
    CertifiedGzipReader, CertifiedZstdReader, CompressionLimits, scan_gzip_stream_with_limits,
    scan_partition_reader, scan_zstd_stream_with_limits,
};
use pgnvault_core::stats::{StatsCounters, compute_stats};
use pgnvault_core::stream_visit::{
    PgnVisitor, visit_pgn_bytes, visit_pgn_bytes_checked, visit_pgn_reader,
};
use pgnvault_core::writer::{CanonicalWriter, CanonicalWriterConfig, PassthroughWriter};
use pgnvault_driver::{DEFAULT_MAX_READER_BYTES, DriverIngestConfig, PgnDatabase};

const FNV_OFFSET: u64 = 14_695_981_039_346_656_037;
const FNV_PRIME: u64 = 1_099_511_628_211;

#[inline(always)]
fn fnv_mix(acc: u64, v: u64) -> u64 {
    (acc ^ v).wrapping_mul(FNV_PRIME)
}

#[inline(always)]
fn fnv_bytes(mut acc: u64, bytes: &[u8]) -> u64 {
    for &b in bytes {
        acc = (acc ^ u64::from(b)).wrapping_mul(FNV_PRIME);
    }
    acc
}

struct SkipVisitor {
    games: u64,
}
impl PgnVisitor for SkipVisitor {
    #[inline(always)]
    fn wants_tags(&self) -> bool {
        false
    }
    #[inline(always)]
    fn wants_movetext(&self) -> bool {
        false
    }
    #[inline(always)]
    fn wants_variations(&self) -> bool {
        false
    }
    #[inline(always)]
    fn end_game(&mut self, _id: RecordId, _status: RecordStatus) -> ControlFlow<()> {
        self.games += 1;
        ControlFlow::Continue(())
    }
}

struct StatsVisitor {
    counters: StatsCounters,
}
impl PgnVisitor for StatsVisitor {
    #[inline(always)]
    fn tag(&mut self, _name: &[u8], _raw_value: &[u8]) -> ControlFlow<()> {
        self.counters.tags += 1;
        ControlFlow::Continue(())
    }
    #[inline(always)]
    fn san(&mut self, _san: &[u8], symbolic_nag: Option<u8>) -> ControlFlow<()> {
        self.counters.san += 1;
        if symbolic_nag.is_some() {
            self.counters.nags += 1;
        }
        ControlFlow::Continue(())
    }
    #[inline(always)]
    fn nag(&mut self, _code: u16) -> ControlFlow<()> {
        self.counters.nags += 1;
        ControlFlow::Continue(())
    }
    #[inline(always)]
    fn comment(&mut self, _style: CommentStyle, _body: &[u8]) -> ControlFlow<()> {
        self.counters.comments += 1;
        ControlFlow::Continue(())
    }
    #[inline(always)]
    fn begin_variation(&mut self) -> ControlFlow<()> {
        self.counters.variations += 1;
        ControlFlow::Continue(())
    }
    #[inline(always)]
    fn end_game(&mut self, _id: RecordId, status: RecordStatus) -> ControlFlow<()> {
        self.counters.records += 1;
        if !matches!(status, RecordStatus::Incomplete) {
            self.counters.results += 1;
        }
        ControlFlow::Continue(())
    }
}

struct LexicalVisitor {
    games: u64,
    plies: u64,
    game_plies: u64,
    fp: u64,
}
impl PgnVisitor for LexicalVisitor {
    #[inline(always)]
    fn wants_tags(&self) -> bool {
        false
    }
    #[inline(always)]
    fn wants_variations(&self) -> bool {
        false
    }
    #[inline(always)]
    fn begin_game(&mut self, _id: RecordId) -> ControlFlow<()> {
        self.game_plies = 0;
        ControlFlow::Continue(())
    }
    #[inline(always)]
    fn san(&mut self, _san: &[u8], _symbolic_nag: Option<u8>) -> ControlFlow<()> {
        self.game_plies += 1;
        ControlFlow::Continue(())
    }
    #[inline(always)]
    fn end_game(&mut self, _id: RecordId, _status: RecordStatus) -> ControlFlow<()> {
        self.games += 1;
        self.plies += self.game_plies;
        self.fp = fnv_mix(self.fp, self.game_plies);
        ControlFlow::Continue(())
    }
}

struct LegalVisitor {
    games: u64,
    plies: u64,
    errors: u64,
    fp: u64,
    semantic_digest: u64,
    game_plies: u64,
    game_move_hash: u64,
    board: Board,
    fen_buf: Vec<u8>,
    has_fen: bool,
    failed_game: bool,
}
impl LegalVisitor {
    fn new() -> Self {
        Self {
            games: 0,
            plies: 0,
            errors: 0,
            fp: FNV_OFFSET,
            semantic_digest: FNV_OFFSET,
            game_plies: 0,
            game_move_hash: FNV_OFFSET,
            board: Board::startpos(),
            fen_buf: Vec::new(),
            has_fen: false,
            failed_game: false,
        }
    }
}
impl PgnVisitor for LegalVisitor {
    #[inline(always)]
    fn wants_variations(&self) -> bool {
        false
    }
    #[inline(always)]
    fn begin_game(&mut self, _id: RecordId) -> ControlFlow<()> {
        self.game_plies = 0;
        self.game_move_hash = FNV_OFFSET;
        self.has_fen = false;
        self.failed_game = false;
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
        } else if let Ok(fen_str) = std::str::from_utf8(&self.fen_buf)
            && let Ok(b) = gigachess::fen::parse_fen_with_variant(fen_str, Variant::Standard)
        {
            self.board = b;
        } else {
            self.errors += 1;
            self.failed_game = true;
        }
        ControlFlow::Continue(())
    }
    #[inline(always)]
    fn san(&mut self, san: &[u8], _symbolic_nag: Option<u8>) -> ControlFlow<()> {
        if self.failed_game {
            return ControlFlow::Continue(());
        }
        match resolve_san_strict_and_play_fast_bytes(
            &mut self.board,
            san,
            SuffixPolicy::ValidatePresent,
        ) {
            Ok(res) => {
                self.game_plies += 1;
                // Canonical 16-bit move word: from | (to << 6) | (promo << 12)
                // Matches shakmaty (Chess960 castling squares) & disservin natively.
                self.game_move_hash = fnv_mix(self.game_move_hash, u64::from(res.mv.word()));
            }
            Err(_) => {
                self.errors += 1;
                self.failed_game = true;
            }
        }
        ControlFlow::Continue(())
    }
    #[inline(always)]
    fn end_game(&mut self, _id: RecordId, _status: RecordStatus) -> ControlFlow<()> {
        self.games += 1;
        self.plies += self.game_plies;
        self.fp = fnv_mix(self.fp, self.game_plies);
        self.semantic_digest = fnv_mix(
            self.semantic_digest,
            self.game_move_hash ^ self.game_plies.wrapping_shl(1),
        );
        ControlFlow::Continue(())
    }
}

fn compute_db_logical_semantic_digest(db: &PgnDatabase, cancel: &Cancel) -> (usize, u64, u64, u64) {
    let n = db.len();
    db.read(cancel, |s| {
        let mut scratch = ();
        let mut total_plies = 0u64;
        let mut fp = FNV_OFFSET;
        let mut sem = FNV_OFFSET;
        for i in 0..n {
            let ml = s.borrowed_mainline(GameId(i as u64), &mut scratch)?;
            let mut ghash = FNV_OFFSET;
            let mut gplies = 0u64;
            for w in ml.moves().moves() {
                ghash = fnv_mix(ghash, u64::from(w));
                gplies += 1;
            }
            total_plies += gplies;
            fp = fnv_mix(fp, gplies);
            sem = fnv_mix(sem, ghash ^ gplies.wrapping_shl(1));
        }
        Ok((n, total_plies, fp, sem))
    })
    .expect("logical semantic digest scan")
}

fn dir_size_bytes(path: &std::path::Path) -> u64 {
    fs::read_dir(path)
        .map(|rd| {
            rd.flatten()
                .filter_map(|e| e.metadata().ok().map(|m| m.len()))
                .sum()
        })
        .unwrap_or(0)
}

fn run_fixture_suite() {
    let t0 = Instant::now();
    // 1. Dense-annotation fixture (deep nested RAVs, NAGs, multi-line comments, 200 games)
    let mut dense = Vec::with_capacity(200_000);
    for i in 0..200u32 {
        let g = format!(
            "[Event \"Dense {i}\"]\n[Site \"QualLab\"]\n[Date \"2026.12.21\"]\n[Round \"{i}\"]\n[White \"DenseW{i}\"]\n[Black \"DenseB{i}\"]\n[Result \"1-0\"]\n\n{{Intro comment line 1\nline 2 for game {i}}} 1. e4! {{Strong center}} (1. d4 $2 {{Queen pawn}} (1. c4?! e5 2. Nc3 Nf6) 1... d5 2. c4 e6) 1... c5 $14 2. Nf3 d6 3. d4 cxd4 4. Nxd4 Nf6 5. Nc3 a6 {{Najdorf {i}}} 1-0\n\n"
        );
        dense.extend_from_slice(g.as_bytes());
    }
    let opts = ParseOptions::default();
    let rcfg = ReplayConfig {
        variant_mode: VariantMode::AutoFromTag,
        parse_options: opts.clone(),
        ..ReplayConfig::default()
    };
    let (d_st_seq, d_srep_seq) = compute_stats(&dense, &opts);
    let (d_st_par, d_srep_par) = parallel_stats(
        &dense,
        ParallelConfig {
            mode: ParallelMode::OneShot,
            workers: 4,
        },
        &opts,
        None,
    );
    assert_eq!(d_st_seq, d_st_par);
    assert_eq!(d_srep_seq, d_srep_par);
    let (d_rp_seq, d_rrep_seq) = replay_pgn(&dense, &rcfg);
    let (d_rp_par, d_rrep_par) = parallel_replay(
        &dense,
        ParallelConfig {
            mode: ParallelMode::OneShot,
            workers: 4,
        },
        &rcfg,
        None,
    );
    assert_eq!(d_rp_seq, d_rp_par);
    assert_eq!(d_rrep_seq, d_rrep_par);
    let d_db = PgnDatabase::from_bytes_with_config(dense.as_slice(), DriverIngestConfig::compact())
        .expect("dense ingest");
    assert_eq!(d_db.len(), 200);
    let d_pass = d_db
        .export_passthrough_for_snapshot(d_db.snapshot())
        .unwrap();
    assert_eq!(d_pass, dense);
    let d_canon = d_db
        .export_canonical_for_snapshot(d_db.snapshot(), CanonicalWriterConfig::default())
        .unwrap();
    let (d_rp_canon, _) = replay_pgn(&d_canon, &rcfg);
    assert_eq!(d_rp_canon.len(), 200);
    for (a, b) in d_rp_seq.iter().zip(d_rp_canon.iter()) {
        assert_eq!(a.moves2_mainline, b.moves2_mainline);
        assert_eq!(a.final_board96_canonical, b.final_board96_canonical);
        assert_eq!(a.variations.len(), b.variations.len());
    }

    // 2. Messy-input fixture (offset-0 BOM, % escapes, CRLF, mid-file & EOF incomplete records,
    //    duplicate tags, non-leading BOM, invalid UTF-8 in tolerant vs strict)
    let mut messy = b"\xEF\xBB\xBF% leading escape\r\n".to_vec();
    messy.extend_from_slice(
        b"[Event \"Messy1\"]\r\n[White \"W1\"]\r\n[White \"W1Dup\"]\r\n[Black \"B1\"]\r\n[Result \"1-0\"]\r\n\r\n1. e4 e5 1-0\r\n\r\n",
    );
    messy.extend_from_slice(
        b"[Event \"MidIncomplete\"]\r\n[White \"W2\"]\r\n[Black \"B2\"]\r\n\r\n1. d4 d5\r\n\r\n",
    );
    messy.extend_from_slice(
        b"[Event \"NonLeadBomAndUtf8\"]\r\n[White \"W3\"]\r\n[Black \"B3\"]\r\n[Result \"*\"]\r\n\r\n1. c4 {\xFF\xFE} \xEF\xBB\xBF e5 *\r\n\r\n",
    );
    messy.extend_from_slice(b"[Event \"EofIncomplete\"]\r\n\r\n1. Nf3 Nf6\r\n");

    let mut messy_strict_diags = 0usize;
    let mut messy_tol_diags = 0usize;
    for pm in [ParseMode::Strict, ParseMode::Tolerant] {
        let pm_opts = ParseOptions {
            parse_mode: pm,
            ..ParseOptions::default()
        };
        let pm_rcfg = ReplayConfig {
            parse_options: pm_opts.clone(),
            ..ReplayConfig::default()
        };
        let (part, scan_rep) = scan_partition(&messy, &pm_opts);
        assert_eq!(part.scan_report, scan_rep);
        let (st_seq, rep_seq) = compute_stats(&messy, &pm_opts);
        let (st_pre, rep_pre) = parallel_stats(
            &messy,
            ParallelConfig {
                mode: ParallelMode::Preindexed,
                workers: 4,
            },
            &pm_opts,
            Some(&part),
        );
        assert_eq!(st_seq, st_pre);
        assert_eq!(rep_seq, rep_pre);
        let (rp_seq, rrep_seq) = replay_pgn(&messy, &pm_rcfg);
        let (rp_pre, rrep_pre) = parallel_replay(
            &messy,
            ParallelConfig {
                mode: ParallelMode::Preindexed,
                workers: 4,
            },
            &pm_rcfg,
            Some(&part),
        );
        assert_eq!(rp_seq, rp_pre);
        assert_eq!(rrep_seq, rrep_pre);
        if pm == ParseMode::Strict {
            messy_strict_diags = rrep_seq.diagnostics.len();
            assert!(!rep_seq.decoder_verified);
        } else {
            messy_tol_diags = rrep_seq.diagnostics.len();
            assert!(messy_tol_diags >= 3);
        }
    }

    // 3. Nonstandard-start fixture (Standard FEN + Chess960 castling + SetUp/FEN)
    let nonstd = concat!(
        "[Event \"StdFen\"]\n[Site \"Lab\"]\n[Date \"2026.12.21\"]\n[Round \"1\"]\n[White \"A\"]\n[Black \"B\"]\n[Result \"1-0\"]\n[SetUp \"1\"]\n[FEN \"r1bqkbnr/pppp1ppp/2n5/4p3/4P3/5N2/PPPP1PPP/RNBQKB1R w KQkq - 2 3\"]\n\n3. Bb5 a6 4. Ba4 Nf6 5. O-O 1-0\n\n",
        "[Event \"Chess960Cast\"]\n[Site \"Lab\"]\n[Date \"2026.12.21\"]\n[Round \"2\"]\n[White \"C\"]\n[Black \"D\"]\n[Result \"*\"]\n[Variant \"Chess960\"]\n[SetUp \"1\"]\n[FEN \"rk2r3/pppppppp/8/8/8/8/PPPPPPPP/RK2R3 w AEae - 0 1\"]\n\n1. O-O O-O 2. d4 d5 *\n"
    )
    .as_bytes();
    let mut ncfg = DriverIngestConfig::compact();
    ncfg.replay.variant_mode = VariantMode::AutoFromTag;
    let ndb = PgnDatabase::from_bytes_with_config(nonstd, ncfg.clone()).expect("nonstd ingest");
    assert_eq!(ndb.len(), 2);
    let ncanon = ndb
        .export_canonical_for_snapshot(ndb.snapshot(), CanonicalWriterConfig::default())
        .expect("nonstd canonical");
    let ndb2 = PgnDatabase::from_bytes_with_config(ncanon, ncfg).expect("nonstd reparse");
    let cancel = Cancel::default();
    for id in [GameId(0), GameId(1)] {
        let a = ndb
            .read(&cancel, |s| Ok(s.read_record(id, &mut ())?.record))
            .unwrap();
        let b = ndb2
            .read(&cancel, |s| Ok(s.read_record(id, &mut ())?.record))
            .unwrap();
        assert_eq!(a, b);
    }

    let ns = t0.elapsed().as_nanos();
    println!(
        "{{\"mode\":\"fixture-suite\",\"dense_games\":200,\"dense_variations\":{},\"messy_strict_diags\":{messy_strict_diags},\"messy_tolerant_diags\":{messy_tol_diags},\"nonstandard_games\":2,\"errors\":0,\"ns\":{ns}}}",
        d_st_seq.variations
    );
}

fn main() {
    let mut args = std::env::args().skip(1);
    let path = args
        .next()
        .expect("usage: pgnvault_bench_cli <corpus.pgn> <mode> [resident|file]");
    let mode = args
        .next()
        .expect("usage: pgnvault_bench_cli <corpus.pgn> <mode> [resident|file]");
    let io_mode = args.next().unwrap_or_else(|| "resident".to_string());
    let extra_arg = args.next();

    if mode == "fixture-suite" {
        run_fixture_suite();
        return;
    }

    let opts = ParseOptions::default();
    let workers = std::env::var("PGNVAULT_WORKERS")
        .ok()
        .and_then(|s| s.parse::<usize>().ok())
        .filter(|&n| n >= 1)
        .unwrap_or_else(|| {
            thread::available_parallelism()
                .map(|n| n.get())
                .unwrap_or(4)
        });

    if mode == "stream-gzip" {
        let f = File::open(&path).expect("open gz");
        let t0 = Instant::now();
        let limits = CompressionLimits {
            max_decompressed_bytes: 2 * 1024 * 1024 * 1024,
            ..CompressionLimits::default()
        };
        let (part, rep) = scan_gzip_stream_with_limits(f, &opts, limits);
        let ns = t0.elapsed().as_nanos();
        assert!(
            rep.decoder_verified,
            "gzip stream not verified: {:?}",
            rep.diagnostics
        );
        let gz_bytes = fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
        println!(
            "{{\"mode\":\"stream-gzip\",\"verification_scope\":\"structural_partition\",\"games\":{},\"compressed_bytes\":{gz_bytes},\"decoded_bytes\":{},\"errors\":{},\"diag_count\":{},\"decoder_verified\":{},\"ns\":{ns}}}",
            part.records.len(),
            part.total_bytes,
            rep.error_records,
            rep.diagnostics.len(),
            rep.decoder_verified
        );
        return;
    }

    if mode == "stream-zstd" {
        let f = File::open(&path).expect("open zst");
        let t0 = Instant::now();
        let limits = CompressionLimits {
            max_decompressed_bytes: 2 * 1024 * 1024 * 1024,
            ..CompressionLimits::default()
        };
        let (part, rep) = scan_zstd_stream_with_limits(f, &opts, limits);
        let ns = t0.elapsed().as_nanos();
        assert!(
            rep.decoder_verified,
            "zstd stream not verified: {:?}",
            rep.diagnostics
        );
        let zst_bytes = fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
        println!(
            "{{\"mode\":\"stream-zstd\",\"verification_scope\":\"structural_partition\",\"games\":{},\"compressed_bytes\":{zst_bytes},\"decoded_bytes\":{},\"errors\":{},\"diag_count\":{},\"decoder_verified\":{},\"ns\":{ns}}}",
            part.records.len(),
            part.total_bytes,
            rep.error_records,
            rep.diagnostics.len(),
            rep.decoder_verified
        );
        return;
    }

    if mode == "stream-gzip-legal" {
        let f = File::open(&path).expect("open gz");
        let t0 = Instant::now();
        let limits = CompressionLimits {
            max_decompressed_bytes: 2 * 1024 * 1024 * 1024,
            ..CompressionLimits::default()
        };
        let mut gz = CertifiedGzipReader::with_limits(f, limits);
        let mut v = LegalVisitor::new();
        let rep = visit_pgn_reader(&mut gz, &opts, &mut v).expect("certified gzip legal stream");
        let ns = t0.elapsed().as_nanos();
        let gz_bytes = fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
        let verified = rep.decoder_verified && gz.is_verified() && !gz.is_corrupt();
        println!(
            "{{\"mode\":\"stream-gzip-legal\",\"verification_scope\":\"full_legal_semantic_certified_gzip\",\"games\":{},\"plies\":{},\"compressed_bytes\":{gz_bytes},\"decoded_bytes\":{},\"errors\":{},\"diag_count\":{},\"decoder_verified\":{verified},\"fingerprint\":{},\"semantic_digest\":{},\"ns\":{ns}}}",
            v.games,
            v.plies,
            gz.decompressed_bytes(),
            v.errors + rep.error_records,
            rep.diagnostics.len(),
            v.fp,
            v.semantic_digest
        );
        return;
    }

    if mode == "stream-zstd-legal" {
        let f = File::open(&path).expect("open zst");
        let t0 = Instant::now();
        let limits = CompressionLimits {
            max_decompressed_bytes: 2 * 1024 * 1024 * 1024,
            ..CompressionLimits::default()
        };
        let mut dec = CertifiedZstdReader::with_limits(f, limits);
        let mut v = LegalVisitor::new();
        let rep = visit_pgn_reader(&mut dec, &opts, &mut v).expect("certified zstd legal stream");
        let ns = t0.elapsed().as_nanos();
        let zst_bytes = fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
        let verified = rep.decoder_verified && dec.is_verified() && !dec.is_corrupt();
        println!(
            "{{\"mode\":\"stream-zstd-legal\",\"verification_scope\":\"full_legal_semantic_certified_zstd\",\"games\":{},\"plies\":{},\"compressed_bytes\":{zst_bytes},\"decoded_bytes\":{},\"errors\":{},\"diag_count\":{},\"decoder_verified\":{verified},\"fingerprint\":{},\"semantic_digest\":{},\"ns\":{ns}}}",
            v.games,
            v.plies,
            dec.decompressed_bytes(),
            v.errors + rep.error_records,
            rep.diagnostics.len(),
            v.fp,
            v.semantic_digest
        );
        return;
    }

    if mode == "driver-scale" {
        let src_bytes = fs::metadata(&path).expect("stat source").len();
        // Exercise intentional DEFAULT_MAX_READER_BYTES (64 MiB) limit on large corpora
        let reader_cap_rejected = if src_bytes > DEFAULT_MAX_READER_BYTES as u64 {
            let f = File::open(&path).expect("open for from_reader cap check");
            matches!(
                PgnDatabase::from_reader(BufReader::new(f), DriverIngestConfig::compact()),
                Err(Error::ResourceLimit)
            )
        } else {
            false
        };

        let tmp_dir: PathBuf =
            std::env::temp_dir().join(format!("pgnvault-driver-scale-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp_dir);
        fs::create_dir_all(&tmp_dir).expect("mkdir");
        let ws_dir = tmp_dir.join("ws");

        let t_cold = Instant::now();
        let db = PgnDatabase::open_with_workspace(&path, &ws_dir, DriverIngestConfig::compact())
            .expect("open_with_workspace");
        let cold_open_ns = t_cold.elapsed().as_nanos();
        let games = db.len();
        let snap0 = db.snapshot();
        let cancel = Cancel::default();
        let (_, pre_plies, pre_fp, pre_sem) = compute_db_logical_semantic_digest(&db, &cancel);

        // Warm queries (representative metadata, exact position, and opening explorer)
        let first_white = db
            .read(&cancel, |s| {
                Ok(s.read_record(GameId(0), &mut ())?
                    .record
                    .game
                    .header
                    .white
                    .name
                    .unwrap_or_default())
            })
            .unwrap();
        let t_q1 = Instant::now();
        let white_matches = db
            .read(&cancel, |s| {
                let q = Query::new(Expr::atom(RecordAtom::Metadata(MetadataAtom::Text {
                    field: TextField::White,
                    value: first_white.clone(),
                    mode: TextMatch::Exact,
                })));
                s.query_count(&q)
            })
            .unwrap();
        let q_meta_ns = t_q1.elapsed().as_nanos();

        let mut e4_board = Board::startpos();
        let e4_mv = e4_board
            .legal_moves()
            .into_iter()
            .find(|m| m.to_uci_string() == "e2e4")
            .unwrap();
        e4_board.play(e4_mv).unwrap();
        let e4_target = ExactPosition::from_board(&e4_board);

        let t_q2 = Instant::now();
        let pos_page_len = db
            .read(&cancel, |s| {
                let win = Window::new(1, 20, 1, MoveNumbering::Fen, VariationScope::Mainline)
                    .expect("window");
                let q = Query::new(Expr::atom(RecordAtom::Exists(
                    PositionSearch::new(Expr::atom(BoardAtom::Exact(e4_target.clone())), win)
                        .expect("pos search"),
                )));
                let page = s.page(&q, &PageRequest::new(25).unwrap(), Cancellation::default())?;
                Ok(page.ids.len())
            })
            .unwrap();
        let q_pos_ns = t_q2.elapsed().as_nanos();

        let t_q3 = Instant::now();
        let opening_total = db
            .read(&cancel, |s| {
                let q_all = Query::new(Expr::atom(RecordAtom::Metadata(MetadataAtom::Number {
                    field: chessdb::metadata::NumberField::MainlinePlies,
                    min: Some(0),
                    max: None,
                })));
                let stats = s.opening_statistics(&q_all, &e4_target)?;
                Ok(stats.total)
            })
            .unwrap();
        let q_open_ns = t_q3.elapsed().as_nanos();

        // Edit (Insert + Replace) -> passthrough export -> reopen verification
        let inserted_game = Game {
            header: Header {
                id: GameId(0),
                white: Entity {
                    id: None,
                    name: Some("ScaleEditWhite".into()),
                },
                black: Entity {
                    id: None,
                    name: Some("ScaleEditBlack".into()),
                },
                event: Entity {
                    id: None,
                    name: Some("ScaleQual1M".into()),
                },
                site: Entity {
                    id: None,
                    name: Some("Lab".into()),
                },
                date: PartialDate {
                    year: 2026,
                    month: Some(12),
                    day: Some(21),
                },
                white_elo: Fact::Value(2500),
                black_elo: Fact::Value(2490),
                result: Fact::Value(Score::WhiteWin),
                eco: Some("C20".into()),
                round: Some("1".into()),
                tags: Default::default(),
                mainline_plies: 1,
            },
            start: Start::Standard,
            line: Line {
                initial_comments: vec!["1M edit check".into()],
                moves: vec![Node {
                    word: e4_mv.word(),
                    annotation: Annotation {
                        before: vec![],
                        after: vec![],
                        nags: vec![1],
                    },
                    alternatives: vec![],
                }],
            },
        };
        let t_edit = Instant::now();
        let receipt = db
            .commit_batch(
                snap0,
                vec![Mutation::Insert(inserted_game.clone())],
                &cancel,
            )
            .expect("1M commit_batch");
        let commit_ns = t_edit.elapsed().as_nanos();

        let keep_export_path = if io_mode == "export-out" {
            extra_arg.as_ref().map(PathBuf::from)
        } else {
            None
        };
        let export_path = keep_export_path
            .clone()
            .unwrap_or_else(|| tmp_dir.join("export_pass.pgn"));
        let t_pass = Instant::now();
        {
            let ef = File::create(&export_path).expect("create export");
            let mut ew = BufWriter::with_capacity(1 << 20, ef);
            db.export_passthrough_to_writer(receipt.snapshot, &mut ew)
                .expect("export_passthrough_to_writer");
            ew.flush().expect("flush");
        }
        let pass_export_ns = t_pass.elapsed().as_nanos();
        let pass_export_bytes = fs::metadata(&export_path).map(|m| m.len()).unwrap_or(0);

        // Drop live handle before cold reopen to measure true single-handle reopen RSS at 1M scale.
        drop(db);

        let t_reopen = Instant::now();
        let reopened =
            PgnDatabase::open_with_workspace(&path, &ws_dir, DriverIngestConfig::compact())
                .expect("reopen 1M");
        let reopen_ns = t_reopen.elapsed().as_nanos();
        assert_eq!(reopened.snapshot(), receipt.snapshot);
        assert_eq!(reopened.len(), games + 1);
        let got_inserted = reopened
            .read(&cancel, |s| {
                Ok(s.read_record(receipt.inserted[0], &mut ())?.record.game)
            })
            .unwrap();
        assert_eq!(
            got_inserted.header.event.name.as_deref(),
            Some("ScaleQual1M")
        );
        assert_eq!(got_inserted.line.moves.len(), 1);
        assert_eq!(
            got_inserted.line.initial_comments,
            vec!["1M edit check".to_string()]
        );
        assert_eq!(got_inserted.line.moves[0].annotation.nags, vec![1]);

        let (_, post_plies, post_fp, post_sem) =
            compute_db_logical_semantic_digest(&reopened, &cancel);
        let expected_mut_game_hash = fnv_mix(FNV_OFFSET, u64::from(e4_mv.word()));
        let expected_post_fp = fnv_mix(pre_fp, 1);
        let expected_post_sem = fnv_mix(pre_sem, expected_mut_game_hash ^ (1u64 << 1));
        assert_eq!(post_plies, pre_plies + 1, "reopened ply total mismatch");
        assert_eq!(
            post_fp, expected_post_fp,
            "reopened ply fingerprint mismatch"
        );
        assert_eq!(
            post_sem, expected_post_sem,
            "reopened whole-dataset semantic digest mismatch"
        );

        let ws_bytes = dir_size_bytes(&ws_dir);
        let _ = fs::remove_dir_all(&tmp_dir);

        println!(
            "{{\"mode\":\"driver-scale\",\"verification_scope\":\"full_logical_reopen_semantic\",\"games\":{games},\"after_edit_games\":{},\"pre_plies\":{pre_plies},\"post_plies\":{post_plies},\"pre_semantic_digest\":{pre_sem},\"post_semantic_digest\":{post_sem},\"source_bytes\":{src_bytes},\"workspace_bytes\":{ws_bytes},\"pass_export_bytes\":{pass_export_bytes},\"from_reader_64m_cap_rejected\":{reader_cap_rejected},\"white_matches\":{white_matches},\"pos_page_len\":{pos_page_len},\"opening_e4_games\":{opening_total},\"cold_open_ns\":{cold_open_ns},\"q_meta_ns\":{q_meta_ns},\"q_pos_ns\":{q_pos_ns},\"q_open_ns\":{q_open_ns},\"commit_ns\":{commit_ns},\"pass_export_ns\":{pass_export_ns},\"reopen_ns\":{reopen_ns},\"errors\":0,\"ns\":{cold_open_ns}}}",
            games + 1
        );
        return;
    }

    if mode == "canonical-stream" {
        let data = fs::read(&path).expect("failed to read corpus");
        let (part, rep) = scan_partition(&data, &opts);
        let replay_cfg = ReplayConfig {
            variant_mode: VariantMode::AutoFromTag,
            parse_options: opts.clone(),
            ..ReplayConfig::default()
        };
        let writer = CanonicalWriter::new(CanonicalWriterConfig::default());
        let mut out_writer = if io_mode == "out" {
            extra_arg.as_ref().map(|p| {
                BufWriter::with_capacity(1 << 20, File::create(p).expect("create canonical out"))
            })
        } else {
            None
        };
        let t_w = Instant::now();
        let mut total_bytes = 0u64;
        let mut digest = FNV_OFFSET;
        for (idx, span) in part.records.iter().enumerate() {
            let slice = &data[span.trimmed_range.start as usize..span.trimmed_range.end as usize];
            let rec = writer
                .format_record_bytes(slice, span.trimmed_range.start, span.id, &replay_cfg)
                .expect("canonical format");
            if idx > 0 {
                total_bytes += 1;
                digest = fnv_bytes(digest, b"\n");
                if let Some(w) = out_writer.as_mut() {
                    w.write_all(b"\n").expect("write sep");
                }
            }
            total_bytes += rec.len() as u64;
            digest = fnv_bytes(digest, &rec);
            if let Some(w) = out_writer.as_mut() {
                w.write_all(&rec).expect("write rec");
            }
        }
        if let Some(w) = out_writer.as_mut() {
            w.flush().expect("flush canonical out");
        }
        let ns = t_w.elapsed().as_nanos();
        println!(
            "{{\"mode\":\"canonical-stream\",\"games\":{},\"bytes\":{total_bytes},\"canonical_digest\":{digest},\"errors\":{},\"diag_count\":{},\"ns\":{ns}}}",
            part.records.len(),
            rep.error_records,
            rep.diagnostics.len()
        );
        return;
    }

    if io_mode == "file" {
        let f = File::open(&path).expect("failed to open corpus file");
        let t0 = Instant::now();
        match mode.as_str() {
            "skip" => {
                let mut v = SkipVisitor { games: 0 };
                let rep = visit_pgn_reader(f, &opts, &mut v).expect("read");
                let ns = t0.elapsed().as_nanos();
                println!(
                    "{{\"mode\":\"skip\",\"io\":\"file\",\"games\":{},\"errors\":{},\"diag_count\":{},\"decoder_verified\":{},\"ns\":{ns}}}",
                    v.games,
                    rep.error_records,
                    rep.diagnostics.len(),
                    rep.decoder_verified
                );
            }
            "stats" => {
                let mut v = StatsVisitor {
                    counters: StatsCounters::default(),
                };
                let rep = visit_pgn_reader(f, &opts, &mut v).expect("read");
                let ns = t0.elapsed().as_nanos();
                println!(
                    "{{\"mode\":\"stats\",\"io\":\"file\",\"games\":{},\"tags\":{},\"san\":{},\"nags\":{},\"comments\":{},\"variations\":{},\"results\":{},\"errors\":{},\"diag_count\":{},\"decoder_verified\":{},\"ns\":{ns}}}",
                    v.counters.records,
                    v.counters.tags,
                    v.counters.san,
                    v.counters.nags,
                    v.counters.comments,
                    v.counters.variations,
                    v.counters.results,
                    rep.error_records,
                    rep.diagnostics.len(),
                    rep.decoder_verified
                );
            }
            "lexical" => {
                let mut v = LexicalVisitor {
                    games: 0,
                    plies: 0,
                    game_plies: 0,
                    fp: FNV_OFFSET,
                };
                let rep = visit_pgn_reader(f, &opts, &mut v).expect("read");
                let ns = t0.elapsed().as_nanos();
                println!(
                    "{{\"mode\":\"lexical\",\"io\":\"file\",\"games\":{},\"plies\":{},\"errors\":{},\"diag_count\":{},\"fingerprint\":{},\"ns\":{ns}}}",
                    v.games,
                    v.plies,
                    rep.error_records,
                    rep.diagnostics.len(),
                    v.fp
                );
            }
            "legal" => {
                let mut v = LegalVisitor::new();
                let rep = visit_pgn_reader(f, &opts, &mut v).expect("read");
                let ns = t0.elapsed().as_nanos();
                println!(
                    "{{\"mode\":\"legal\",\"io\":\"file\",\"games\":{},\"plies\":{},\"errors\":{},\"diag_count\":{},\"decoder_verified\":{},\"fingerprint\":{},\"semantic_digest\":{},\"ns\":{ns}}}",
                    v.games,
                    v.plies,
                    v.errors + rep.error_records,
                    rep.diagnostics.len(),
                    rep.decoder_verified,
                    v.fp,
                    v.semantic_digest
                );
            }
            "scan-reader" => {
                let (part, rep) = scan_partition_reader(f, &opts);
                let ns = t0.elapsed().as_nanos();
                println!(
                    "{{\"mode\":\"scan-reader\",\"verification_scope\":\"structural_partition\",\"io\":\"file\",\"games\":{},\"bytes\":{},\"errors\":{},\"diag_count\":{},\"decoder_verified\":{},\"ns\":{ns}}}",
                    part.records.len(),
                    part.total_bytes,
                    rep.error_records,
                    rep.diagnostics.len(),
                    rep.decoder_verified
                );
            }
            other => {
                eprintln!("unknown file mode: {other}");
                std::process::exit(2);
            }
        }
        return;
    }

    let data = fs::read(&path).expect("failed to read corpus file");
    let t0 = Instant::now();

    match mode.as_str() {
        "skip" => {
            let mut games = 0u64;
            let (_trailing, rep) = scan_partition_with_observer(&data, &opts, |_span| {
                games += 1;
                ControlFlow::Continue(())
            });
            let ns = t0.elapsed().as_nanos();
            println!(
                "{{\"mode\":\"skip\",\"games\":{games},\"errors\":{},\"diag_count\":{},\"decoder_verified\":{},\"ns\":{ns}}}",
                rep.error_records,
                rep.diagnostics.len(),
                rep.decoder_verified
            );
        }
        "stats" => {
            let (st, rep) = compute_stats(&data, &opts);
            let ns = t0.elapsed().as_nanos();
            println!(
                "{{\"mode\":\"stats\",\"games\":{},\"tags\":{},\"san\":{},\"nags\":{},\"comments\":{},\"variations\":{},\"results\":{},\"errors\":{},\"diag_count\":{},\"decoder_verified\":{},\"ns\":{ns}}}",
                st.records,
                st.tags,
                st.san,
                st.nags,
                st.comments,
                st.variations,
                st.results,
                rep.error_records,
                rep.diagnostics.len(),
                rep.decoder_verified
            );
        }
        "stats-par" => {
            let cfg = ParallelConfig {
                mode: ParallelMode::OneShot,
                workers,
            };
            let (st, rep) = parallel_stats(&data, cfg, &opts, None);
            let ns = t0.elapsed().as_nanos();
            println!(
                "{{\"mode\":\"stats-par\",\"workers\":{workers},\"games\":{},\"tags\":{},\"san\":{},\"nags\":{},\"comments\":{},\"variations\":{},\"results\":{},\"errors\":{},\"diag_count\":{},\"decoder_verified\":{},\"ns\":{ns}}}",
                st.records,
                st.tags,
                st.san,
                st.nags,
                st.comments,
                st.variations,
                st.results,
                rep.error_records,
                rep.diagnostics.len(),
                rep.decoder_verified
            );
        }
        "lexical" => {
            let mut v = LexicalVisitor {
                games: 0,
                plies: 0,
                game_plies: 0,
                fp: FNV_OFFSET,
            };
            let rep = visit_pgn_bytes(&data, &opts, &mut v);
            let ns = t0.elapsed().as_nanos();
            println!(
                "{{\"mode\":\"lexical\",\"games\":{},\"plies\":{},\"errors\":{},\"diag_count\":{},\"fingerprint\":{},\"ns\":{ns}}}",
                v.games,
                v.plies,
                rep.error_records,
                rep.diagnostics.len(),
                v.fp
            );
        }
        "legal" => {
            let mut v = LegalVisitor::new();
            let rep = visit_pgn_bytes(&data, &opts, &mut v);
            let ns = t0.elapsed().as_nanos();
            println!(
                "{{\"mode\":\"legal\",\"games\":{},\"plies\":{},\"errors\":{},\"diag_count\":{},\"decoder_verified\":{},\"fingerprint\":{},\"semantic_digest\":{},\"ns\":{ns}}}",
                v.games,
                v.plies,
                v.errors + rep.error_records,
                rep.diagnostics.len(),
                rep.decoder_verified,
                v.fp,
                v.semantic_digest
            );
        }
        "legal-par" => {
            struct ChunkLegal {
                inner: LegalVisitor,
                per_game: Vec<(u64, u64)>,
            }
            impl PgnVisitor for ChunkLegal {
                #[inline(always)]
                fn wants_variations(&self) -> bool {
                    false
                }
                #[inline(always)]
                fn begin_game(&mut self, id: RecordId) -> ControlFlow<()> {
                    self.inner.begin_game(id)
                }
                #[inline(always)]
                fn tag(&mut self, name: &[u8], raw_value: &[u8]) -> ControlFlow<()> {
                    self.inner.tag(name, raw_value)
                }
                #[inline(always)]
                fn begin_movetext(&mut self) -> ControlFlow<()> {
                    self.inner.begin_movetext()
                }
                #[inline(always)]
                fn san(&mut self, san: &[u8], sym: Option<u8>) -> ControlFlow<()> {
                    self.inner.san(san, sym)
                }
                #[inline(always)]
                fn end_game(&mut self, id: RecordId, status: RecordStatus) -> ControlFlow<()> {
                    self.per_game
                        .push((self.inner.game_plies, self.inner.game_move_hash));
                    self.inner.end_game(id, status)
                }
            }

            let data_ref = data.as_slice();
            let opts_ref = &opts;

            let mut spec_done = None;
            if let Some(splits) = find_speculative_game_splits(data_ref, workers) {
                let num_chunks = splits.len() - 1;
                type SpecLegalOut = (bool, u64, u64, u64, usize, Vec<(u64, u64)>);
                let mut chunk_outputs: Vec<SpecLegalOut> = Vec::with_capacity(num_chunks);
                thread::scope(|s| {
                    let mut handles = Vec::with_capacity(num_chunks);
                    for w in splits.windows(2) {
                        let slice = &data_ref[w[0]..w[1]];
                        handles.push(s.spawn(move || {
                            let mut v = ChunkLegal {
                                inner: LegalVisitor::new(),
                                per_game: Vec::with_capacity(slice.len() / 600),
                            };
                            let (r, clean) = visit_pgn_bytes_checked(slice, opts_ref, &mut v);
                            (
                                clean && v.inner.errors == 0,
                                v.inner.games,
                                v.inner.plies,
                                v.inner.errors + r.error_records,
                                r.diagnostics.len(),
                                v.per_game,
                            )
                        }));
                    }
                    for h in handles {
                        chunk_outputs.push(h.join().expect("worker panicked"));
                    }
                });
                if chunk_outputs.iter().all(|c| c.0) {
                    let mut games = 0u64;
                    let mut plies = 0u64;
                    let mut errors = 0u64;
                    let mut diag_count = 0usize;
                    let mut fp = FNV_OFFSET;
                    let mut sem = FNV_OFFSET;
                    for (_, g, p, e, d, per_game) in chunk_outputs {
                        games += g;
                        plies += p;
                        errors += e;
                        diag_count += d;
                        for (gp, mh) in per_game {
                            fp = fnv_mix(fp, gp);
                            sem = fnv_mix(sem, mh ^ gp.wrapping_shl(1));
                        }
                    }
                    spec_done = Some((games, plies, errors, diag_count, fp, sem));
                }
            }

            let (games, plies, errors, diag_count, fp, sem) = if let Some(res) = spec_done {
                res
            } else {
                let (part, rep) = scan_partition(&data, &opts);
                let n = part.records.len();
                let chunk_size = n.div_ceil(workers).max(1);
                type FallbackLegalOut = (u64, u64, u64, usize, Vec<(u64, u64)>);
                let mut chunk_outputs: Vec<FallbackLegalOut> = Vec::with_capacity(workers);
                thread::scope(|s| {
                    let mut handles = Vec::new();
                    for chunk in part.records.chunks(chunk_size) {
                        handles.push(s.spawn(move || {
                            let start = chunk.first().unwrap().trimmed_range.start as usize;
                            let end = chunk.last().unwrap().trimmed_range.end as usize;
                            let mut v = ChunkLegal {
                                inner: LegalVisitor::new(),
                                per_game: Vec::with_capacity(chunk.len()),
                            };
                            let r = visit_pgn_bytes(&data_ref[start..end], opts_ref, &mut v);
                            (
                                v.inner.games,
                                v.inner.plies,
                                v.inner.errors + r.error_records,
                                r.diagnostics.len(),
                                v.per_game,
                            )
                        }));
                    }
                    for h in handles {
                        chunk_outputs.push(h.join().expect("worker panicked"));
                    }
                });
                let mut games = 0u64;
                let mut plies = 0u64;
                let mut errors = rep.error_records;
                let mut diag_count = rep.diagnostics.len();
                let mut fp = FNV_OFFSET;
                let mut sem = FNV_OFFSET;
                for (g, p, e, d, per_game) in chunk_outputs {
                    games += g;
                    plies += p;
                    errors += e;
                    diag_count += d;
                    for (gp, mh) in per_game {
                        fp = fnv_mix(fp, gp);
                        sem = fnv_mix(sem, mh ^ gp.wrapping_shl(1));
                    }
                }
                (games, plies, errors, diag_count, fp, sem)
            };
            let ns = t0.elapsed().as_nanos();
            println!(
                "{{\"mode\":\"legal-par\",\"workers\":{workers},\"games\":{games},\"plies\":{plies},\"errors\":{errors},\"diag_count\":{diag_count},\"fingerprint\":{fp},\"semantic_digest\":{sem},\"ns\":{ns}}}"
            );
        }
        "replay-compact" | "replay-compact-par" | "replay-full" | "replay-full-par" => {
            let compact = mode.starts_with("replay-compact");
            let parallel = mode.ends_with("-par");
            let replay_cfg = ReplayConfig {
                variant_mode: VariantMode::AutoFromTag,
                parse_options: opts,
                materialize_ply_board96: !compact,
                ..ReplayConfig::default()
            };
            let (recs, rep) = if !parallel {
                replay_pgn(&data, &replay_cfg)
            } else {
                parallel_replay(
                    &data,
                    ParallelConfig {
                        mode: ParallelMode::OneShot,
                        workers,
                    },
                    &replay_cfg,
                    None,
                )
            };
            let mut plies = 0u64;
            let mut fp = FNV_OFFSET;
            let mut sem = FNV_OFFSET;
            for r in &recs {
                let gp = (r.moves2_mainline.len() / 2) as u64;
                let mut mh = FNV_OFFSET;
                for pair in r.moves2_mainline.chunks_exact(2) {
                    let word = u16::from_le_bytes([pair[0], pair[1]]);
                    mh = fnv_mix(mh, u64::from(word));
                }
                plies += gp;
                fp = fnv_mix(fp, gp);
                sem = fnv_mix(sem, mh ^ gp.wrapping_shl(1));
            }
            let ns = t0.elapsed().as_nanos();
            println!(
                "{{\"mode\":\"{mode}\",\"workers\":{},\"games\":{},\"plies\":{plies},\"errors\":{},\"diag_count\":{},\"fingerprint\":{fp},\"semantic_digest\":{sem},\"ns\":{ns}}}",
                if !parallel { 1 } else { workers },
                recs.len(),
                rep.error_records,
                rep.diagnostics.len()
            );
        }
        "passthrough" => {
            let (part, rep) = scan_partition(&data, &opts);
            let t_w = Instant::now();
            let out = PassthroughWriter::reconstruct_partition(&data, &part);
            let ns = t_w.elapsed().as_nanos();
            assert_eq!(out, data);
            println!(
                "{{\"mode\":\"passthrough\",\"games\":{},\"bytes\":{},\"errors\":{},\"diag_count\":{},\"ns\":{ns}}}",
                part.records.len(),
                out.len(),
                rep.error_records,
                rep.diagnostics.len()
            );
        }
        "canonical" => {
            let db =
                PgnDatabase::from_bytes_with_config(data.as_slice(), DriverIngestConfig::compact())
                    .expect("ingest");
            let snap = db.snapshot();
            let t_w = Instant::now();
            let out = db
                .export_canonical_for_snapshot(snap, CanonicalWriterConfig::default())
                .expect("canonical");
            let ns = t_w.elapsed().as_nanos();
            println!(
                "{{\"mode\":\"canonical\",\"games\":{},\"bytes\":{},\"errors\":0,\"ns\":{ns}}}",
                db.len(),
                out.len()
            );
        }
        "gzip" => {
            let mut enc = GzEncoder::new(Vec::new(), Compression::fast());
            enc.write_all(&data).expect("gzip encode");
            let gz_bytes = enc.finish().expect("gzip finish");
            let t_d = Instant::now();
            let (part, rep) = scan_gzip_stream_with_limits(
                gz_bytes.as_slice(),
                &opts,
                CompressionLimits::default(),
            );
            let ns = t_d.elapsed().as_nanos();
            assert!(rep.decoder_verified);
            println!(
                "{{\"mode\":\"gzip\",\"games\":{},\"compressed_bytes\":{},\"decoded_bytes\":{},\"errors\":{},\"ns\":{ns}}}",
                part.records.len(),
                gz_bytes.len(),
                part.total_bytes,
                rep.error_records
            );
        }
        "zstd" => {
            let zst_bytes = ruzstd::encoding::compress_to_vec(
                data.as_slice(),
                ruzstd::encoding::CompressionLevel::Fastest,
            );
            let t_d = Instant::now();
            let (part, rep) = scan_zstd_stream_with_limits(
                zst_bytes.as_slice(),
                &opts,
                CompressionLimits::default(),
            );
            let ns = t_d.elapsed().as_nanos();
            assert!(rep.decoder_verified);
            println!(
                "{{\"mode\":\"zstd\",\"games\":{},\"compressed_bytes\":{},\"decoded_bytes\":{},\"errors\":{},\"ns\":{ns}}}",
                part.records.len(),
                zst_bytes.len(),
                part.total_bytes,
                rep.error_records
            );
        }
        "durable-commit" => {
            let tmp_dir: PathBuf =
                std::env::temp_dir().join(format!("pgnvault-bench-dur-{}", std::process::id()));
            let _ = fs::remove_dir_all(&tmp_dir);
            fs::create_dir_all(&tmp_dir).expect("mkdir");
            let pgn_copy = tmp_dir.join("bench.pgn");
            fs::write(&pgn_copy, &data).expect("write copy");
            let db = PgnDatabase::open_path(&pgn_copy, DriverIngestConfig::compact())
                .expect("open_path");
            let snap0 = db.snapshot();
            let g = Game {
                header: Header {
                    id: GameId(0),
                    white: Entity {
                        id: None,
                        name: Some("BenchWhite".into()),
                    },
                    black: Entity {
                        id: None,
                        name: Some("BenchBlack".into()),
                    },
                    event: Entity {
                        id: None,
                        name: Some("DurableBench".into()),
                    },
                    site: Entity::default(),
                    date: PartialDate {
                        year: 2026,
                        month: Some(12),
                        day: Some(20),
                    },
                    white_elo: Fact::Missing,
                    black_elo: Fact::Missing,
                    result: Fact::Value(Score::Unfinished),
                    eco: None,
                    round: None,
                    tags: Default::default(),
                    mainline_plies: 0,
                },
                start: Start::Standard,
                line: Line::default(),
            };
            let t_c = Instant::now();
            let receipt = db
                .commit_batch(snap0, vec![Mutation::Insert(g)], &Cancel::default())
                .expect("commit_batch");
            let commit_ns = t_c.elapsed().as_nanos();
            let t_r = Instant::now();
            let reopened =
                PgnDatabase::open_path(&pgn_copy, DriverIngestConfig::compact()).expect("reopen");
            let reopen_ns = t_r.elapsed().as_nanos();
            assert_eq!(reopened.snapshot(), receipt.snapshot);
            let ws_bytes = dir_size_bytes(&pgnvault_driver::default_workspace_dir(&pgn_copy));
            let _ = fs::remove_dir_all(&tmp_dir);
            println!(
                "{{\"mode\":\"durable-commit\",\"games\":{},\"source_bytes\":{},\"workspace_bytes\":{ws_bytes},\"commit_ns\":{commit_ns},\"reopen_ns\":{reopen_ns},\"errors\":0,\"ns\":{commit_ns}}}",
                reopened.len(),
                data.len()
            );
        }
        other => {
            eprintln!("unknown mode: {other}");
            std::process::exit(2);
        }
    }
}
