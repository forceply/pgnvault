//! Native parallel execution engine (`N10`, profile `P8`).
//!
//! Guarantees byte-identical ordered output, `RecordId`s, spans, stats, replay results,
//! diagnostics, and `CoverageReport` across `1`, `4`, and `max` workers in both
//! `OneShot` and `Preindexed` modes with `#![forbid(unsafe_code)]`.

use std::thread;

use crate::policy::{CoverageReport, ParseMode};
use crate::replay::{ReplayConfig, ReplayedRecord, replay_record};
use crate::scan::{ParseOptions, PartitionSummary, scan_partition};
use crate::stats::{StatsCounters, count_record_stats};

/// Parallel scheduling mode (`N10`).
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub enum ParallelMode {
    OneShot,
    Preindexed,
}

#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub struct ParallelConfig {
    pub mode: ParallelMode,
    pub workers: usize,
}

impl Default for ParallelConfig {
    fn default() -> Self {
        Self {
            mode: ParallelMode::OneShot,
            workers: 1,
        }
    }
}

/// Compute seven-counter statistics in parallel across `config.workers` threads (`N10`, `P8`).
///
/// Produces bit-identical [`StatsCounters`] and [`CoverageReport`] regardless of worker count.
pub fn parallel_stats(
    input: &[u8],
    config: ParallelConfig,
    options: &ParseOptions,
    preindexed: Option<&PartitionSummary>,
) -> (StatsCounters, CoverageReport) {
    if config.workers <= 1 && (config.mode == ParallelMode::OneShot || preindexed.is_none()) {
        return crate::stats::compute_stats(input, options);
    }
    let owned_partition;
    let (partition, mut report) = match (config.mode, preindexed) {
        (ParallelMode::Preindexed, Some(p)) => {
            let r = CoverageReport {
                consumed_bytes: p.total_bytes,
                committed_records: p.records.len() as u64,
                decoder_verified: true,
                ..Default::default()
            };
            (p, r)
        }
        _ => {
            let (p, r) = scan_partition(input, options);
            owned_partition = p;
            (&owned_partition, r)
        }
    };

    let workers = config.workers.max(1);
    let n = partition.records.len();
    if n == 0 {
        return (StatsCounters::default(), report);
    }

    let chunk_size = n.div_ceil(workers);
    let mut chunk_results: Vec<(StatsCounters, Vec<crate::policy::Diagnostic>, u64)> =
        Vec::with_capacity(workers);

    thread::scope(|s| {
        let mut handles = Vec::new();
        for chunk in partition.records.chunks(chunk_size) {
            handles.push(s.spawn(move || {
                let mut local_stats = StatsCounters::default();
                let mut local_diags = Vec::new();
                let mut local_errors = 0u64;
                for rec in chunk {
                    let slice =
                        &input[rec.trimmed_range.start as usize..rec.trimmed_range.end as usize];
                    if count_record_stats(
                        slice,
                        rec.trimmed_range.start,
                        Some(rec.id),
                        rec.status,
                        options,
                        &mut local_stats,
                        &mut local_diags,
                    )
                    .is_err()
                    {
                        local_errors += 1;
                    }
                }
                (local_stats, local_diags, local_errors)
            }));
        }
        for h in handles {
            chunk_results.push(h.join().expect("parallel stats worker panicked"));
        }
    });

    // Deterministic ordered merge by RecordId
    let mut total = StatsCounters::default();
    for (st, diags, errs) in chunk_results {
        total.add_assign(st);
        report.diagnostics.extend(diags);
        report.error_records += errs;
    }

    (total, report)
}

/// Replay all records in parallel across `config.workers` threads, merging in exact `RecordId` order (`N10`, `P8`).
pub fn parallel_replay(
    input: &[u8],
    config: ParallelConfig,
    replay_cfg: &ReplayConfig,
    preindexed: Option<&PartitionSummary>,
) -> (Vec<ReplayedRecord>, CoverageReport) {
    let owned_partition;
    let (partition, mut report) = match (config.mode, preindexed) {
        (ParallelMode::Preindexed, Some(p)) => {
            let r = CoverageReport {
                consumed_bytes: p.total_bytes,
                committed_records: p.records.len() as u64,
                decoder_verified: true,
                ..Default::default()
            };
            (p, r)
        }
        _ => {
            let (p, r) = scan_partition(input, &replay_cfg.parse_options);
            owned_partition = p;
            (&owned_partition, r)
        }
    };

    let workers = config.workers.max(1);
    let n = partition.records.len();
    if n == 0 {
        return (Vec::new(), report);
    }

    let chunk_size = n.div_ceil(workers);
    let mut chunk_outputs: Vec<Vec<Result<ReplayedRecord, Vec<crate::policy::Diagnostic>>>> =
        Vec::with_capacity(workers);

    thread::scope(|s| {
        let mut handles = Vec::new();
        for chunk in partition.records.chunks(chunk_size) {
            handles.push(s.spawn(move || {
                let mut out = Vec::with_capacity(chunk.len());
                for rec in chunk {
                    let slice =
                        &input[rec.trimmed_range.start as usize..rec.trimmed_range.end as usize];
                    out.push(replay_record(
                        slice,
                        rec.trimmed_range.start,
                        rec.id,
                        rec.status,
                        replay_cfg,
                    ));
                }
                out
            }));
        }
        for h in handles {
            chunk_outputs.push(h.join().expect("parallel replay worker panicked"));
        }
    });

    // Deterministic ordered merge preserving strict halt semantics
    let mut merged = Vec::with_capacity(n);
    for chunk in chunk_outputs {
        for item in chunk {
            match item {
                Ok(rec) => {
                    report.diagnostics.extend(rec.diagnostics.iter().cloned());
                    merged.push(rec);
                }
                Err(diags) => {
                    report.diagnostics.extend(diags);
                    report.error_records += 1;
                    if replay_cfg.parse_options.parse_mode == ParseMode::Strict {
                        return (merged, report);
                    }
                }
            }
        }
    }

    (merged, report)
}
