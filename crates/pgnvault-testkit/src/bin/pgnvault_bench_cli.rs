//! Benchmark CLI for paired `pgnvault-core` / `pgnvault-driver` vs competitor evaluation.
//!
//! Usage:
//!   `pgnvault_bench_cli <corpus.pgn> <mode> [resident|file]`
//!
//! Optional env:
//!   `PGNVAULT_WORKERS=<N>` (override worker count for parallel modes)

#![forbid(unsafe_code)]

use std::fs::{self, File};
use std::io::Write;
use std::ops::ControlFlow;
use std::path::PathBuf;
use std::thread;
use std::time::Instant;

use chessdb::GameId;
use chessdb::metadata::{Fact, PartialDate, Score};
use chessdb::record::{Cancel, Entity, Game, Header, Line, Start};
use chessdb::write::{DurableBatchWriter, Mutation};
use flate2::Compression;
use flate2::write::GzEncoder;
use gigachess::{Board, Variant};
use pgnvault_core::lex::CommentStyle;
use pgnvault_core::parallel::{
    ParallelConfig, ParallelMode, find_speculative_game_splits, parallel_replay, parallel_stats,
};
use pgnvault_core::policy::{RecordId, RecordStatus, SuffixPolicy, VariantMode};
use pgnvault_core::replay::{ReplayConfig, replay_pgn};
use pgnvault_core::san::resolve_san_strict_and_play_fast_bytes;
use pgnvault_core::scan::{ParseOptions, scan_partition, scan_partition_with_observer};
use pgnvault_core::source::{scan_gzip_stream, scan_zstd_stream};
use pgnvault_core::stats::{StatsCounters, compute_stats};
use pgnvault_core::stream_visit::{
    PgnVisitor, visit_pgn_bytes, visit_pgn_bytes_checked, visit_pgn_reader,
};
use pgnvault_core::writer::{CanonicalWriterConfig, PassthroughWriter};
use pgnvault_driver::{DriverIngestConfig, PgnDatabase};

const FNV_OFFSET: u64 = 14_695_981_039_346_656_037;
const FNV_PRIME: u64 = 1_099_511_628_211;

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
    fn nag(&mut self, _code: u8) -> ControlFlow<()> {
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
        self.fp = (self.fp ^ self.game_plies).wrapping_mul(FNV_PRIME);
        ControlFlow::Continue(())
    }
}

