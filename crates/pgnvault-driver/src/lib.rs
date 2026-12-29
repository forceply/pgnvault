//! ForcePly-native direct PGN `ChessDB` driver (`N11`, profiles `Q0`–`Q4`).
//!
//! Implements `chessdb =0.5.0` read, query, annotation, opening-explorer,
//! prepared-opening-explorer, lossless snapshot export, and file-backed atomic
//! durable/idempotent batch writer contracts directly over `pgnvault-core` and
//! `chessdb-exec =0.5.0` with `#![forbid(unsafe_code)]` and zero `cbvault` dependency.

#![forbid(unsafe_code)]

pub mod disk_index;
pub mod interchange;
pub mod record_map;
mod serializer;
pub mod storage;

use std::collections::{BTreeMap, HashMap, HashSet};
use std::io::{Read, Write};
use std::num::NonZeroUsize;
use std::path::Path;
use std::sync::{Arc, RwLock};

use chessdb::annotation::{Inventory, Predicate as AnnotationPredicate};
use chessdb::lifecycle::{RecordState, StateSelection};
use chessdb::metadata::{
    EcoScheme, Fact, Field, MetadataView, NumberField, PlayerSide, RatingKind, TextField,
};
use chessdb::profile::{Profile, SupportedProfile};
use chessdb::query::{
    BoardAtom, Cancellation, Eligibility, ExactPosition, ExplorerRow, MoveLabels, OpeningRows,
    OpeningStatistics, Page, PageRequest, Projection, Query, QueryError, QueryPages,
    QueryWitnesses, Snapshot, Sort, Truth, VariationScope, Witness,
};
use chessdb::read::{
    Consistency, Database, DriverDescriptor, IdentityLifetime, OpeningCount,
    OpeningPreparationLimits, OpeningRows as OpeningRowsTrait,
    OpeningStatistics as OpeningStatisticsTrait, PreparedOpeningExplorer, ReadRecord, RecordBrowse,
    RecordRead, SearchCount, Session, VisitError,
};
use chessdb::record::records::{PlayableRecord, RecordAttributes};
use chessdb::record::{Cancel, Error, Line};
use chessdb::write::{
    CommitReceipt, DurableBatchWriter, IdempotentBatchWriter, ImportReport, Mutation, MutationKey,
};
use chessdb::{
    BorrowedHeader, BorrowedMainline, BorrowedVariations, GameId, OccurrenceRef, VariationLine,
};
use chessdb_exec::query::{
    ExactPositionProbe, ExactProbeResult, ExplorerCollector, ExplorerOutput, MatchCount,
    PageCollector, PreparedOpeningRows, PreparedOpeningRowsBuilder, ReplayPlan, ReplayState,
};
use gigachess::{BOARD96_SIZE, Board, Move};
use pgnvault_core::parallel::find_speculative_game_splits;
use pgnvault_core::policy::{ByteSpan, RecordId};
use pgnvault_core::publisher::PublisherDialect;
use pgnvault_core::replay::ReplayConfig;
use pgnvault_core::scan::scan_partition;
use pgnvault_core::writer::{CanonicalWriter, CanonicalWriterConfig};

mod query_board;
use query_board::QueryBoard;

pub use chessdb;
pub use chessdb_exec;
pub use gigachess;
pub use pgnvault_core;
pub use record_map::{IndexedPgnRecord, PgnCoverage, PgnMainlineView};
pub use serializer::{
    format_game_canonical, format_playable_record_canonical, validate_writable_record,
};
pub use storage::{
    CommitFaultCallback, CommitFaultPoint, DEFAULT_MAX_READER_BYTES, DEFAULT_RECEIPT_RETENTION,
    WorkspaceConfig, default_workspace_dir,
};

use storage::{
    FileStorage, MANIFEST_FORMAT_VERSION, ManifestV1, PersistedReceipt,
    mutations_fingerprint_sha256, sha256_bytes,
};

pub(crate) const SUPPORTED_PROFILES_READONLY: &[SupportedProfile] = &[
    SupportedProfile::experimental(Profile::RecordBrowse),
    SupportedProfile::experimental(Profile::RecordRead),
    SupportedProfile::experimental(Profile::BorrowedHeader),
    SupportedProfile::experimental(Profile::BorrowedMainline),
    SupportedProfile::experimental(Profile::BorrowedVariations),
    SupportedProfile::experimental(Profile::QueryPages),
    SupportedProfile::experimental(Profile::QueryWitnesses),
    SupportedProfile::experimental(Profile::QueryCount),
    SupportedProfile::experimental(Profile::OpeningStatistics),
    SupportedProfile::experimental(Profile::OpeningRows),
    SupportedProfile::experimental(Profile::OpeningCount),
    SupportedProfile::experimental(Profile::PreparedOpeningExplorer),
];

const SUPPORTED_PROFILES_DURABLE: &[SupportedProfile] = &[
    SupportedProfile::experimental(Profile::RecordBrowse),
    SupportedProfile::experimental(Profile::RecordRead),
    SupportedProfile::experimental(Profile::BorrowedHeader),
    SupportedProfile::experimental(Profile::BorrowedMainline),
    SupportedProfile::experimental(Profile::BorrowedVariations),
    SupportedProfile::experimental(Profile::QueryPages),
    SupportedProfile::experimental(Profile::QueryWitnesses),
    SupportedProfile::experimental(Profile::QueryCount),
    SupportedProfile::experimental(Profile::OpeningStatistics),
    SupportedProfile::experimental(Profile::OpeningRows),
    SupportedProfile::experimental(Profile::OpeningCount),
    SupportedProfile::experimental(Profile::PreparedOpeningExplorer),
    SupportedProfile::experimental(Profile::DurableBatchWriter),
    SupportedProfile::experimental(Profile::IdempotentBatchWriter),
];

/// Compute a deterministic 16-byte FNV-1a-128 fingerprint for snapshot identity.
fn fingerprint_128(bytes: &[u8]) -> [u8; 16] {
    let mut hash: u128 = 0x6c62272e07bb0142_62b821756295c58d;
    const PRIME: u128 = 0x0000000001000000_000000000000013b;
    for &b in bytes {
        hash ^= u128::from(b);
        hash = hash.wrapping_mul(PRIME);
    }
    hash.to_le_bytes()
}

fn policy_snapshot(source: [u8; 16], cfg: &ReplayConfig, dialect: &PublisherDialect) -> [u8; 16] {
    let mut bytes = Vec::with_capacity(24);
    bytes.extend_from_slice(&source);
    bytes.extend_from_slice(
        &disk_index::replay_config_fingerprint_with_dialect(cfg, dialect).to_le_bytes(),
    );
    fingerprint_128(&bytes)
}

/// Capabilities advertised by [`PgnSession`] for `Q0`–`Q4` queries.
#[derive(Clone, Copy, Debug, Default)]
pub struct PgnCapabilities;

impl chessdb::query::Capabilities for PgnCapabilities {
    fn annotation_inventory(&self) -> Inventory {
        Inventory::NativeSource
    }

    fn annotation(&self, _predicate: &AnnotationPredicate) -> bool {
        true
    }

    fn field(&self, field: Field) -> bool {
        match field {
            Field::Text(tf) => matches!(
                tf,
                TextField::White
                    | TextField::Black
                    | TextField::Event
                    | TextField::Site
                    | TextField::Eco
                    | TextField::Round
                    | TextField::Annotator
                    | TextField::Source
            ),
            Field::Number(nf) => matches!(nf, NumberField::Year | NumberField::MainlinePlies),
            Field::Date | Field::Score | Field::EcoCode => true,
            Field::Rating(PlayerSide::White | PlayerSide::Black, rk) => rk == RatingKind::ELO,
            _ => false,
        }
    }

    fn eco_scheme(&self, _scheme: EcoScheme) -> bool {
        true
    }

    fn eligibility(&self, scope: Eligibility) -> bool {
        matches!(scope, Eligibility::Games | Eligibility::GamesAndAnalysis)
    }

    fn state(&self, state: StateSelection) -> bool {
        state == StateSelection::Active
    }

    fn sort(&self, _sort: Sort) -> bool {
        true
    }

    fn variation_scope(&self, scope: VariationScope) -> bool {
        matches!(
            scope,
            VariationScope::Mainline | VariationScope::AllVariations
        )
    }

    fn board_atom(&self, _atom: &BoardAtom) -> bool {
        true
    }

    fn record_atom(&self, atom: &chessdb::query::RecordAtom) -> bool {
        matches!(
            atom,
            chessdb::query::RecordAtom::Annotation(_)
                | chessdb::query::RecordAtom::Metadata(_)
                | chessdb::query::RecordAtom::Exists(_)
                | chessdb::query::RecordAtom::Terminal(_)
        )
    }

    fn projection(&self, projection: Projection) -> bool {
        matches!(
            projection,
            Projection::Ids | Projection::FirstWitnessPerClause | Projection::AllWitnesses
        )
    }
}

/// Snapshot-materialization policy for [`PgnDatabase`] ingest.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum SnapshotPolicy {
    /// Stores no per-ply `Board96` anchors; replays from `start_board` + `mainline_words`
    /// on demand for minimum ingest memory footprint.
    #[default]
    Compact,
    /// Stores a `Board96` checkpoint anchor every `every_plies` mainline plies (clamped to
    /// at least `1`) to accelerate mid-game seek/replay with bounded extra memory.
    Checkpointed { every_plies: u16 },
    /// Stores a `Board96` snapshot after every mainline ply for `O(1)` mid-game lookup.
    FullSnapshots,
}

/// Configuration for ingesting PGN bytes into a [`PgnDatabase`].
#[derive(Clone, Debug)]
pub struct DriverIngestConfig {
    pub replay: ReplayConfig,
    pub snapshot_policy: SnapshotPolicy,
}

impl Default for DriverIngestConfig {
    fn default() -> Self {
        Self {
            replay: ReplayConfig::compact(),
            snapshot_policy: SnapshotPolicy::Compact,
        }
    }
}

impl DriverIngestConfig {
    /// Compact ingest configuration (`ReplayConfig::compact()` + [`SnapshotPolicy::Compact`]).
    pub fn compact() -> Self {
        Self::default()
    }

    /// Checkpointed ingest configuration storing `Board96` anchors every `every_plies` plies.
    pub fn checkpointed(every_plies: u16) -> Self {
        Self {
            replay: ReplayConfig::default(),
            snapshot_policy: SnapshotPolicy::Checkpointed {
                every_plies: every_plies.max(1),
            },
        }
    }

    /// Full-snapshot ingest configuration materializing every mainline ply's `Board96`.
    pub fn full_snapshots() -> Self {
        Self {
            replay: ReplayConfig::default(),
            snapshot_policy: SnapshotPolicy::FullSnapshots,
        }
    }
}

/// Disposable, in-memory metadata and ECO lookup index built at snapshot load time.
/// Never mutates the source PGN bytes and never writes any disk sidecar file.
#[derive(Clone, Debug, Default)]
pub struct InMemoryMetadataIndex {
    pub white_exact: HashMap<String, Vec<u64>>,
    pub black_exact: HashMap<String, Vec<u64>>,
    pub event_exact: HashMap<String, Vec<u64>>,
    pub eco_exact: BTreeMap<String, Vec<u64>>,
    pub year: BTreeMap<u32, Vec<u64>>,
    pub white_elo: BTreeMap<u32, Vec<u64>>,
    pub black_elo: BTreeMap<u32, Vec<u64>>,
    /// True if any record has an undecodable or unsupported metadata fact (e.g., non-numeric
    /// rating or invalid result). When true, candidate pruning is bypassed so `chessdb-exec`
    /// propagates `QueryError::Undecodable` identically to full authoritative evaluation.
    pub has_undecodable_facts: bool,
}

