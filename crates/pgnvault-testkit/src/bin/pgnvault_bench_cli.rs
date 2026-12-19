//! Benchmark CLI for paired `pgnvault-core` vs competitor evaluation.
//!
//! Usage:
//!   pgnvault_bench_cli <corpus.pgn> <mode>
//!
//! Modes:
//!   skip            - P0 structural boundary scan (1w)
//!   stats           - P2 fused zero-alloc 7-counter stats (1w)
//!   stats-par       - P8 parallel 7-counter stats (w=max)
//!   lexical         - P3 zero-alloc normalized mainline lexical visitor (1w)
//!   legal           - P4 zero-alloc streaming strict-SAN legal replay visitor (1w)
//!   legal-par       - P8 parallel streaming strict-SAN legal replay (w=max)
//!   replay-full     - P4/P5 full owning replay_pgn with Board96 snapshots (1w)
//!   replay-full-par - P8 parallel full owning replay with Board96 snapshots (w=max)

#![forbid(unsafe_code)]

use std::fs;
use std::ops::ControlFlow;
use std::thread;
use std::time::Instant;

use gigachess::{Board, Variant};
use pgnvault_core::lex::{BorrowedLexEvent, visit_record_normalized};
use pgnvault_core::parallel::{ParallelConfig, ParallelMode, parallel_replay, parallel_stats};
use pgnvault_core::policy::{RecordId, SuffixPolicy, VariantMode};
use pgnvault_core::replay::{ReplayConfig, replay_pgn};
use pgnvault_core::san::resolve_san_strict_and_play;
use pgnvault_core::scan::{ParseOptions, scan_partition, scan_partition_with_observer};
use pgnvault_core::stats::compute_stats;

const FNV_OFFSET: u64 = 14_695_981_039_346_656_037;
const FNV_PRIME: u64 = 1_099_511_628_211;

fn replay_record_streaming_mainline(
    slice: &[u8],
    base_offset: u64,
    record_id: RecordId,
    opts: &ParseOptions,
    legal: bool,
) -> (u64, u64) {
    let mut diags = Vec::new();
    let mut rav_depth = 0usize;
    let mut game_plies = 0u64;
    let mut errors = 0u64;
    let mut board = Board::startpos();
    let mut initialized = false;
    let mut fen_tag: Option<String> = None;

    let res = visit_record_normalized(
        slice,
        base_offset,
        Some(record_id),
        opts,
        &mut diags,
        |ev, _| -> Result<(), ()> {
            match ev {
                BorrowedLexEvent::Tag { name, value, .. } => {
                    if legal && name == "FEN" {
                        fen_tag = Some(value.into_owned());
                    }
                }
                BorrowedLexEvent::RavStart { .. } => {
                    rav_depth += 1;
                }
                BorrowedLexEvent::RavEnd { .. } => {
                    rav_depth = rav_depth.saturating_sub(1);
                }
                BorrowedLexEvent::San { text, .. } => {
                    if rav_depth == 0 {
                        if legal {
                            if !initialized {
                                if let Some(ref fen) = fen_tag {
                                    match gigachess::fen::parse_fen_with_variant(
                                        fen,
                                        Variant::Standard,
                                    ) {
                                        Ok(b) => board = b,
                                        Err(_) => {
                                            errors += 1;
                                            return Err(());
                                        }
                                    }
                                }
                                initialized = true;
                            }
                            if resolve_san_strict_and_play(
                                &mut board,
                                &text,
                                SuffixPolicy::ValidatePresent,
                            )
                            .is_err()
                            {
                                errors += 1;
                                return Err(());
                            }
                        }
                        game_plies += 1;
                    }
                }
                BorrowedLexEvent::Nag { .. }
                | BorrowedLexEvent::Comment { .. }
                | BorrowedLexEvent::Result { .. } => {}
            }
            Ok(())
        },
    );

    if res.is_err() && errors == 0 {
        errors += 1;
    }
    (game_plies, errors)
}

