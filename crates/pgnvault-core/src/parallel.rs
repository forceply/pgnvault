//! Native parallel execution engine (`N10`, profile `P8`).
//!
//! Guarantees byte-identical ordered output, `RecordId`s, spans, stats, replay results,
//! diagnostics, and `CoverageReport` across `1`, `4`, and `max` workers in both
//! `OneShot` and `Preindexed` modes with `#![forbid(unsafe_code)]`.

use std::thread;

use crate::policy::{CoverageReport, ParseMode, RecordId};
use crate::replay::{ReplayConfig, ReplayedRecord, replay_record};
use crate::scan::{ParseOptions, PartitionSummary, scan_partition};
use crate::stats::{StatsCounters, compute_stats_checked, count_record_stats};

/// Find `workers - 1` speculative game-boundary byte offsets in `O(workers)` time without
/// scanning the entire input, snapping each split point forward to a top-level `\n\n[`
/// (blank-line + tag start) or `\n[Event ` boundary.
///
/// Callers MUST verify that every worker ends cleanly outside any open record, comment,
/// variation, or error; if any boundary check fails, callers fall back to `scan_partition`.
pub fn find_speculative_game_splits(input: &[u8], workers: usize) -> Option<Vec<usize>> {
    let len = input.len();
    if workers <= 1 || len < 64 * 1024 {
        return None;
    }

    let mut splits = Vec::with_capacity(workers + 1);
    splits.push(0usize);

    for k in 1..workers {
        let target = (len * k) / workers;
        let min_pos = splits.last().copied().unwrap() + 1;
        let mut p = target.max(min_pos);
        let mut found = None;

        while p < len {
            let Some(rel) = input[p..].iter().position(|&b| b == b'[') else {
                break;
            };
            p += rel;
            let blank_line_before = p >= 2
                && input[p - 1] == b'\n'
                && (input[p - 2] == b'\n'
                    || (p >= 4 && input[p - 2] == b'\r' && input[p - 3] == b'\n'));
            let event_tag_after_nl =
                p >= 1 && input[p - 1] == b'\n' && input[p..].starts_with(b"[Event ");
            if blank_line_before || event_tag_after_nl {
                found = Some(p);
                break;
            }
            p += 1;
        }

        if let Some(split_pos) = found
            && split_pos > *splits.last().unwrap()
            && split_pos < len
        {
            splits.push(split_pos);
        }
    }

    splits.push(len);
    if splits.len() < 3 { None } else { Some(splits) }
}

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

    // Zero-pre-scan verified speculative parallel path for OneShot multi-worker stats:
    // eliminates the serial P0 partition bottleneck while guaranteeing 100% bit-identity.
    if config.mode == ParallelMode::OneShot
        && config.workers > 1
        && options.cancel.is_none()
        && let Some(splits) = find_speculative_game_splits(input, config.workers)
    {
        let num_chunks = splits.len() - 1;
        let mut chunk_results: Vec<(StatsCounters, CoverageReport, bool)> =
            Vec::with_capacity(num_chunks);
        thread::scope(|s| {
            let mut handles = Vec::with_capacity(num_chunks);
            for w in splits.windows(2) {
                let slice = &input[w[0]..w[1]];
                handles.push(s.spawn(move || compute_stats_checked(slice, options)));
            }
            for h in handles {
                chunk_results.push(h.join().expect("parallel stats worker panicked"));
            }
        });

        let all_clean = chunk_results.iter().all(|(_, _, clean)| *clean);
        if all_clean {
            let mut total = StatsCounters::default();
            let mut report = CoverageReport {
                consumed_bytes: input.len() as u64,
                decoder_verified: true,
                ..Default::default()
            };
            for (st, rep, _) in chunk_results {
                total.add_assign(st);
                report.committed_records += rep.committed_records;
            }
            return (total, report);
        }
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
    // Zero-pre-scan verified speculative parallel path for OneShot multi-worker replay:
    // partitions and replays each chunk in parallel on the same worker, keeping slices hot in cache.
    if config.mode == ParallelMode::OneShot
        && config.workers > 1
        && replay_cfg.parse_options.cancel.is_none()
        && let Some(splits) = find_speculative_game_splits(input, config.workers)
    {
        let num_chunks = splits.len() - 1;
        type ChunkReplayOut = (
            bool,
            CoverageReport,
            Vec<Result<ReplayedRecord, Vec<crate::policy::Diagnostic>>>,
        );
        let mut chunk_outputs: Vec<ChunkReplayOut> = Vec::with_capacity(num_chunks);
        thread::scope(|s| {
            let mut handles = Vec::with_capacity(num_chunks);
            for w in splits.windows(2) {
                let start_off = w[0];
                let slice = &input[w[0]..w[1]];
                handles.push(s.spawn(move || {
                    let (part, prep) = scan_partition(slice, &replay_cfg.parse_options);
                    let part_clean = prep.diagnostics.is_empty()
                        && prep.error_records == 0
                        && prep.incomplete_records == 0
                        && prep.decoder_verified
                        && !prep.cancelled
                        && !prep.observer_stopped;
                    if !part_clean {
                        return (false, prep, Vec::new());
                    }
                    let mut out = Vec::with_capacity(part.records.len());
                    for rec in &part.records {
                        let rslice = &slice
                            [rec.trimmed_range.start as usize..rec.trimmed_range.end as usize];
                        out.push(replay_record(
                            rslice,
                            start_off as u64 + rec.trimmed_range.start,
                            rec.id,
                            rec.status,
                            replay_cfg,
                        ));
                    }
                    (true, prep, out)
                }));
            }
            for h in handles {
                chunk_outputs.push(h.join().expect("parallel replay worker panicked"));
            }
        });

        if chunk_outputs.iter().all(|(clean, _, _)| *clean) {
            let total_recs: usize = chunk_outputs.iter().map(|(_, _, v)| v.len()).sum();
            let mut merged = Vec::with_capacity(total_recs);
            let mut report = CoverageReport {
                consumed_bytes: input.len() as u64,
                decoder_verified: true,
                ..Default::default()
            };
            let mut next_id = 0u64;
            for (_, prep, chunk) in chunk_outputs {
                report.committed_records += prep.committed_records;
                for item in chunk {
                    let global_id = RecordId(next_id);
                    next_id += 1;
                    match item {
                        Ok(mut rec) => {
                            rec.id = global_id;
                            for d in &mut rec.diagnostics {
                                if d.record_id.is_some() {
                                    d.record_id = Some(global_id);
                                }
                            }
                            report.diagnostics.extend(rec.diagnostics.iter().cloned());
                            merged.push(rec);
                        }
                        Err(mut diags) => {
                            for d in &mut diags {
                                if d.record_id.is_some() {
                                    d.record_id = Some(global_id);
                                }
                            }
                            report.diagnostics.extend(diags);
                            report.error_records += 1;
                            if replay_cfg.parse_options.parse_mode == ParseMode::Strict {
                                return (merged, report);
                            }
                        }
                    }
                }
            }
            return (merged, report);
        }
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