impl InMemoryMetadataIndex {
    pub fn build(records: &[IndexedPgnRecord]) -> Self {
        Self::build_iter(records.iter())
    }

    pub(crate) fn build_active(records: &[Option<Arc<IndexedPgnRecord>>]) -> Self {
        Self::build_iter(records.iter().flatten().map(Arc::as_ref))
    }

    fn build_iter<'a>(iter: impl Iterator<Item = &'a IndexedPgnRecord>) -> Self {
        let mut white_exact: HashMap<String, Vec<u64>> = HashMap::new();
        let mut black_exact: HashMap<String, Vec<u64>> = HashMap::new();
        let mut event_exact: HashMap<String, Vec<u64>> = HashMap::new();
        let mut eco_exact: BTreeMap<String, Vec<u64>> = BTreeMap::new();
        let mut year: BTreeMap<u32, Vec<u64>> = BTreeMap::new();
        let mut white_elo: BTreeMap<u32, Vec<u64>> = BTreeMap::new();
        let mut black_elo: BTreeMap<u32, Vec<u64>> = BTreeMap::new();
        let mut has_undecodable_facts = false;

        let mut fold_buf = String::new();
        for rec in iter {
            let gid = rec.id.0;
            if let Fact::Value(w) = rec.text(TextField::White) {
                fold_buf.clear();
                chessdb::text::fold_into(w, &mut fold_buf);
                white_exact.entry(fold_buf.clone()).or_default().push(gid);
            }
            if let Fact::Value(b) = rec.text(TextField::Black) {
                fold_buf.clear();
                chessdb::text::fold_into(b, &mut fold_buf);
                black_exact.entry(fold_buf.clone()).or_default().push(gid);
            }
            if let Fact::Value(ev) = rec.text(TextField::Event) {
                fold_buf.clear();
                chessdb::text::fold_into(ev, &mut fold_buf);
                event_exact.entry(fold_buf.clone()).or_default().push(gid);
            }
            if let Fact::Value(eco) = rec.text(TextField::Eco) {
                fold_buf.clear();
                chessdb::text::fold_into(eco, &mut fold_buf);
                eco_exact.entry(fold_buf.clone()).or_default().push(gid);
            }
            if let Fact::Value(y) = rec.number(NumberField::Year) {
                year.entry(y).or_default().push(gid);
            }
            match rec.rating(PlayerSide::White, RatingKind::ELO) {
                Fact::Value(elo) => white_elo.entry(elo).or_default().push(gid),
                Fact::Undecodable | Fact::Unsupported => has_undecodable_facts = true,
                Fact::Missing => {}
            }
            match rec.rating(PlayerSide::Black, RatingKind::ELO) {
                Fact::Value(elo) => black_elo.entry(elo).or_default().push(gid),
                Fact::Undecodable | Fact::Unsupported => has_undecodable_facts = true,
                Fact::Missing => {}
            }
            if matches!(rec.score(), Fact::Undecodable | Fact::Unsupported)
                || matches!(rec.eco_code(), Fact::Undecodable | Fact::Unsupported)
            {
                has_undecodable_facts = true;
            }
        }

        Self {
            white_exact,
            black_exact,
            event_exact,
            eco_exact,
            year,
            white_elo,
            black_elo,
            has_undecodable_facts,
        }
    }

    pub fn lookup_white_exact(&self, name: &str) -> &[u64] {
        let mut folded = String::with_capacity(name.len());
        chessdb::text::fold_into(name, &mut folded);
        self.white_exact
            .get(&folded)
            .or_else(|| self.white_exact.get(name))
            .map_or(&[], Vec::as_slice)
    }

    pub fn lookup_black_exact(&self, name: &str) -> &[u64] {
        let mut folded = String::with_capacity(name.len());
        chessdb::text::fold_into(name, &mut folded);
        self.black_exact
            .get(&folded)
            .or_else(|| self.black_exact.get(name))
            .map_or(&[], Vec::as_slice)
    }

    pub fn lookup_event_exact(&self, event: &str) -> &[u64] {
        let mut folded = String::with_capacity(event.len());
        chessdb::text::fold_into(event, &mut folded);
        self.event_exact
            .get(&folded)
            .or_else(|| self.event_exact.get(event))
            .map_or(&[], Vec::as_slice)
    }

    pub fn lookup_eco_exact(&self, eco: &str) -> &[u64] {
        let mut folded = String::with_capacity(eco.len());
        chessdb::text::fold_into(eco, &mut folded);
        self.eco_exact
            .get(&folded)
            .or_else(|| self.eco_exact.get(eco))
            .map_or(&[], Vec::as_slice)
    }

    pub fn lookup_year_range(&self, min_year: u32, max_year: u32) -> Vec<u64> {
        let mut out = Vec::new();
        for (_, ids) in self.year.range(min_year..=max_year) {
            out.extend_from_slice(ids);
        }
        out.sort_unstable();
        out.dedup();
        out
    }

    pub fn lookup_white_elo_range(&self, min_elo: u32, max_elo: u32) -> Vec<u64> {
        let mut out = Vec::new();
        for (_, ids) in self.white_elo.range(min_elo..=max_elo) {
            out.extend_from_slice(ids);
        }
        out.sort_unstable();
        out.dedup();
        out
    }

    pub fn lookup_black_elo_range(&self, min_elo: u32, max_elo: u32) -> Vec<u64> {
        let mut out = Vec::new();
        for (_, ids) in self.black_elo.range(min_elo..=max_elo) {
            out.extend_from_slice(ids);
        }
        out.sort_unstable();
        out.dedup();
        out
    }
}

#[derive(Clone, Debug)]
struct DatabaseState {
    snapshot: Snapshot,
    /// Active records indexed by `GameId.0`; `None` represents a tombstoned (deleted) slot.
    records: Arc<Vec<Option<Arc<IndexedPgnRecord>>>>,
    /// Backing PGN bytes corresponding to non-mutated spans in `records`.
    /// Initially equals `self.source`; on recovery from `gen-<G>.pgn`, holds `gen-<G>.pgn`.
    active_backing: Arc<[u8]>,
    active_count: usize,
    orig_record_count: usize,
    leading_gap: ByteSpan,
    trailing_gap: ByteSpan,
    /// True once any mutation has been committed relative to the immutable original `source`.
    has_mutations: bool,
    /// GameIds whose logical record was inserted or replaced (must serialize from `PlayableRecord`).
    mutated_ids: HashSet<u64>,
    metadata_index: Arc<InMemoryMetadataIndex>,
    board96_anchors: Arc<Vec<(u16, Vec<[u8; BOARD96_SIZE]>)>>,
    /// Ordered persisted idempotency receipts (bounded by `WorkspaceConfig::receipt_retention`).
    receipts: Vec<PersistedReceipt>,
    receipt_index: HashMap<MutationKey, PersistedReceipt>,
}

/// Direct PGN `ChessDB` database handle (`N11`).
///
/// - Memory-only handles constructed via [`PgnDatabase::from_bytes`] or
///   [`PgnDatabase::from_reader`] are strictly read-only (`max_batch_size() == None`,
///   mutating calls return `Error::ReadOnly`) and never claim false durability.
/// - File-backed handles opened via [`PgnDatabase::open_path`] or
///   [`PgnDatabase::open_with_workspace`] support lock-coordinated, two-phase durable
///   and idempotent batch commits (`DurableBatchWriter` / `IdempotentBatchWriter`)
///   verified against process-crash and fault-injection checkpoints while leaving the
///   original `.pgn` file completely unchanged.
#[derive(Clone, Debug)]
pub struct PgnDatabase {
    source: Arc<[u8]>,
    replay_config: ReplayConfig,
    dialect: Option<PublisherDialect>,
    snapshot_policy: SnapshotPolicy,
    state: Arc<RwLock<DatabaseState>>,
    storage: Option<Arc<FileStorage>>,
}

fn build_anchors_for_records(
    records: &[Option<Arc<IndexedPgnRecord>>],
    policy: SnapshotPolicy,
) -> Arc<Vec<(u16, Vec<[u8; BOARD96_SIZE]>)>> {
    let stride: u16 = match policy {
        SnapshotPolicy::Compact => return Arc::new(Vec::new()),
        SnapshotPolicy::Checkpointed { every_plies } => every_plies.max(1),
        SnapshotPolicy::FullSnapshots => 1,
    };
    let stride_usize = stride as usize;
    let mut out = Vec::with_capacity(records.len());
    for opt in records {
        let Some(rec) = opt else {
            out.push((stride, Vec::new()));
            continue;
        };
        let mut board = rec.start_board;
        let mut anchors = Vec::new();
        for (idx, &word) in rec.mainline_words.iter().enumerate() {
            let mv = Move::from_word(word);
            let _ = board.play(mv);
            let ply_num = idx + 1;
            if ply_num.is_multiple_of(stride_usize)
                && let Ok(b96) = board.to_board96()
            {
                anchors.push(b96);
            }
        }
        out.push((stride, anchors));
    }
    Arc::new(out)
}