struct LegalVisitor {
    games: u64,
    plies: u64,
    errors: u64,
    fp: u64,
    game_plies: u64,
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
            game_plies: 0,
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
        if resolve_san_strict_and_play_fast_bytes(
            &mut self.board,
            san,
            SuffixPolicy::ValidatePresent,
        )
        .is_ok()
        {
            self.game_plies += 1;
        } else {
            self.errors += 1;
            self.failed_game = true;
        }
        ControlFlow::Continue(())
    }
    #[inline(always)]
    fn end_game(&mut self, _id: RecordId, _status: RecordStatus) -> ControlFlow<()> {
        self.games += 1;
        self.plies += self.game_plies;
        self.fp = (self.fp ^ self.game_plies).wrapping_mul(FNV_PRIME);
        ControlFlow::Continue(())
    }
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

    if io_mode == "file" {
        let f = File::open(&path).expect("failed to open corpus file");
        let t0 = Instant::now();
        match mode.as_str() {
            "skip" => {
                let mut v = SkipVisitor { games: 0 };
                let rep = visit_pgn_reader(f, &opts, &mut v).expect("read failed");
                let ns = t0.elapsed().as_nanos();
                println!(
                    "{{\"mode\":\"skip\",\"io\":\"file\",\"games\":{},\"errors\":{},\"ns\":{ns}}}",
                    v.games, rep.error_records
                );
            }
            "stats" => {
                let mut v = StatsVisitor {
                    counters: StatsCounters::default(),
                };
                let rep = visit_pgn_reader(f, &opts, &mut v).expect("read failed");
                let st = v.counters;
                let ns = t0.elapsed().as_nanos();
                println!(
                    "{{\"mode\":\"stats\",\"io\":\"file\",\"games\":{},\"tags\":{},\"san\":{},\"nags\":{},\"comments\":{},\"variations\":{},\"results\":{},\"errors\":{},\"ns\":{ns}}}",
                    st.records,
                    st.tags,
                    st.san,
                    st.nags,
                    st.comments,
                    st.variations,
                    st.results,
                    rep.error_records
                );
            }
            "lexical" => {
                let mut v = LexicalVisitor {
                    games: 0,
                    plies: 0,
                    game_plies: 0,
                    fp: FNV_OFFSET,
                };
                let rep = visit_pgn_reader(f, &opts, &mut v).expect("read failed");
                let ns = t0.elapsed().as_nanos();
                println!(
                    "{{\"mode\":\"lexical\",\"io\":\"file\",\"games\":{},\"plies\":{},\"errors\":{},\"fingerprint\":{},\"ns\":{ns}}}",
                    v.games, v.plies, rep.error_records, v.fp
                );
            }
            "legal" => {
                let mut v = LegalVisitor::new();
                let rep = visit_pgn_reader(f, &opts, &mut v).expect("read failed");
                let ns = t0.elapsed().as_nanos();
                println!(
                    "{{\"mode\":\"legal\",\"io\":\"file\",\"games\":{},\"plies\":{},\"errors\":{},\"fingerprint\":{},\"ns\":{ns}}}",
                    v.games,
                    v.plies,
                    v.errors + rep.error_records,
                    v.fp
                );
            }
            other => {
                eprintln!("file io_mode does not support mode: {other}");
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
            let (_trailing, rep) = scan_partition_with_observer(&data, &opts, |_| {
                games += 1;
                ControlFlow::Continue(())
            });
            let ns = t0.elapsed().as_nanos();
            println!(
                "{{\"mode\":\"skip\",\"games\":{games},\"errors\":{},\"ns\":{ns}}}",
                rep.error_records
            );
        }
        "stats" => {
            let (st, rep) = compute_stats(&data, &opts);
            let ns = t0.elapsed().as_nanos();
            println!(
                "{{\"mode\":\"stats\",\"games\":{},\"tags\":{},\"san\":{},\"nags\":{},\"comments\":{},\"variations\":{},\"results\":{},\"errors\":{},\"ns\":{ns}}}",
                st.records,
                st.tags,
                st.san,
                st.nags,
                st.comments,
                st.variations,
                st.results,
                rep.error_records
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
                "{{\"mode\":\"stats-par\",\"workers\":{workers},\"games\":{},\"tags\":{},\"san\":{},\"nags\":{},\"comments\":{},\"variations\":{},\"results\":{},\"errors\":{},\"ns\":{ns}}}",
                st.records,
                st.tags,
                st.san,
                st.nags,
                st.comments,
                st.variations,
                st.results,
                rep.error_records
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
                "{{\"mode\":\"lexical\",\"games\":{},\"plies\":{},\"errors\":{},\"fingerprint\":{},\"ns\":{ns}}}",
                v.games, v.plies, rep.error_records, v.fp
            );
        }
        "legal" => {
            let mut v = LegalVisitor::new();
            let rep = visit_pgn_bytes(&data, &opts, &mut v);
            let ns = t0.elapsed().as_nanos();
            println!(
                "{{\"mode\":\"legal\",\"games\":{},\"plies\":{},\"errors\":{},\"fingerprint\":{},\"ns\":{ns}}}",
                v.games,
                v.plies,
                v.errors + rep.error_records,
                v.fp
            );
        }
        "legal-par" => {
            struct ChunkLegal {
                inner: LegalVisitor,
                per_game: Vec<u64>,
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
                    self.per_game.push(self.inner.game_plies);
                    self.inner.end_game(id, status)
                }
            }

            let data_ref = data.as_slice();
            let opts_ref = &opts;

            let mut spec_done = None;
            if let Some(splits) = find_speculative_game_splits(data_ref, workers) {
                let num_chunks = splits.len() - 1;
                let mut chunk_outputs: Vec<(bool, u64, u64, u64, Vec<u64>)> =
                    Vec::with_capacity(num_chunks);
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
                    let mut fp = FNV_OFFSET;
                    for (_, g, p, e, per_game) in chunk_outputs {
                        games += g;
                        plies += p;
                        errors += e;
                        for gp in per_game {
                            fp = (fp ^ gp).wrapping_mul(FNV_PRIME);
                        }
                    }
                    spec_done = Some((games, plies, errors, fp));
                }
            }

            let (games, plies, errors, fp) = if let Some(res) = spec_done {
                res
            } else {
                let (part, rep) = scan_partition(&data, &opts);
                let n = part.records.len();
                let chunk_size = n.div_ceil(workers).max(1);
                let mut chunk_outputs: Vec<(u64, u64, u64, Vec<u64>)> = Vec::with_capacity(workers);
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
                let mut fp = FNV_OFFSET;
                for (g, p, e, per_game) in chunk_outputs {
                    games += g;
                    plies += p;
                    errors += e;
                    for gp in per_game {
                        fp = (fp ^ gp).wrapping_mul(FNV_PRIME);
                    }
                }
                (games, plies, errors, fp)
            };
            let ns = t0.elapsed().as_nanos();
            println!(
                "{{\"mode\":\"legal-par\",\"workers\":{workers},\"games\":{games},\"plies\":{plies},\"errors\":{errors},\"fingerprint\":{fp},\"ns\":{ns}}}"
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
            for r in &recs {
                let gp = (r.moves2_mainline.len() / 2) as u64;
                plies += gp;
                fp = (fp ^ gp).wrapping_mul(FNV_PRIME);
            }
            let ns = t0.elapsed().as_nanos();
            println!(
                "{{\"mode\":\"{mode}\",\"workers\":{},\"games\":{},\"plies\":{plies},\"errors\":{},\"fingerprint\":{fp},\"ns\":{ns}}}",
                if !parallel { 1 } else { workers },
                recs.len(),
                rep.error_records
            );
        }
        "passthrough" => {
            let (part, rep) = scan_partition(&data, &opts);
            let t_w = Instant::now();
            let out = PassthroughWriter::reconstruct_partition(&data, &part);
            let ns = t_w.elapsed().as_nanos();
            assert_eq!(out, data);
            println!(
                "{{\"mode\":\"passthrough\",\"games\":{},\"bytes\":{},\"errors\":{},\"ns\":{ns}}}",
                part.records.len(),
                out.len(),
                rep.error_records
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
            let (part, rep) = scan_gzip_stream(gz_bytes.as_slice(), &opts);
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
            let (part, rep) = scan_zstd_stream(zst_bytes.as_slice(), &opts);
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
            let ws_bytes: u64 = fs::read_dir(pgnvault_driver::default_workspace_dir(&pgn_copy))
                .map(|rd| {
                    rd.flatten()
                        .filter_map(|e| e.metadata().ok().map(|m| m.len()))
                        .sum()
                })
                .unwrap_or(0);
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