fn main() {
    let mut args = std::env::args().skip(1);
    let path = args
        .next()
        .expect("usage: pgnvault_bench_cli <corpus.pgn> <mode>");
    let mode = args
        .next()
        .expect("usage: pgnvault_bench_cli <corpus.pgn> <mode>");

    let data = fs::read(&path).expect("failed to read corpus file");
    let opts = ParseOptions::default();
    let workers = thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(4);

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
        "lexical" | "legal" => {
            let legal = mode == "legal";
            let mut games = 0u64;
            let mut plies = 0u64;
            let mut errors = 0u64;
            let mut fp = FNV_OFFSET;
            let (_trailing, rep) = scan_partition_with_observer(&data, &opts, |rec| {
                let slice = &data[rec.trimmed_range.start as usize..rec.trimmed_range.end as usize];
                let (gp, ge) = replay_record_streaming_mainline(
                    slice,
                    rec.trimmed_range.start,
                    rec.id,
                    &opts,
                    legal,
                );
                games += 1;
                plies += gp;
                errors += ge;
                fp = (fp ^ gp).wrapping_mul(FNV_PRIME);
                ControlFlow::Continue(())
            });
            errors += rep.error_records;
            let ns = t0.elapsed().as_nanos();
            println!(
                "{{\"mode\":\"{mode}\",\"games\":{games},\"plies\":{plies},\"errors\":{errors},\"fingerprint\":{fp},\"ns\":{ns}}}"
            );
        }
        "legal-par" => {
            let (part, rep) = scan_partition(&data, &opts);
            let n = part.records.len();
            let chunk_size = n.div_ceil(workers).max(1);
            let data_ref = data.as_slice();
            let opts_ref = &opts;
            let mut chunk_outputs: Vec<Vec<(u64, u64)>> = Vec::with_capacity(workers);
            thread::scope(|s| {
                let mut handles = Vec::new();
                for chunk in part.records.chunks(chunk_size) {
                    handles.push(s.spawn(move || {
                        let mut out = Vec::with_capacity(chunk.len());
                        for rec in chunk {
                            let slice = &data_ref
                                [rec.trimmed_range.start as usize..rec.trimmed_range.end as usize];
                            out.push(replay_record_streaming_mainline(
                                slice,
                                rec.trimmed_range.start,
                                rec.id,
                                opts_ref,
                                true,
                            ));
                        }
                        out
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
            for chunk in chunk_outputs {
                for (gp, ge) in chunk {
                    games += 1;
                    plies += gp;
                    errors += ge;
                    fp = (fp ^ gp).wrapping_mul(FNV_PRIME);
                }
            }
            let ns = t0.elapsed().as_nanos();
            println!(
                "{{\"mode\":\"legal-par\",\"workers\":{workers},\"games\":{games},\"plies\":{plies},\"errors\":{errors},\"fingerprint\":{fp},\"ns\":{ns}}}"
            );
        }
        "replay-full" | "replay-full-par" => {
            let replay_cfg = ReplayConfig {
                variant_mode: VariantMode::AutoFromTag,
                parse_options: opts,
                ..ReplayConfig::default()
            };
            let (recs, rep) = if mode == "replay-full" {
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
                let gp = r.mainline.len() as u64;
                plies += gp;
                fp = (fp ^ gp).wrapping_mul(FNV_PRIME);
            }
            let ns = t0.elapsed().as_nanos();
            println!(
                "{{\"mode\":\"{mode}\",\"workers\":{},\"games\":{},\"plies\":{plies},\"errors\":{},\"fingerprint\":{fp},\"ns\":{ns}}}",
                if mode == "replay-full" { 1 } else { workers },
                recs.len(),
                rep.error_records
            );
        }
        other => {
            eprintln!("unknown mode: {other}");
            std::process::exit(2);
        }
    }
}