fn parse_bytes_to_records(
    vec: &[u8],
    config: &ReplayConfig,
    dialect: Option<&PublisherDialect>,
) -> Result<(Vec<IndexedPgnRecord>, ByteSpan), Error> {
    let workers = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(1);

    if workers > 1
        && config.parse_options.cancel.is_none()
        && let Some(splits) = find_speculative_game_splits(vec, workers)
    {
        type ChunkParseOut = Result<(bool, Vec<IndexedPgnRecord>, ByteSpan), Error>;
        let num_chunks = splits.len() - 1;
        let mut chunks_out: Vec<ChunkParseOut> = Vec::with_capacity(num_chunks);
        std::thread::scope(|s| {
            let mut handles = Vec::with_capacity(num_chunks);
            for w in splits.windows(2) {
                let start_off = w[0];
                let chunk_slice = &vec[w[0]..w[1]];
                handles.push(s.spawn(move || {
                    let (part, prep) = scan_partition(chunk_slice, &config.parse_options);
                    let clean = prep.diagnostics.is_empty()
                        && prep.error_records == 0
                        && prep.incomplete_records == 0
                        && prep.decoder_verified
                        && !prep.cancelled
                        && !prep.observer_stopped;
                    if !clean {
                        return Ok((false, Vec::new(), ByteSpan::new(0, 0)));
                    }
                    let mut local = Vec::with_capacity(part.records.len());
                    for mut span in part.records {
                        let rslice = &chunk_slice
                            [span.trimmed_range.start as usize..span.trimmed_range.end as usize];
                        span.preceding_gap = ByteSpan::new(
                            start_off as u64 + span.preceding_gap.start,
                            start_off as u64 + span.preceding_gap.end,
                        );
                        span.trimmed_range = ByteSpan::new(
                            start_off as u64 + span.trimmed_range.start,
                            start_off as u64 + span.trimmed_range.end,
                        );
                        local.push(record_map::build_indexed_record_with_optional_dialect(
                            rslice, span, config, dialect, false,
                        )?);
                    }
                    let trailing = ByteSpan::new(
                        start_off as u64 + part.trailing_gap.start,
                        start_off as u64 + part.trailing_gap.end,
                    );
                    Ok::<_, Error>((true, local, trailing))
                }));
            }
            for h in handles {
                chunks_out.push(h.join().expect("pgnvault-driver indexing worker panicked"));
            }
        });

        let mut all_clean = true;
        let mut total_recs = 0usize;
        for r in &chunks_out {
            match r {
                Ok((true, v, _)) => total_recs += v.len(),
                _ => {
                    all_clean = false;
                    break;
                }
            }
        }
        if all_clean {
            let mut merged = Vec::with_capacity(total_recs);
            let mut next_id = 0u64;
            let mut last_trailing = ByteSpan::new(vec.len() as u64, vec.len() as u64);
            let mut prev_end = 0u64;
            for r in chunks_out {
                let (_, chunk_recs, trailing) = r?;
                for mut rec in chunk_recs {
                    rec.id = GameId(next_id);
                    rec.span.id = RecordId(next_id);
                    rec.playable.game.header.id = GameId(next_id);
                    // Ensure contiguous preceding_gap across chunk boundaries
                    rec.span.preceding_gap = ByteSpan::new(prev_end, rec.span.trimmed_range.start);
                    prev_end = rec.span.trimmed_range.end;
                    next_id += 1;
                    merged.push(rec);
                }
                last_trailing = ByteSpan::new(prev_end, trailing.end);
            }
            return Ok((merged, last_trailing));
        }
    }

    let (partition, report) = scan_partition(vec, &config.parse_options);
    if report.diagnostics.iter().any(|d| {
        matches!(
            d.kind,
            pgnvault_core::policy::DiagnosticKind::BudgetExceeded(_)
        )
    }) {
        return Err(Error::ResourceLimit);
    }
    if report.cancelled {
        return Err(Error::Cancelled);
    }
    if !report.decoder_verified
        && config.parse_options.parse_mode == pgnvault_core::ParseMode::Strict
    {
        return Err(Error::Corrupt(format!(
            "PGN scan failed: {:?}",
            report.diagnostics
        )));
    }

    let records = if partition.records.len() >= 1024 && workers > 1 {
        let chunk_size = partition.records.len().div_ceil(workers);
        let mut chunks_out: Vec<Result<Vec<IndexedPgnRecord>, Error>> = Vec::with_capacity(workers);
        std::thread::scope(|s| {
            let mut handles = Vec::with_capacity(workers);
            for chunk in partition.records.chunks(chunk_size) {
                handles.push(s.spawn(move || {
                    let mut local = Vec::with_capacity(chunk.len());
                    for &span in chunk {
                        let slice = &vec
                            [span.trimmed_range.start as usize..span.trimmed_range.end as usize];
                        local.push(record_map::build_indexed_record_with_optional_dialect(
                            slice, span, config, dialect, false,
                        )?);
                    }
                    Ok::<_, Error>(local)
                }));
            }
            for h in handles {
                chunks_out.push(h.join().expect("pgnvault-driver indexing worker panicked"));
            }
        });
        let mut merged = Vec::with_capacity(partition.records.len());
        for chunk_res in chunks_out {
            merged.extend(chunk_res?);
        }
        merged
    } else {
        let mut out = Vec::with_capacity(partition.records.len());
        for span in partition.records {
            let slice = &vec[span.trimmed_range.start as usize..span.trimmed_range.end as usize];
            out.push(record_map::build_indexed_record_with_optional_dialect(
                slice, span, config, dialect, false,
            )?);
        }
        out
    };

    Ok((records, partition.trailing_gap))
}

/// Compute the file-owned leading prefix span inside the immutable original `source` bytes
/// (offset-0 UTF-8 BOM, pre-record `%` escape lines, and leading trivia).
fn source_leading_gap(source: &[u8], options: &pgnvault_core::scan::ParseOptions) -> ByteSpan {
    let mut lead = ByteSpan::new(0, 0);
    let mut saw_record = false;
    let (trailing_gap, _) =
        pgnvault_core::scan::scan_partition_with_observer(source, options, |span| {
            lead = span.preceding_gap;
            saw_record = true;
            std::ops::ControlFlow::Break(())
        });
    if saw_record { lead } else { trailing_gap }
}

fn state_from_manifest(
    source_bytes: &Arc<[u8]>,
    active_bytes: Vec<u8>,
    manifest: &ManifestV1,
    replay_config: &ReplayConfig,
    policy: SnapshotPolicy,
) -> Result<DatabaseState, Error> {
    let (parsed, trailing_gap) = parse_bytes_to_records(&active_bytes, replay_config, None)?;
    if parsed.len() != manifest.active_ids.len() {
        return Err(Error::Corrupt(format!(
            "manifest active_ids count ({}) does not match active PGN record count ({})",
            manifest.active_ids.len(),
            parsed.len()
        )));
    }
    let mutated_ids = FileStorage::mutated_set(&manifest.mutated_ids);
    let slots_len = manifest.next_game_id as usize;
    let mut slots: Vec<Option<Arc<IndexedPgnRecord>>> = vec![None; slots_len];
    for (mut rec, &gid) in parsed.into_iter().zip(manifest.active_ids.iter()) {
        let idx = gid as usize;
        if idx >= slots.len() {
            return Err(Error::Corrupt(format!(
                "manifest active GameId {gid} exceeds next_game_id {}",
                manifest.next_game_id
            )));
        }
        if mutated_ids.contains(&gid) && !rec.line_materialized {
            let start = rec.span.trimmed_range.start as usize;
            let end = rec.span.trimmed_range.end as usize;
            rec = record_map::build_indexed_record(
                &active_bytes[start..end],
                rec.span,
                replay_config,
            )?;
        }
        rec.id = GameId(gid);
        rec.span.id = RecordId(gid);
        rec.playable.game.header.id = GameId(gid);
        slots[idx] = Some(Arc::new(rec));
    }

    // Anchor the file-owned leading prefix (offset-0 BOM + pre-record `%` lines + trivia)
    // to the immutable original `source_bytes` so passthrough export is independent of
    // reopening—even across `delete-all` -> reopen -> `insert`.
    let leading_gap = source_leading_gap(source_bytes, &replay_config.parse_options);
    let active_count = manifest.active_ids.len();
    let metadata_index = Arc::new(InMemoryMetadataIndex::build_active(&slots));
    let board96_anchors = build_anchors_for_records(&slots, policy);
    let receipt_index = FileStorage::build_receipt_map(&manifest.receipts);

    Ok(DatabaseState {
        snapshot: Snapshot {
            source: manifest.source_fingerprint,
            generation: manifest.generation,
        },
        records: Arc::new(slots),
        active_backing: Arc::from(active_bytes.into_boxed_slice()),
        active_count,
        orig_record_count: manifest.orig_record_count,
        leading_gap,
        trailing_gap,
        has_mutations: manifest.generation > 1,
        mutated_ids,
        metadata_index,
        board96_anchors,
        receipts: manifest.receipts.clone(),
        receipt_index,
    })
}

fn export_passthrough_state<W: Write>(
    source: &[u8],
    state: &DatabaseState,
    out: &mut W,
) -> Result<(), Error> {
    if !state.has_mutations {
        out.write_all(source)
            .map_err(|e| Error::Io(format!("passthrough export write failed: {e}")))?;
        return Ok(());
    }

    let backing = state.active_backing.as_ref();
    let has_active = state.records.iter().any(Option::is_some);
    if !has_active {
        return Ok(());
    }

    // Splice contract:
    // - Leading file prefix (offset-0 UTF-8 BOM, pre-record `%` escape lines, leading trivia)
    //   is file-owned and preserved whenever at least one active record exists, even if game 0
    //   was replaced or deleted.
    // - Untouched records retain their exact trimmed source bytes; adjacent untouched original
    //   records retain their exact inter-record gap verbatim.
    // - Mutated/inserted records serialize canonically with normalized `\n\n` boundaries.
    // - Trailing file gap is preserved verbatim when the original last record remains untouched
    //   at the end, and otherwise normalized to a single trailing `\n`.
    if !state.leading_gap.is_empty()
        && (state.leading_gap.end as usize) <= source.len()
        && state.leading_gap.start <= state.leading_gap.end
    {
        let lead = &source[state.leading_gap.start as usize..state.leading_gap.end as usize];
        out.write_all(lead)
            .map_err(|e| Error::Io(format!("passthrough export write failed: {e}")))?;
    }

    let mut written_any = false;
    let mut last_byte_nl = false;
    let mut prev_untouched_id: Option<u64> = None;

    for rec in state.records.iter().flatten() {
        let is_untouched = !state.mutated_ids.contains(&rec.id.0)
            && !rec.span.trimmed_range.is_empty()
            && (rec.span.trimmed_range.end as usize) <= backing.len();

        if is_untouched {
            let start = rec.span.trimmed_range.start as usize;
            let end = rec.span.trimmed_range.end as usize;
            let gap_start = rec.span.preceding_gap.start as usize;

            if !written_any {
                let slice = &backing[start..end];
                out.write_all(slice)
                    .map_err(|e| Error::Io(format!("passthrough export write failed: {e}")))?;
                last_byte_nl = slice.ends_with(b"\n");
            } else if prev_untouched_id == Some(rec.id.0.saturating_sub(1)) && gap_start <= start {
                let slice = &backing[gap_start..end];
                out.write_all(slice)
                    .map_err(|e| Error::Io(format!("passthrough export write failed: {e}")))?;
                last_byte_nl = slice.ends_with(b"\n");
            } else {
                let sep: &[u8] = if last_byte_nl { b"\n" } else { b"\n\n" };
                out.write_all(sep)
                    .map_err(|e| Error::Io(format!("passthrough export write failed: {e}")))?;
                let slice = &backing[start..end];
                out.write_all(slice)
                    .map_err(|e| Error::Io(format!("passthrough export write failed: {e}")))?;
                last_byte_nl = slice.ends_with(b"\n");
            }
            written_any = true;
            prev_untouched_id = Some(rec.id.0);
        } else {
            let formatted = serializer::format_playable_record_pgn(
                &rec.playable,
                CanonicalWriterConfig::default(),
            )?;
            if written_any {
                let sep: &[u8] = if last_byte_nl { b"\n" } else { b"\n\n" };
                out.write_all(sep)
                    .map_err(|e| Error::Io(format!("passthrough export write failed: {e}")))?;
            }
            out.write_all(&formatted)
                .map_err(|e| Error::Io(format!("passthrough export write failed: {e}")))?;
            written_any = true;
            last_byte_nl = formatted.ends_with(b"\n");
            prev_untouched_id = None;
        }
    }

    if written_any {
        if let Some(last_id) = prev_untouched_id
            && (last_id as usize) + 1 == state.orig_record_count
            && (state.trailing_gap.end as usize) <= backing.len()
            && state.trailing_gap.start <= state.trailing_gap.end
        {
            let tail = &backing[state.trailing_gap.start as usize..state.trailing_gap.end as usize];
            if !tail.is_empty() {
                out.write_all(tail)
                    .map_err(|e| Error::Io(format!("passthrough export write failed: {e}")))?;
                return Ok(());
            }
        }
        if !last_byte_nl {
            out.write_all(b"\n")
                .map_err(|e| Error::Io(format!("passthrough export write failed: {e}")))?;
        }
    }
    Ok(())
}

fn export_canonical_state<W: Write>(
    state: &DatabaseState,
    replay_config: &ReplayConfig,
    dialect: Option<&PublisherDialect>,
    config: CanonicalWriterConfig,
    out: &mut W,
) -> Result<(), Error> {
    let writer = CanonicalWriter::new(config);
    let nl = config.line_ending.as_str().as_bytes();
    let backing = state.active_backing.as_ref();
    let mut written_any = false;

    for rec in state.records.iter().flatten() {
        let is_untouched = !state.mutated_ids.contains(&rec.id.0)
            && !rec.span.trimmed_range.is_empty()
            && (rec.span.trimmed_range.end as usize) <= backing.len();

        let record_bytes = if is_untouched {
            let start = rec.span.trimmed_range.start as usize;
            let end = rec.span.trimmed_range.end as usize;
            let raw = &backing[start..end];
            let offset = rec.span.trimmed_range.start;
            let id = RecordId(rec.id.0);
            if let Some(dialect) = dialect {
                writer.format_record_bytes_with_dialect(raw, offset, id, replay_config, dialect)
            } else {
                writer.format_record_bytes(raw, offset, id, replay_config)
            }
            .map_err(|e| Error::Corrupt(format!("canonical export failed: {e}")))?
        } else {
            serializer::format_playable_record_pgn(&rec.playable, config)?
        };

        if written_any {
            out.write_all(nl)
                .map_err(|e| Error::Io(format!("canonical export write failed: {e}")))?;
        }
        out.write_all(&record_bytes)
            .map_err(|e| Error::Io(format!("canonical export write failed: {e}")))?;
        written_any = true;
    }
    Ok(())
}

impl PgnDatabase {
    /// Open an immutable read-only in-memory PGN snapshot with generation `1`.
    pub fn from_bytes(bytes: impl Into<Vec<u8>>, config: ReplayConfig) -> Result<Self, Error> {
        let policy = if config.materialize_ply_board96 {
            SnapshotPolicy::FullSnapshots
        } else {
            SnapshotPolicy::Compact
        };
        let ingest = DriverIngestConfig {
            replay: config,
            snapshot_policy: policy,
        };
        Self::from_bytes_with_ingest(bytes, ingest, 1)
    }

    /// Open an immutable read-only in-memory PGN snapshot with explicit [`DriverIngestConfig`].
    pub fn from_bytes_with_config(
        bytes: impl Into<Vec<u8>>,
        config: DriverIngestConfig,
    ) -> Result<Self, Error> {
        Self::from_bytes_with_ingest(bytes, config, 1)
    }

    /// Open an immutable read-only in-memory PGN snapshot with an explicit generation number.
    pub fn from_bytes_with_generation(
        bytes: impl Into<Vec<u8>>,
        config: ReplayConfig,
        generation: u64,
    ) -> Result<Self, Error> {
        let policy = if config.materialize_ply_board96 {
            SnapshotPolicy::FullSnapshots
        } else {
            SnapshotPolicy::Compact
        };
        let ingest = DriverIngestConfig {
            replay: config,
            snapshot_policy: policy,
        };
        Self::from_bytes_with_ingest(bytes, ingest, generation)
    }

    /// Open an immutable read-only in-memory PGN snapshot with explicit [`DriverIngestConfig`]
    /// and generation number. Memory-only handles refuse durable batch writes (`Error::ReadOnly`).
    pub fn from_bytes_with_ingest(
        bytes: impl Into<Vec<u8>>,
        ingest: DriverIngestConfig,
        generation: u64,
    ) -> Result<Self, Error> {
        Self::from_bytes_with_optional_dialect(bytes, ingest, generation, None)
    }
    /// Immutable read-only resident snapshot with explicit publisher admission.
    /// This policy is not accepted by mutable workspace constructors.
    pub fn from_bytes_with_dialect(
        bytes: impl Into<Vec<u8>>,
        ingest: DriverIngestConfig,
        dialect: PublisherDialect,
    ) -> Result<Self, Error> {
        Self::from_bytes_with_optional_dialect(bytes, ingest, 1, Some(dialect))
    }
    fn from_bytes_with_optional_dialect(
        bytes: impl Into<Vec<u8>>,
        ingest: DriverIngestConfig,
        generation: u64,
        dialect: Option<PublisherDialect>,
    ) -> Result<Self, Error> {
        let config = ingest.replay;
        let policy = ingest.snapshot_policy;
        let vec = bytes.into();
        let mut source_hash = fingerprint_128(&vec);
        if let Some(dialect) = dialect.as_ref() {
            source_hash = policy_snapshot(source_hash, &config, dialect);
        }

        let (parsed, trailing_gap) = parse_bytes_to_records(&vec, &config, dialect.as_ref())?;
        let leading_gap = parsed
            .first()
            .map_or(trailing_gap, |r| r.span.preceding_gap);
        let orig_record_count = parsed.len();
        let active_count = parsed.len();
        let slots: Vec<Option<Arc<IndexedPgnRecord>>> =
            parsed.into_iter().map(|r| Some(Arc::new(r))).collect();
        let metadata_index = Arc::new(InMemoryMetadataIndex::build_active(&slots));
        let board96_anchors = build_anchors_for_records(&slots, policy);
        let source_arc: Arc<[u8]> = Arc::from(vec.into_boxed_slice());

        Ok(Self {
            source: Arc::clone(&source_arc),
            replay_config: config,
            dialect,
            snapshot_policy: policy,
            state: Arc::new(RwLock::new(DatabaseState {
                snapshot: Snapshot {
                    source: source_hash,
                    generation,
                },
                records: Arc::new(slots),
                active_backing: source_arc,
                active_count,
                orig_record_count,
                leading_gap,
                trailing_gap,
                has_mutations: false,
                mutated_ids: HashSet::new(),
                metadata_index,
                board96_anchors,
                receipts: Vec::new(),
                receipt_index: HashMap::new(),
            })),
            storage: None,
        })
    }

    /// Open a durable, file-backed [`PgnDatabase`] over `pgn_path` using the default
    /// adjacent workspace directory `<pgn_path>.pgnvault/`.
    ///
    /// The original `pgn_path` file is never mutated. If a committed `manifest.v1`
    /// already exists in the workspace, recovery verifies its checksums and restores
    /// the latest committed generation and retained idempotency receipts.
    pub fn open_path(
        pgn_path: impl AsRef<Path>,
        ingest: DriverIngestConfig,
    ) -> Result<Self, Error> {
        let p = pgn_path.as_ref();
        let ws = default_workspace_dir(p);
        Self::open_with_workspace_config(p, ws, ingest, WorkspaceConfig::default())
    }

    /// Open a durable, file-backed [`PgnDatabase`] with an explicit workspace directory.
    pub fn open_with_workspace(
        pgn_path: impl AsRef<Path>,
        workspace_dir: impl AsRef<Path>,
        ingest: DriverIngestConfig,
    ) -> Result<Self, Error> {
        Self::open_with_workspace_config(
            pgn_path,
            workspace_dir,
            ingest,
            WorkspaceConfig::default(),
        )
    }

    /// Open a durable, file-backed [`PgnDatabase`] with explicit workspace directory and config.
    pub fn open_with_workspace_config(
        pgn_path: impl AsRef<Path>,
        workspace_dir: impl AsRef<Path>,
        ingest: DriverIngestConfig,
        ws_config: WorkspaceConfig,
    ) -> Result<Self, Error> {
        let source_path = pgn_path.as_ref().to_path_buf();
        let workspace_dir = workspace_dir.as_ref().to_path_buf();
        let source_vec = std::fs::read(&source_path)
            .map_err(|e| Error::Io(format!("read source PGN `{}`: {e}", source_path.display())))?;
        let source_sha256 = sha256_bytes(&source_vec);
        let source_hash = fingerprint_128(&source_vec);
        let source_arc: Arc<[u8]> = Arc::from(source_vec.into_boxed_slice());

        let storage = Arc::new(FileStorage {
            source_path,
            workspace_dir,
            source_sha256,
            config: ws_config,
            fault_hook: RwLock::new(None),
        });

        let config = ingest.replay;
        let policy = ingest.snapshot_policy;

        let loaded_manifest = {
            let _read_lock = storage.acquire_read_lock_if_workspace_exists()?;
            storage.load_manifest_if_present()?
        };
        let state = if let Some((manifest, active_bytes)) = loaded_manifest {
            state_from_manifest(&source_arc, active_bytes, &manifest, &config, policy)?
        } else {
            let (parsed, trailing_gap) = parse_bytes_to_records(&source_arc, &config, None)?;
            let leading_gap = parsed
                .first()
                .map_or(trailing_gap, |r| r.span.preceding_gap);
            let orig_record_count = parsed.len();
            let active_count = parsed.len();
            let slots: Vec<Option<Arc<IndexedPgnRecord>>> =
                parsed.into_iter().map(|r| Some(Arc::new(r))).collect();
            let metadata_index = Arc::new(InMemoryMetadataIndex::build_active(&slots));
            let board96_anchors = build_anchors_for_records(&slots, policy);
            DatabaseState {
                snapshot: Snapshot {
                    source: source_hash,
                    generation: 1,
                },
                records: Arc::new(slots),
                active_backing: Arc::clone(&source_arc),
                active_count,
                orig_record_count,
                leading_gap,
                trailing_gap,
                has_mutations: false,
                mutated_ids: HashSet::new(),
                metadata_index,
                board96_anchors,
                receipts: Vec::new(),
                receipt_index: HashMap::new(),
            }
        };

        Ok(Self {
            source: source_arc,
            replay_config: config,
            dialect: None,
            snapshot_policy: policy,
            state: Arc::new(RwLock::new(state)),
            storage: Some(storage),
        })
    }

    /// Install or clear a deterministic commit fault-injection hook on a file-backed handle.
    pub fn set_commit_fault_hook(&self, hook: Option<CommitFaultCallback>) -> Result<(), Error> {
        let Some(ref storage) = self.storage else {
            return Err(Error::ReadOnly);
        };
        storage.set_fault_hook(hook);
        Ok(())
    }

    /// Returns `true` if this handle is backed by a durable file workspace.
    pub fn is_durable(&self) -> bool {
        self.storage.is_some()
    }

    /// Number of active (non-deleted) indexed playable records in the current snapshot.
    pub fn len(&self) -> usize {
        self.state.read().map_or(0, |s| s.active_count)
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Access the verbatim original source bytes (never mutated).
    pub fn source_bytes(&self) -> &[u8] {
        &self.source
    }

    /// Load a read-only [`PgnDatabase`] from any [`std::io::Read`] stream with the default
    /// bounded read cap ([`DEFAULT_MAX_READER_BYTES`], 64 MiB).
    pub fn from_reader<R: Read>(
        reader: R,
        ingest: DriverIngestConfig,
    ) -> Result<(Self, ImportReport), Error> {
        Self::from_reader_bounded(reader, ingest, DEFAULT_MAX_READER_BYTES)
    }

    /// Load a read-only [`PgnDatabase`] from any [`std::io::Read`] stream up to `max_bytes`,
    /// rejecting streams that exceed `max_bytes` with [`Error::ResourceLimit`] without
    /// unbounded buffering.
    pub fn from_reader_bounded<R: Read>(
        reader: R,
        ingest: DriverIngestConfig,
        max_bytes: usize,
    ) -> Result<(Self, ImportReport), Error> {
        let cap = (max_bytes as u64).saturating_add(1);
        let mut buf = Vec::new();
        let mut limited = reader.take(cap);
        let mut chunk = [0u8; 8192];
        loop {
            if let Some(ref cancel) = ingest.replay.parse_options.cancel
                && cancel.is_cancelled()
            {
                return Err(Error::Cancelled);
            }
            match limited.read(&mut chunk) {
                Ok(0) => break,
                Ok(n) => {
                    buf.extend_from_slice(&chunk[..n]);
                    if buf.len() > max_bytes {
                        return Err(Error::ResourceLimit);
                    }
                }
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                Err(e) => return Err(Error::Io(format!("failed reading PGN stream: {e}"))),
            }
        }
        let db = Self::from_bytes_with_ingest(buf, ingest, 1)?;
        let report = ImportReport {
            committed: db.len() as u64,
            snapshot: db.snapshot(),
        };
        Ok((db, report))
    }

    /// Snapshot identity bound to this database handle.
    pub fn snapshot(&self) -> Snapshot {
        self.state.read().expect("state lock poisoned").snapshot
    }

    /// Snapshot-materialization policy used when building this database.
    pub fn snapshot_policy(&self) -> SnapshotPolicy {
        self.snapshot_policy
    }

    /// Export active (non-tombstoned) PGN records bound to `expected` snapshot
    /// into a `Vec<u8>`, preserving untouched source bytes verbatim and serializing
    /// all mutated/inserted records losslessly without mutating `source_bytes`.
    pub fn export_passthrough_for_snapshot(&self, expected: Snapshot) -> Result<Vec<u8>, Error> {
        let mut out = Vec::with_capacity(self.source.len());
        self.export_passthrough_to_writer(expected, &mut out)?;
        Ok(out)
    }

    /// Stream active PGN records bound to `expected` snapshot into any [`Write`] sink
    /// using passthrough preservation for untouched spans and full serialization for edits.
    pub fn export_passthrough_to_writer<W: Write>(
        &self,
        expected: Snapshot,
        out: &mut W,
    ) -> Result<(), Error> {
        let state = self
            .state
            .read()
            .map_err(|_| Error::Corrupt("state lock poisoned".into()))?;
        if expected != state.snapshot {
            return Err(Error::Conflict);
        }
        export_passthrough_state(&self.source, &state, out)
    }

    /// Export active (non-tombstoned) PGN records bound to `expected` snapshot
    /// in canonical Edwards 1994 form without mutating `source_bytes`.
    pub fn export_canonical_for_snapshot(
        &self,
        expected: Snapshot,
        config: CanonicalWriterConfig,
    ) -> Result<Vec<u8>, Error> {
        let mut out = Vec::with_capacity(self.source.len());
        self.export_canonical_to_writer(expected, config, &mut out)?;
        Ok(out)
    }

    /// Stream active PGN records bound to `expected` snapshot in canonical Edwards 1994 form
    /// directly into any [`Write`] sink.
    pub fn export_canonical_to_writer<W: Write>(
        &self,
        expected: Snapshot,
        config: CanonicalWriterConfig,
        out: &mut W,
    ) -> Result<(), Error> {
        let state = self
            .state
            .read()
            .map_err(|_| Error::Corrupt("state lock poisoned".into()))?;
        if expected != state.snapshot {
            return Err(Error::Conflict);
        }
        export_canonical_state(
            &state,
            &self.replay_config,
            self.dialect.as_ref(),
            config,
            out,
        )
    }

    /// Clone an `Arc` to the disposable in-memory metadata and ECO lookup index.
    pub fn metadata_index(&self) -> Arc<InMemoryMetadataIndex> {
        Arc::clone(
            &self
                .state
                .read()
                .expect("state lock poisoned")
                .metadata_index,
        )
    }

    /// Total number of `Board96` checkpoint anchors stored across all active games.
    pub fn anchor_count(&self) -> usize {
        self.state
            .read()
            .map_or(0, |s| s.board96_anchors.iter().map(|(_, v)| v.len()).sum())
    }

    /// Return the `Board96` snapshot after `ply` (1-based) for `game_id` if available
    /// from an anchor, or `None` when no anchor covers that ply.
    pub fn anchored_board96_after_ply(
        &self,
        game_id: u64,
        ply: usize,
    ) -> Option<[u8; BOARD96_SIZE]> {
        if ply == 0 {
            return None;
        }
        let guard = self.state.read().ok()?;
        let (stride, anchors) = guard.board96_anchors.get(game_id as usize)?;
        let stride = (*stride).max(1) as usize;
        if !ply.is_multiple_of(stride) {
            return None;
        }
        let idx = (ply / stride).checked_sub(1)?;
        anchors.get(idx).copied()
    }

    /// Commit an arbitrarily large validated batch of mutations atomically in a single
    /// durable two-phase generation (`gen-<G+1>.pgn` + atomic `manifest.v1` publish).
    ///
    /// Uses the exact same exclusive lock, budget/reopen validation, cancellation checks,
    /// and recovery protocol as [`DurableBatchWriter::commit_batch`], without splitting
    /// bulk imports across multiple `10,000`-record rewrites.
    pub fn commit_bulk_batch(
        &self,
        expected: Snapshot,
        mutations: Vec<Mutation>,
        cancel: &Cancel,
    ) -> Result<CommitReceipt, Error> {
        self.execute_durable_commit_inner(expected, None, mutations, cancel, false)
    }

    /// Idempotent bulk counterpart of [`Self::commit_bulk_batch`], using the same persisted
    /// receipt index and conflict detection as [`IdempotentBatchWriter::commit_idempotent`].
    pub fn commit_bulk_idempotent(
        &self,
        expected: Snapshot,
        key: MutationKey,
        mutations: Vec<Mutation>,
        cancel: &Cancel,
    ) -> Result<CommitReceipt, Error> {
        let req_sha = mutations_fingerprint_sha256(expected, &mutations);
        self.execute_durable_commit_inner(expected, Some((key, req_sha)), mutations, cancel, false)
    }

    fn execute_durable_commit(
        &self,
        expected: Snapshot,
        idempotency: Option<(MutationKey, [u8; 32])>,
        mutations: Vec<Mutation>,
        cancel: &Cancel,
    ) -> Result<CommitReceipt, Error> {
        self.execute_durable_commit_inner(expected, idempotency, mutations, cancel, true)
    }

    fn execute_durable_commit_inner(
        &self,
        expected: Snapshot,
        idempotency: Option<(MutationKey, [u8; 32])>,
        mutations: Vec<Mutation>,
        cancel: &Cancel,
        enforce_batch_limit: bool,
    ) -> Result<CommitReceipt, Error> {
        let Some(ref storage) = self.storage else {
            return Err(Error::ReadOnly);
        };

        cancel.check()?;
        if enforce_batch_limit
            && let Some(limit) = self.max_batch_size()
            && mutations.len() > limit.get()
        {
            return Err(Error::Invalid(format!(
                "batch size {} exceeds max_batch_size {}",
                mutations.len(),
                limit.get()
            )));
        }

        // Cross-process exclusive write lock
        let lock = storage.acquire_write_lock()?;

        // Acquire in-process write lock after OS lock
        let mut state_guard = self
            .state
            .write()
            .map_err(|_| Error::Corrupt("state lock poisoned".into()))?;

        // Reconcile against latest committed manifest on disk (handles concurrent multi-process writers)
        if let Some((disk_manifest, disk_pgn)) = storage.load_manifest_if_present()?
            && disk_manifest.generation > state_guard.snapshot.generation
        {
            *state_guard = state_from_manifest(
                &self.source,
                disk_pgn,
                &disk_manifest,
                &self.replay_config,
                self.snapshot_policy,
            )?;
        }

        // Idempotency check BEFORE snapshot conflict so retries after later commits still recover receipts
        if let Some((key, req_sha)) = idempotency
            && let Some(existing) = state_guard.receipt_index.get(&key)
        {
            if existing.request_sha256 == req_sha {
                return Ok(existing.receipt.clone());
            }
            return Err(Error::Conflict);
        }

        if expected != state_guard.snapshot {
            return Err(Error::Conflict);
        }

        let mut next_records = (*state_guard.records).clone();
        let mut mutated_ids = state_guard.mutated_ids.clone();
        let mut inserted = Vec::new();
        let mut next_id = next_records.len() as u64;

        for m in &mutations {
            cancel.check()?;
            match m {
                Mutation::Insert(g) => {
                    let gid = GameId(next_id);
                    let attrs = RecordAttributes::authored(g)?;
                    let playable = PlayableRecord {
                        game: g.clone(),
                        attributes: attrs,
                    };
                    let rec =
                        serializer::validate_and_index_record(gid, &playable, &self.replay_config)?;
                    next_id += 1;
                    next_records.push(Some(Arc::new(rec)));
                    mutated_ids.insert(gid.0);
                    inserted.push(gid);
                }
                Mutation::InsertRecord(r) => {
                    let gid = GameId(next_id);
                    let rec = serializer::validate_and_index_record(gid, r, &self.replay_config)?;
                    next_id += 1;
                    next_records.push(Some(Arc::new(rec)));
                    mutated_ids.insert(gid.0);
                    inserted.push(gid);
                }
                Mutation::Replace(g) => {
                    let gid = g.header.id;
                    let idx = gid.0 as usize;
                    if idx >= next_records.len() || next_records[idx].is_none() {
                        return Err(Error::Invalid(format!(
                            "replace targets missing or deleted game {}",
                            gid.0
                        )));
                    }
                    // Preserve all existing compatible PGN-representable attributes (`kind`,
                    // `annotator`, `source`) while deriving `chess960` from the replacement
                    // game's start position. Explicitly reject if any non-PGN-representable
                    // attribute would be silently lost; callers wishing to change `RecordKind`
                    // or overwrite attributes must use `Mutation::ReplaceRecord`.
                    let existing_attrs = &next_records[idx].as_ref().unwrap().playable.attributes;
                    if existing_attrs
                        .names
                        .iter()
                        .any(|np| np.first.is_some() || np.last.is_some())
                        || existing_attrs.author.is_some()
                        || existing_attrs.subround.is_some()
                        || existing_attrs.round.is_some()
                        || existing_attrs.eco != chessdb::metadata::Fact::Missing
                        || existing_attrs.time_controls != chessdb::metadata::Fact::Missing
                        || existing_attrs.provenance.is_some()
                        || existing_attrs.additional.is_some()
                    {
                        return Err(Error::Unsupported(
                            "ordinary Replace cannot preserve non-PGN-representable attributes; use ReplaceRecord",
                        ));
                    }
                    let mut attrs = RecordAttributes::authored(g)?;
                    attrs.kind = existing_attrs.kind;
                    if attrs.annotator.is_none() {
                        attrs.annotator = existing_attrs.annotator.clone();
                    }
                    if attrs.source.is_none() {
                        attrs.source = existing_attrs.source.clone();
                    }
                    let playable = PlayableRecord {
                        game: g.clone(),
                        attributes: attrs,
                    };
                    let rec =
                        serializer::validate_and_index_record(gid, &playable, &self.replay_config)?;
                    next_records[idx] = Some(Arc::new(rec));
                    mutated_ids.insert(gid.0);
                }
                Mutation::ReplaceRecord(r) => {
                    let gid = r.game.header.id;
                    let idx = gid.0 as usize;
                    if idx >= next_records.len() || next_records[idx].is_none() {
                        return Err(Error::Invalid(format!(
                            "replace_record targets missing or deleted game {}",
                            gid.0
                        )));
                    }
                    let rec = serializer::validate_and_index_record(gid, r, &self.replay_config)?;
                    next_records[idx] = Some(Arc::new(rec));
                    mutated_ids.insert(gid.0);
                }
                Mutation::Delete(gid) => {
                    let idx = gid.0 as usize;
                    if idx >= next_records.len() || next_records[idx].is_none() {
                        return Err(Error::Invalid(format!(
                            "delete targets missing or already deleted game {}",
                            gid.0
                        )));
                    }
                    next_records[idx] = None;
                    mutated_ids.remove(&gid.0);
                }
                _ => return Err(Error::Unsupported("unsupported mutation variant")),
            }
        }

        cancel.check()?;

        let new_gen = state_guard.snapshot.generation.saturating_add(1);
        let new_snapshot = Snapshot {
            source: state_guard.snapshot.source,
            generation: new_gen,
        };
        let receipt = CommitReceipt {
            snapshot: new_snapshot,
            inserted,
        };

        let active_count = next_records.iter().filter(|o| o.is_some()).count();
        let active_ids: Vec<u64> = next_records.iter().flatten().map(|r| r.id.0).collect();

        let mut next_receipts = state_guard.receipts.clone();
        if let Some((key, req_sha)) = idempotency {
            next_receipts.push(PersistedReceipt {
                key,
                request_sha256: req_sha,
                receipt: receipt.clone(),
            });
            FileStorage::retain_receipts(&mut next_receipts, storage.config.receipt_retention);
        }

        let next_state_preview = DatabaseState {
            snapshot: new_snapshot,
            records: Arc::new(next_records),
            active_backing: Arc::clone(&state_guard.active_backing),
            active_count,
            orig_record_count: state_guard.orig_record_count,
            leading_gap: state_guard.leading_gap,
            trailing_gap: state_guard.trailing_gap,
            has_mutations: true,
            mutated_ids: mutated_ids.clone(),
            metadata_index: Arc::clone(&state_guard.metadata_index),
            board96_anchors: Arc::clone(&state_guard.board96_anchors),
            receipts: next_receipts.clone(),
            receipt_index: HashMap::new(),
        };

        // Materialize complete interoperable active PGN for generation `new_gen`
        let mut pgn_bytes = Vec::with_capacity(self.source.len());
        export_passthrough_state(&self.source, &next_state_preview, &mut pgn_bytes)?;

        // Pre-commit cancellation check right before writing to disk
        cancel.check()?;

        let manifest = ManifestV1 {
            version: MANIFEST_FORMAT_VERSION,
            source_sha256: storage.source_sha256,
            source_fingerprint: state_guard.snapshot.source,
            generation: new_gen,
            active_pgn: format!("gen-{new_gen}.pgn"),
            active_pgn_sha256: sha256_bytes(&pgn_bytes),
            next_game_id: next_id,
            orig_record_count: state_guard.orig_record_count,
            active_ids,
            mutated_ids: mutated_ids.iter().copied().collect(),
            receipts: next_receipts.clone(),
        };

        // Durable two-phase commit to disk (atomic manifest publish)
        storage.persist_generation(&lock, &pgn_bytes, &manifest)?;
        drop(pgn_bytes);

        // Commit succeeded durably! Rebuild in-memory state from committed records and NEVER return Cancelled.
        let committed_records = next_state_preview.records;
        drop(next_state_preview.metadata_index);
        state_guard.metadata_index = Arc::new(InMemoryMetadataIndex::default());
        let new_index = Arc::new(InMemoryMetadataIndex::build_active(&committed_records));
        let new_anchors = build_anchors_for_records(&committed_records, self.snapshot_policy);
        let new_receipt_index = FileStorage::build_receipt_map(&next_receipts);

        state_guard.snapshot = new_snapshot;
        state_guard.records = committed_records;
        state_guard.active_count = active_count;
        state_guard.has_mutations = true;
        state_guard.mutated_ids = mutated_ids;
        state_guard.metadata_index = new_index;
        state_guard.board96_anchors = new_anchors;
        state_guard.receipts = next_receipts;
        state_guard.receipt_index = new_receipt_index;

        Ok(receipt)
    }
}

/// Scoped immutable-snapshot read session over a [`PgnDatabase`].
///
/// Captures `snapshot`, `records`, `metadata_index`, and `board96_anchors` atomically
/// at session open so concurrent commits never leak into an in-flight read session.
pub struct PgnSession<'a> {
    snapshot: Snapshot,
    is_durable: bool,
    records: Arc<Vec<Option<Arc<IndexedPgnRecord>>>>,
    active_backing: Arc<[u8]>,
    replay_config: ReplayConfig,
    dialect: Option<PublisherDialect>,
    metadata_index: Arc<InMemoryMetadataIndex>,
    board96_anchors: Arc<Vec<(u16, Vec<[u8; BOARD96_SIZE]>)>>,
    cancel: &'a Cancel,
}

impl<'a> PgnSession<'a> {
    fn check_cancel(&self, extra: Cancellation<'_>) -> Result<(), Error> {
        self.cancel.check()?;
        extra.check().map_err(Error::from)?;
        Ok(())
    }

    fn record_by_id(&self, id: GameId) -> Result<&IndexedPgnRecord, Error> {
        let idx = usize::try_from(id.0).map_err(|_| Error::NotFound)?;
        self.records
            .get(idx)
            .and_then(|o| o.as_deref())
            .filter(|r| r.id == id)
            .ok_or(Error::NotFound)
    }

    fn materialize_playable(&self, rec: &IndexedPgnRecord) -> Result<PlayableRecord, Error> {
        if rec.line_materialized {
            return Ok(rec.playable.clone());
        }
        let start = rec.span.trimmed_range.start as usize;
        let end = rec.span.trimmed_range.end as usize;
        if end > self.active_backing.len() || start > end {
            return Err(Error::Corrupt(format!(
                "record {} span [{start}..{end}) out of backing bounds",
                rec.id.0
            )));
        }
        let mut full = record_map::build_indexed_record_with_optional_dialect(
            &self.active_backing[start..end],
            rec.span,
            &self.replay_config,
            self.dialect.as_ref(),
            true,
        )?;
        full.playable.game.header.id = rec.id;
        Ok(full.playable)
    }

    fn candidate_ids_for_query(&self, query: &Query) -> Option<Vec<u64>> {
        use chessdb::query::{Expr, MetadataAtom, RecordAtom};

        fn collect_atoms<'a>(expr: &'a Expr<RecordAtom>, out: &mut Vec<&'a RecordAtom>) {
            match expr {
                Expr::Atom(atom) => out.push(atom),
                Expr::All(parts) => {
                    for part in parts {
                        collect_atoms(part, out);
                    }
                }
                _ => {}
            }
        }

        if query.sort() != chessdb::query::Sort::Id {
            return None;
        }

        let mut atoms = Vec::new();
        collect_atoms(query.expression(), &mut atoms);
        if atoms.is_empty() {
            return None;
        }

        let idx = &self.metadata_index;
        if idx.has_undecodable_facts {
            return None;
        }
        let mut sets: Vec<Vec<u64>> = Vec::new();
        for atom in atoms {
            if let RecordAtom::Metadata(meta) = atom {
                match meta {
                    MetadataAtom::Text {
                        field: TextField::White,
                        value,
                        mode: chessdb::text::TextMatch::Exact,
                    } => sets.push(idx.lookup_white_exact(value).to_vec()),
                    MetadataAtom::Text {
                        field: TextField::Black,
                        value,
                        mode: chessdb::text::TextMatch::Exact,
                    } => sets.push(idx.lookup_black_exact(value).to_vec()),
                    MetadataAtom::Text {
                        field: TextField::Event,
                        value,
                        mode: chessdb::text::TextMatch::Exact,
                    } => sets.push(idx.lookup_event_exact(value).to_vec()),
                    MetadataAtom::Text {
                        field: TextField::Eco,
                        value,
                        mode: chessdb::text::TextMatch::Exact,
                    } => sets.push(idx.lookup_eco_exact(value).to_vec()),
                    MetadataAtom::Number {
                        field: chessdb::metadata::NumberField::Year,
                        min,
                        max,
                    } => {
                        let lo = min.unwrap_or(0);
                        let hi = max.unwrap_or(u32::MAX);
                        sets.push(idx.lookup_year_range(lo, hi));
                    }
                    MetadataAtom::Rating {
                        side: chessdb::metadata::PlayerSide::White,
                        kind: chessdb::metadata::RatingKind::ELO,
                        min,
                        max,
                    } => {
                        let lo = min.unwrap_or(0);
                        let hi = max.unwrap_or(u32::MAX);
                        sets.push(idx.lookup_white_elo_range(lo, hi));
                    }
                    MetadataAtom::Rating {
                        side: chessdb::metadata::PlayerSide::Black,
                        kind: chessdb::metadata::RatingKind::ELO,
                        min,
                        max,
                    } => {
                        let lo = min.unwrap_or(0);
                        let hi = max.unwrap_or(u32::MAX);
                        sets.push(idx.lookup_black_elo_range(lo, hi));
                    }
                    _ => {}
                }
            }
        }

        if sets.is_empty() {
            return None;
        }

        for v in &mut sets {
            v.sort_unstable();
            v.dedup();
        }
        sets.sort_by_key(Vec::len);

        let mut acc = sets.remove(0);
        for s in sets {
            let mut next = Vec::new();
            let (mut i, mut j) = (0, 0);
            while i < acc.len() && j < s.len() {
                match acc[i].cmp(&s[j]) {
                    std::cmp::Ordering::Less => i += 1,
                    std::cmp::Ordering::Greater => j += 1,
                    std::cmp::Ordering::Equal => {
                        next.push(acc[i]);
                        i += 1;
                        j += 1;
                    }
                }
            }
            acc = next;
            if acc.is_empty() {
                break;
            }
        }
        Some(acc)
    }

    fn evaluate_record_with_plan(
        &self,
        rec: &IndexedPgnRecord,
        plan: &ReplayPlan,
        state: &mut ReplayState<'_>,
        scratch: &mut String,
        cancel: Cancellation<'_>,
    ) -> Result<(Truth, Vec<Witness>), Error> {
        self.check_cancel(cancel)?;

        if !plan.needs_replay() {
            state.reset();
            let (truth, witnesses) = state.finish(rec, scratch).map_err(Error::from)?;
            return Ok((truth, witnesses.to_vec()));
        }

        if let Some(decided) = plan.header_decision(rec, scratch)
            && !decided
        {
            return Ok((Truth::No, Vec::new()));
        }

        state.reset();
        let labels = MoveLabels::new(&rec.start_board);
        if rec.line_materialized {
            let mut path = Vec::new();
            walk_line_for_replay(
                rec.id,
                &rec.playable.game.line,
                QueryBoard::new(rec.start_board),
                0,
                labels,
                &mut path,
                state,
                self.cancel,
                cancel,
            )?;
        } else if !state.needs_variations() || rec.variations.is_empty() {
            walk_mainline_words_for_replay(
                rec.id,
                &rec.mainline_words,
                rec.start_board,
                labels,
                state,
                self.cancel,
                cancel,
            )?;
        } else {
            let playable = self.materialize_playable(rec)?;
            let mut path = Vec::new();
            walk_line_for_replay(
                rec.id,
                &playable.game.line,
                QueryBoard::new(rec.start_board),
                0,
                labels,
                &mut path,
                state,
                self.cancel,
                cancel,
            )?;
        }
        let (truth, witnesses) = state.finish(rec, scratch).map_err(Error::from)?;
        Ok((truth, witnesses.to_vec()))
    }

    fn first_mainline_occurrence(
        &self,
        rec: &IndexedPgnRecord,
        probe: &ExactPositionProbe,
    ) -> Result<Option<(u32, Option<u16>)>, Error> {
        let words = &rec.mainline_words;
        let mut board = rec.start_board;
        let mut start_ply = 0usize;

        if let Some((stride, anchors)) = self.board96_anchors.get(rec.id.0 as usize) {
            let stride = (*stride).max(1) as usize;
            let mut best_ply = 0usize;
            let mut best_b96: Option<&[u8; BOARD96_SIZE]> = None;
            for (idx, b96) in anchors.iter().enumerate() {
                let ply_after = (idx + 1) * stride;
                if ply_after <= words.len() {
                    best_ply = ply_after;
                    best_b96 = Some(b96);
                }
            }
            if let Some(b96) = best_b96
                && let Ok(anchored_board) = Board::from_board96(b96)
            {
                let mut check_board = rec.start_board;
                let mut check_state = probe.state();
                let mut early_match = None;
                for (ply, &word) in words[..best_ply].iter().enumerate() {
                    match check_state.observe_board(&check_board) {
                        ExactProbeResult::Match => {
                            early_match = Some((ply as u32, Some(word)));
                            break;
                        }
                        ExactProbeResult::Impossible => return Ok(None),
                        ExactProbeResult::Continue => {}
                    }
                    check_state.advance_move(&check_board, word);
                    check_board.make_move_unchecked(Move::from_word(word));
                }
                if let Some(found) = early_match {
                    return Ok(Some(found));
                }
                board = anchored_board;
                start_ply = best_ply;
            }
        }

        let mut state = probe.state();
        for (ply, &word) in words[start_ply..].iter().enumerate() {
            let abs_ply = start_ply + ply;
            match state.observe_board(&board) {
                ExactProbeResult::Match => return Ok(Some((abs_ply as u32, Some(word)))),
                ExactProbeResult::Impossible => return Ok(None),
                ExactProbeResult::Continue => {}
            }
            state.advance_move(&board, word);
            board.make_move_unchecked(Move::from_word(word));
        }

        match state.observe_board(&board) {
            ExactProbeResult::Match => Ok(Some((words.len() as u32, None))),
            ExactProbeResult::Impossible | ExactProbeResult::Continue => Ok(None),
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn walk_mainline_words_for_replay(
    game_id: GameId,
    words: &[u16],
    board: Board,
    labels: MoveLabels,
    state: &mut ReplayState<'_>,
    session_cancel: &Cancel,
    call_cancel: Cancellation<'_>,
) -> Result<(), Error> {
    let mut board = QueryBoard::new(board);
    for (idx, &word) in words.iter().enumerate() {
        if idx & 63 == 0 {
            session_cancel.check()?;
            call_cancel.check().map_err(Error::from)?;
        }
        let endpoint = OccurrenceRef {
            game: game_id,
            variation: &[],
            ply: idx as u32,
            next: Some(word),
        };
        board
            .observe(state, labels, endpoint)
            .map_err(Error::from)?;
        board.advance(word);
    }
    let terminal = OccurrenceRef {
        game: game_id,
        variation: &[],
        ply: words.len() as u32,
        next: None,
    };
    board
        .observe(state, labels, terminal)
        .map_err(Error::from)?;
    Ok(())
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn walk_line_for_replay(
    game_id: GameId,
    line: &Line,
    mut board: QueryBoard,
    base_ply: u32,
    labels: MoveLabels,
    path: &mut Vec<u32>,
    state: &mut ReplayState<'_>,
    session_cancel: &Cancel,
    call_cancel: Cancellation<'_>,
) -> Result<(), Error> {
    let mut saved_prefix = Vec::new();

    for (idx, node) in line.moves.iter().enumerate() {
        if idx & 63 == 0 {
            session_cancel.check()?;
            call_cancel.check().map_err(Error::from)?;
        }
        let abs_ply = base_ply + (idx as u32);
        let endpoint = OccurrenceRef {
            game: game_id,
            variation: path.as_slice(),
            ply: abs_ply,
            next: Some(node.word),
        };
        board
            .observe(state, labels, endpoint)
            .map_err(Error::from)?;

        if state.needs_variations() && !node.alternatives.is_empty() {
            state.save_prefix(&mut saved_prefix);
            for (sib_ord, alt) in node.alternatives.iter().enumerate() {
                state.restore_prefix(&saved_prefix).map_err(Error::from)?;
                path.push(idx as u32);
                path.push(sib_ord as u32);
                let alt_endpoint = OccurrenceRef {
                    game: game_id,
                    variation: path.as_slice(),
                    ply: abs_ply,
                    next: alt.moves.first().map(|n| n.word),
                };
                state.branch_root(alt_endpoint).map_err(Error::from)?;
                walk_line_for_replay(
                    game_id,
                    alt,
                    board,
                    abs_ply,
                    labels,
                    path,
                    state,
                    session_cancel,
                    call_cancel,
                )?;
                path.pop();
                path.pop();
            }
            state.restore_prefix(&saved_prefix).map_err(Error::from)?;
        }

        board.advance(node.word);
    }

    let terminal_ply = base_ply + (line.moves.len() as u32);
    let terminal_ep = OccurrenceRef {
        game: game_id,
        variation: path.as_slice(),
        ply: terminal_ply,
        next: None,
    };
    board
        .observe(state, labels, terminal_ep)
        .map_err(Error::from)?;

    Ok(())
}

impl Database for PgnDatabase {
    type Error = Error;
    type Session<'a>
        = PgnSession<'a>
    where
        Self: 'a;

    fn read<T>(
        &self,
        cancel: &Cancel,
        operation: impl FnOnce(&Self::Session<'_>) -> Result<T, Self::Error>,
    ) -> Result<T, Self::Error> {
        cancel.check()?;
        let (snapshot, records, active_backing, metadata_index, board96_anchors) = {
            let guard = self.state.read().expect("state lock poisoned");
            (
                guard.snapshot,
                Arc::clone(&guard.records),
                Arc::clone(&guard.active_backing),
                Arc::clone(&guard.metadata_index),
                Arc::clone(&guard.board96_anchors),
            )
        };
        let session = PgnSession {
            snapshot,
            is_durable: self.storage.is_some(),
            records,
            active_backing,
            replay_config: self.replay_config.clone(),
            dialect: self.dialect.clone(),
            metadata_index,
            board96_anchors,
            cancel,
        };
        operation(&session)
    }
}

impl Session for PgnSession<'_> {
    type Error = Error;

    fn driver(&self) -> DriverDescriptor {
        DriverDescriptor::new("forceply", "pgnvault")
    }

    fn profiles(&self) -> &[SupportedProfile] {
        if self.is_durable {
            SUPPORTED_PROFILES_DURABLE
        } else {
            SUPPORTED_PROFILES_READONLY
        }
    }

    fn snapshot(&self) -> Snapshot {
        self.snapshot
    }

    fn consistency(&self) -> Consistency {
        Consistency::ImmutableSnapshot
    }

    fn identity_lifetime(&self) -> IdentityLifetime {
        IdentityLifetime::Snapshot
    }
}

impl DurableBatchWriter for PgnDatabase {
    fn max_batch_size(&self) -> Option<NonZeroUsize> {
        self.storage
            .as_ref()
            .and_then(|_| NonZeroUsize::new(10_000))
    }

    fn commit_batch(
        &self,
        expected: Snapshot,
        mutations: Vec<Mutation>,
        cancel: &Cancel,
    ) -> Result<CommitReceipt, Self::Error> {
        self.execute_durable_commit(expected, None, mutations, cancel)
    }
}

impl IdempotentBatchWriter for PgnDatabase {
    fn commit_idempotent(
        &self,
        expected: Snapshot,
        key: MutationKey,
        mutations: Vec<Mutation>,
        cancel: &Cancel,
    ) -> Result<CommitReceipt, Self::Error> {
        let req_sha = mutations_fingerprint_sha256(expected, &mutations);
        self.execute_durable_commit(expected, Some((key, req_sha)), mutations, cancel)
    }
}

impl RecordBrowse for PgnSession<'_> {
    fn supports_eligibility(&self, scope: Eligibility) -> bool {
        matches!(scope, Eligibility::Games | Eligibility::GamesAndAnalysis)
    }

    fn supports_browse_count(&self, scope: Eligibility) -> bool {
        self.supports_eligibility(scope)
    }

    fn browse(&self, scope: Eligibility, request: &PageRequest) -> Result<Page, Self::Error> {
        self.cancel.check()?;
        if !self.supports_eligibility(scope) {
            return Err(Error::Unsupported("eligibility scope"));
        }
        let query = Query::new(chessdb::query::Expr::True).with_eligibility(scope);
        let mut collector =
            PageCollector::new(self.snapshot(), &query, request).map_err(Error::from)?;
        for rec in self.records.iter().flatten() {
            self.cancel.check()?;
            if let Some(after) = collector.ordered_resume_after()
                && rec.id <= after
            {
                continue;
            }
            if scope.accepts(rec.playable.attributes.kind) {
                collector.push(rec.id, rec.as_ref()).map_err(Error::from)?;
                if collector.ordered_id_complete() {
                    break;
                }
            }
        }
        collector.finish().map_err(Error::from)
    }
}

impl RecordRead for PgnSession<'_> {
    type Scratch = ();
    type Coverage = PgnCoverage;

    fn read_record(
        &self,
        id: GameId,
        _scratch: &mut Self::Scratch,
    ) -> Result<ReadRecord<Self::Coverage>, Self::Error> {
        self.cancel.check()?;
        let rec = self.record_by_id(id)?;
        let record = self.materialize_playable(rec)?;
        Ok(ReadRecord {
            record,
            coverage: rec.coverage,
            state: RecordState::Active,
        })
    }
}

impl BorrowedHeader for PgnSession<'_> {
    type Header<'a>
        = &'a IndexedPgnRecord
    where
        Self: 'a;

    fn borrowed_header(&self, id: GameId) -> Result<Self::Header<'_>, Self::Error> {
        self.cancel.check()?;
        self.record_by_id(id)
    }
}

impl BorrowedMainline for PgnSession<'_> {
    type Scratch = ();
    type Mainline<'a>
        = PgnMainlineView<'a>
    where
        Self: 'a;

    fn borrowed_mainline<'a>(
        &'a self,
        id: GameId,
        _scratch: &'a mut Self::Scratch,
    ) -> Result<Self::Mainline<'a>, Self::Error> {
        self.cancel.check()?;
        let rec = self.record_by_id(id)?;
        Ok(PgnMainlineView {
            start: rec.start_board,
            words: &rec.mainline_words,
        })
    }
}

impl BorrowedVariations for PgnSession<'_> {
    type Scratch = ();

    fn visit_variations<V>(
        &self,
        id: GameId,
        _scratch: &mut Self::Scratch,
        mut visit: impl FnMut(&[u32], VariationLine<'_>) -> Result<(), V>,
    ) -> Result<(), VisitError<Self::Error, V>> {
        self.cancel.check().map_err(VisitError::Driver)?;
        let rec = self.record_by_id(id).map_err(VisitError::Driver)?;
        for (path, words) in &rec.variations {
            self.cancel.check().map_err(VisitError::Driver)?;
            visit(path.as_slice(), VariationLine::from_words(words))
                .map_err(VisitError::Visitor)?;
        }
        Ok(())
    }
}

impl QueryPages for PgnSession<'_> {
    fn capabilities(&self) -> impl chessdb::query::Capabilities + '_ {
        PgnCapabilities
    }

    fn page(
        &self,
        query: &Query,
        request: &PageRequest,
        cancel: Cancellation<'_>,
    ) -> Result<Page, Self::Error> {
        self.check_cancel(cancel)?;
        let caps = PgnCapabilities;
        let plan = ReplayPlan::new(query, &caps).map_err(Error::from)?;
        let mut collector =
            PageCollector::new(self.snapshot(), query, request).map_err(Error::from)?;
        let mut state = plan.state();
        let mut scratch = String::new();

        let candidates = self.candidate_ids_for_query(query);
        let eval_rec = |rec: &IndexedPgnRecord,
                        state: &mut ReplayState<'_>,
                        scratch: &mut String,
                        collector: &mut PageCollector<'_>|
         -> Result<bool, Error> {
            self.check_cancel(cancel)?;
            if !query.eligibility().accepts(rec.playable.attributes.kind) {
                return Ok(false);
            }
            if let Some(after) = collector.ordered_resume_after()
                && rec.id <= after
            {
                return Ok(false);
            }
            let (truth, _) = self.evaluate_record_with_plan(rec, &plan, state, scratch, cancel)?;
            if truth == Truth::Yes {
                collector.push(rec.id, rec).map_err(Error::from)?;
                if collector.ordered_id_complete() {
                    return Ok(true);
                }
            }
            Ok(false)
        };

        if let Some(ids) = candidates {
            for gid in ids {
                let Some(rec) = self
                    .records
                    .get(gid as usize)
                    .and_then(|o| o.as_ref())
                    .filter(|r| r.id.0 == gid)
                else {
                    continue;
                };
                if eval_rec(rec.as_ref(), &mut state, &mut scratch, &mut collector)? {
                    break;
                }
            }
        } else {
            for rec in self.records.iter().flatten() {
                if eval_rec(rec.as_ref(), &mut state, &mut scratch, &mut collector)? {
                    break;
                }
            }
        }

        collector.finish().map_err(Error::from)
    }
}

impl QueryWitnesses for PgnSession<'_> {
    fn witness_capabilities(&self) -> impl chessdb::query::Capabilities + '_ {
        PgnCapabilities
    }

    fn record_witnesses(
        &self,
        id: GameId,
        query: &Query,
        cancel: Cancellation<'_>,
    ) -> Result<Option<Vec<Witness>>, Self::Error> {
        self.check_cancel(cancel)?;
        let caps = PgnCapabilities;
        let plan = ReplayPlan::new(query, &caps).map_err(Error::from)?;
        let rec = self.record_by_id(id)?;
        if !query.eligibility().accepts(rec.playable.attributes.kind) {
            return Ok(None);
        }
        let mut state = plan.state();
        let mut scratch = String::new();
        let (truth, witnesses) =
            self.evaluate_record_with_plan(rec, &plan, &mut state, &mut scratch, cancel)?;
        if truth == Truth::Yes {
            Ok(Some(witnesses))
        } else {
            Ok(None)
        }
    }
}

impl SearchCount for PgnSession<'_> {
    fn query_count(&self, query: &Query) -> Result<u64, Self::Error> {
        self.cancel.check()?;
        let caps = PgnCapabilities;
        let plan = ReplayPlan::new(query, &caps).map_err(Error::from)?;
        let mut state = plan.state();
        let mut scratch = String::new();
        let mut count = MatchCount::default();

        if let Some(ids) = self.candidate_ids_for_query(query) {
            for gid in ids {
                let Some(rec) = self
                    .records
                    .get(gid as usize)
                    .and_then(|o| o.as_ref())
                    .filter(|r| r.id.0 == gid)
                else {
                    continue;
                };
                self.cancel.check()?;
                if !query.eligibility().accepts(rec.playable.attributes.kind) {
                    continue;
                }
                let (truth, _) = self.evaluate_record_with_plan(
                    rec,
                    &plan,
                    &mut state,
                    &mut scratch,
                    Cancellation::default(),
                )?;
                if truth == Truth::Yes {
                    count.observe().map_err(Error::from)?;
                }
            }
        } else {
            for rec in self.records.iter().flatten() {
                self.cancel.check()?;
                if !query.eligibility().accepts(rec.playable.attributes.kind) {
                    continue;
                }
                let (truth, _) = self.evaluate_record_with_plan(
                    rec,
                    &plan,
                    &mut state,
                    &mut scratch,
                    Cancellation::default(),
                )?;
                if truth == Truth::Yes {
                    count.observe().map_err(Error::from)?;
                }
            }
        }
        Ok(count.total())
    }
}

impl OpeningStatisticsTrait for PgnSession<'_> {
    fn opening_statistics(
        &self,
        query: &Query,
        target: &ExactPosition,
    ) -> Result<OpeningStatistics, Self::Error> {
        self.cancel.check()?;
        let caps = PgnCapabilities;
        let req = PageRequest::count_only();
        let mut collector = ExplorerCollector::new_mode(
            self.snapshot(),
            query,
            target,
            &req,
            &caps,
            ExplorerOutput::Statistics,
        )
        .map_err(Error::from)?;
        let probe = ExactPositionProbe::new(target);
        let mut scratch = String::new();

        for rec in self.records.iter().flatten() {
            self.cancel.check()?;
            if !query.eligibility().accepts(rec.playable.attributes.kind) {
                continue;
            }
            if !collector
                .matches_header(rec.as_ref(), &mut scratch)
                .map_err(Error::from)?
            {
                continue;
            }
            if let Some((ply, next)) = self.first_mainline_occurrence(rec.as_ref(), &probe)? {
                collector
                    .push(rec.id, ply, next, rec.as_ref())
                    .map_err(Error::from)?;
            }
        }
        Ok(collector
            .finish()
            .map_err(Error::from)?
            .into_statistics(query, target))
    }
}

impl OpeningRowsTrait for PgnSession<'_> {
    fn opening_rows(
        &self,
        query: &Query,
        target: &ExactPosition,
        request: &PageRequest,
    ) -> Result<OpeningRows, Self::Error> {
        self.cancel.check()?;
        let caps = PgnCapabilities;
        let mut collector = ExplorerCollector::new_mode(
            self.snapshot(),
            query,
            target,
            request,
            &caps,
            ExplorerOutput::Rows,
        )
        .map_err(Error::from)?;
        let probe = ExactPositionProbe::new(target);
        let mut scratch = String::new();

        for rec in self.records.iter().flatten() {
            self.cancel.check()?;
            if !query.eligibility().accepts(rec.playable.attributes.kind) {
                continue;
            }
            if let Some(after) = collector.ordered_resume_after()
                && rec.id <= after
            {
                continue;
            }
            if !collector
                .matches_header(rec.as_ref(), &mut scratch)
                .map_err(Error::from)?
            {
                continue;
            }
            if let Some((ply, next)) = self.first_mainline_occurrence(rec.as_ref(), &probe)? {
                collector
                    .push(rec.id, ply, next, rec.as_ref())
                    .map_err(Error::from)?;
                if collector.ordered_id_complete() {
                    break;
                }
            }
        }
        Ok(collector.finish().map_err(Error::from)?.into_rows())
    }
}

impl OpeningCount for PgnSession<'_> {
    fn opening_count(&self, query: &Query, target: &ExactPosition) -> Result<u64, Self::Error> {
        let stats = self.opening_statistics(query, target)?;
        Ok(stats.total)
    }
}

impl PreparedOpeningExplorer for PgnSession<'_> {
    type Prepared = PreparedOpeningRows;

    fn prepare_opening(
        &self,
        query: &Query,
        target: &ExactPosition,
        limits: OpeningPreparationLimits,
    ) -> Result<Self::Prepared, Self::Error> {
        self.cancel.check()?;
        let caps = PgnCapabilities;
        let (mut builder, metadata) = PreparedOpeningRowsBuilder::with_metadata(
            self.snapshot(),
            query,
            target,
            limits,
            &caps,
        )
        .map_err(Error::from)?;
        let probe = ExactPositionProbe::new(target);
        let mut scratch = String::new();

        for rec in self.records.iter().flatten() {
            self.cancel.check()?;
            if !query.eligibility().accepts(rec.playable.attributes.kind) {
                continue;
            }
            if metadata
                .evaluate(rec.as_ref(), &mut scratch)
                .map_err(Error::from)?
                != Truth::Yes
            {
                continue;
            }
            if let Some((ply, next)) = self.first_mainline_occurrence(rec.as_ref(), &probe)? {
                builder
                    .push(ExplorerRow {
                        id: rec.id,
                        ply,
                        next,
                    })
                    .map_err(Error::from)?;
            }
        }

        Ok(builder.finish())
    }

    fn prepared_opening_count(&self, prepared: &Self::Prepared) -> Result<u64, Self::Error> {
        let cancel_fn = || self.cancel.check().is_err();
        prepared
            .count(self.snapshot(), Cancellation(Some(&cancel_fn)))
            .map_err(Error::from)
    }

    fn prepared_opening_statistics(
        &self,
        prepared: &Self::Prepared,
    ) -> Result<OpeningStatistics, Self::Error> {
        let cancel_fn = || self.cancel.check().is_err();
        let caps = PgnCapabilities;
        prepared
            .statistics(
                self.snapshot(),
                &caps,
                Cancellation(Some(&cancel_fn)),
                |id, stats| {
                    let rec = self
                        .record_by_id(id)
                        .map_err(|_| QueryError::Backend("missing id"))?;
                    stats.observe(rec)
                },
            )
            .map_err(Error::from)
    }

    fn prepared_opening_rows(
        &self,
        prepared: &Self::Prepared,
        query: &Query,
        target: &ExactPosition,
        request: &PageRequest,
    ) -> Result<OpeningRows, Self::Error> {
        let cancel_fn = || self.cancel.check().is_err();
        let caps = PgnCapabilities;
        prepared
            .rows(
                self.snapshot(),
                query,
                target,
                request,
                &caps,
                Cancellation(Some(&cancel_fn)),
                |id, sort| {
                    let rec = self
                        .record_by_id(id)
                        .map_err(|_| QueryError::Backend("missing id"))?;
                    sort.key(id, rec)
                },
            )
            .map_err(Error::from)
    }
}

/// Convenience helper for converting a [`PlayableRecord`] from `PgnSession` (re-exported for callers).
pub type DriverPlayableRecord = PlayableRecord;

pub use interchange::{
    PgnInterchangeConfig, StarResultMapping, read_movetext_game, read_movetext_game_with_dialect,
    read_movetext_game_with_dialect_and_castling_notation, read_pgn_games, read_pgn_games_bytes,
    read_pgn_games_bytes_with_castling_notation, read_pgn_games_bytes_with_dialect,
    read_pgn_games_bytes_with_dialect_and_castling_notation, read_pgn_games_with_castling_notation,
    read_pgn_games_with_dialect, read_pgn_games_with_dialect_and_castling_notation, write_pgn_game,
    write_pgn_header, write_pgn_movetext,
};

pub use disk_index::{
    DiskIndexBuildStats, DiskIndexConfig, DiskIndexError, DiskIndexedPgnDatabase,
    DiskIndexedPgnSession, HotTreeEntry, build_disk_index, build_disk_index_with_dialect,
    default_sidecar_path, position_key_from_board, position_key_from_exact,
    replay_config_fingerprint, replay_config_fingerprint_with_dialect,
};
