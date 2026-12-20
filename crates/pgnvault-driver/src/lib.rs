//! ForcePly-native direct PGN `ChessDB` driver (`N11`, profiles `Q0`–`Q3`).
//!
//! Implements `chessdb =0.5.0` read, query, annotation, opening-explorer, and
//! prepared-opening-explorer contracts directly over `pgnvault-core` and
//! `chessdb-exec =0.5.0` with `#![forbid(unsafe_code)]` and zero `cbvault` dependency.

#![forbid(unsafe_code)]

pub mod record_map;

use std::collections::{BTreeMap, HashMap};
use std::num::NonZeroUsize;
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
use chessdb::record::records::PlayableRecord;
use chessdb::record::records::RecordAttributes;
use chessdb::record::{Cancel, Error, Game, Line};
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
use pgnvault_core::replay::ReplayConfig;
use pgnvault_core::scan::RecordSpan;
use pgnvault_core::scan::scan_partition;

pub use chessdb;
pub use chessdb_exec;
pub use gigachess;
pub use pgnvault_core;
pub use record_map::{IndexedPgnRecord, PgnCoverage, PgnMainlineView};

const SUPPORTED_PROFILES: &[SupportedProfile] = &[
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

/// Capabilities advertised by [`PgnSession`] for `Q0`–`Q3` queries.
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
}

impl InMemoryMetadataIndex {
    pub fn build(records: &[IndexedPgnRecord]) -> Self {
        let mut white_exact: HashMap<String, Vec<u64>> = HashMap::new();
        let mut black_exact: HashMap<String, Vec<u64>> = HashMap::new();
        let mut event_exact: HashMap<String, Vec<u64>> = HashMap::new();
        let mut eco_exact: BTreeMap<String, Vec<u64>> = BTreeMap::new();
        let mut year: BTreeMap<u32, Vec<u64>> = BTreeMap::new();
        let mut white_elo: BTreeMap<u32, Vec<u64>> = BTreeMap::new();
        let mut black_elo: BTreeMap<u32, Vec<u64>> = BTreeMap::new();

        for rec in records {
            let gid = rec.id.0;
            if let Fact::Value(w) = rec.text(TextField::White) {
                white_exact.entry(w.to_owned()).or_default().push(gid);
            }
            if let Fact::Value(b) = rec.text(TextField::Black) {
                black_exact.entry(b.to_owned()).or_default().push(gid);
            }
            if let Fact::Value(ev) = rec.text(TextField::Event) {
                event_exact.entry(ev.to_owned()).or_default().push(gid);
            }
            if let Fact::Value(eco) = rec.text(TextField::Eco) {
                eco_exact.entry(eco.to_owned()).or_default().push(gid);
            }
            if let Fact::Value(y) = rec.number(NumberField::Year) {
                year.entry(y).or_default().push(gid);
            }
            if let Fact::Value(elo) = rec.rating(PlayerSide::White, RatingKind::ELO) {
                white_elo.entry(elo).or_default().push(gid);
            }
            if let Fact::Value(elo) = rec.rating(PlayerSide::Black, RatingKind::ELO) {
                black_elo.entry(elo).or_default().push(gid);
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
        }
    }

    pub fn lookup_white_exact(&self, name: &str) -> &[u64] {
        self.white_exact.get(name).map_or(&[], Vec::as_slice)
    }

    pub fn lookup_black_exact(&self, name: &str) -> &[u64] {
        self.black_exact.get(name).map_or(&[], Vec::as_slice)
    }

    pub fn lookup_event_exact(&self, event: &str) -> &[u64] {
        self.event_exact.get(event).map_or(&[], Vec::as_slice)
    }

    pub fn lookup_eco_exact(&self, eco: &str) -> &[u64] {
        self.eco_exact.get(eco).map_or(&[], Vec::as_slice)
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
struct IdempotencyEntry {
    request_fingerprint: [u8; 16],
    receipt: CommitReceipt,
}

/// Direct PGN `ChessDB` database handle (`N11`) with atomic in-memory batch
/// mutations (`DurableBatchWriter` / `IdempotentBatchWriter`).
#[derive(Clone, Debug)]
struct DatabaseState {
    snapshot: Snapshot,
    records: Arc<Vec<IndexedPgnRecord>>,
    metadata_index: Arc<InMemoryMetadataIndex>,
    /// Sparse/dense mainline `Board96` anchors indexed by `game_id` (empty when `Compact`).
    /// Each entry is `(ply_stride, boards)` where `boards[i]` is the `Board96` after
    /// `(i + 1) * ply_stride` plies (for `FullSnapshots`, `ply_stride == 1`).
    board96_anchors: Arc<Vec<(u16, Vec<[u8; BOARD96_SIZE]>)>>,
    /// Logical tombstones for deleted `GameId`s so existing IDs stay stable.
    deleted_ids: std::collections::HashSet<u64>,
    /// Ordered in-memory games added via `Mutation::Insert` / `Mutation::InsertRecord`.
    inserted_games: Vec<(u64, chessdb::record::Game)>,
}

/// Direct PGN `ChessDB` database handle (`N11`) with atomic in-memory batch
/// mutations (`DurableBatchWriter` / `IdempotentBatchWriter`).
#[derive(Clone, Debug)]
pub struct PgnDatabase {
    source: Arc<[u8]>,
    snapshot_policy: SnapshotPolicy,
    state: Arc<RwLock<DatabaseState>>,
    /// Idempotency receipt table keyed by `MutationKey`.
    idempotency_log: Arc<RwLock<HashMap<MutationKey, IdempotencyEntry>>>,
}

fn build_anchors_for_records(
    records: &[IndexedPgnRecord],
    policy: SnapshotPolicy,
) -> Arc<Vec<(u16, Vec<[u8; BOARD96_SIZE]>)>> {
    let stride: u16 = match policy {
        SnapshotPolicy::Compact => return Arc::new(Vec::new()),
        SnapshotPolicy::Checkpointed { every_plies } => every_plies.max(1),
        SnapshotPolicy::FullSnapshots => 1,
    };
    let stride_usize = stride as usize;
    let mut out = Vec::with_capacity(records.len());
    for rec in records {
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

impl PgnDatabase {
    /// Open an immutable in-memory PGN snapshot with generation `1` using [`ReplayConfig`].
    ///
    /// Maps `config.materialize_ply_board96 == false` to [`SnapshotPolicy::Compact`] and
    /// `true` to [`SnapshotPolicy::FullSnapshots`] for backwards compatibility.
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

    /// Open an immutable in-memory PGN snapshot with explicit [`DriverIngestConfig`] and
    /// generation `1`.
    pub fn from_bytes_with_config(
        bytes: impl Into<Vec<u8>>,
        config: DriverIngestConfig,
    ) -> Result<Self, Error> {
        Self::from_bytes_with_ingest(bytes, config, 1)
    }

    /// Open an immutable in-memory PGN snapshot with an explicit generation number
    /// (useful for snapshot-drift / `StaleCursor` verification).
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

    /// Open an immutable in-memory PGN snapshot with explicit [`DriverIngestConfig`] and
    /// generation number.
    pub fn from_bytes_with_ingest(
        bytes: impl Into<Vec<u8>>,
        ingest: DriverIngestConfig,
        generation: u64,
    ) -> Result<Self, Error> {
        let config = ingest.replay;
        let policy = ingest.snapshot_policy;
        let vec = bytes.into();
        let source_hash = fingerprint_128(&vec);

        // Zero-pre-scan speculative parallel ingest for large corpora:
        // partitions and builds indexed records per worker, keeping slices cache-hot.
        let workers = std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(1);
        if workers > 1
            && config.parse_options.cancel.is_none()
            && let Some(splits) = find_speculative_game_splits(&vec, workers)
        {
            let vec_ref = vec.as_slice();
            let cfg_ref = &config;
            let num_chunks = splits.len() - 1;
            let mut chunks_out: Vec<Result<(bool, Vec<IndexedPgnRecord>), Error>> =
                Vec::with_capacity(num_chunks);
            std::thread::scope(|s| {
                let mut handles = Vec::with_capacity(num_chunks);
                for w in splits.windows(2) {
                    let start_off = w[0];
                    let chunk_slice = &vec_ref[w[0]..w[1]];
                    handles.push(s.spawn(move || {
                        let (part, prep) = scan_partition(chunk_slice, &cfg_ref.parse_options);
                        let clean = prep.diagnostics.is_empty()
                            && prep.error_records == 0
                            && prep.incomplete_records == 0
                            && prep.decoder_verified
                            && !prep.cancelled
                            && !prep.observer_stopped;
                        if !clean {
                            return Ok((false, Vec::new()));
                        }
                        let mut local = Vec::with_capacity(part.records.len());
                        for mut span in part.records {
                            let rslice = &chunk_slice[span.trimmed_range.start as usize
                                ..span.trimmed_range.end as usize];
                            span.preceding_gap = ByteSpan::new(
                                start_off as u64 + span.preceding_gap.start,
                                start_off as u64 + span.preceding_gap.end,
                            );
                            span.trimmed_range = ByteSpan::new(
                                start_off as u64 + span.trimmed_range.start,
                                start_off as u64 + span.trimmed_range.end,
                            );
                            local.push(record_map::build_indexed_record(rslice, span, cfg_ref)?);
                        }
                        Ok::<_, Error>((true, local))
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
                    Ok((true, v)) => total_recs += v.len(),
                    Ok((false, _)) => {
                        all_clean = false;
                        break;
                    }
                    Err(_) => {
                        all_clean = false;
                        break;
                    }
                }
            }
            if all_clean {
                let mut merged = Vec::with_capacity(total_recs);
                let mut next_id = 0u64;
                for r in chunks_out {
                    let (_, chunk_recs) = r?;
                    for mut rec in chunk_recs {
                        rec.id = GameId(next_id);
                        rec.span.id = RecordId(next_id);
                        next_id += 1;
                        merged.push(rec);
                    }
                }
                let metadata_index = Arc::new(InMemoryMetadataIndex::build(&merged));
                let board96_anchors = build_anchors_for_records(&merged, policy);
                return Ok(Self {
                    source: Arc::from(vec.into_boxed_slice()),
                    snapshot_policy: policy,
                    state: Arc::new(RwLock::new(DatabaseState {
                        snapshot: Snapshot {
                            source: source_hash,
                            generation,
                        },
                        records: Arc::new(merged),
                        metadata_index,
                        board96_anchors,
                        deleted_ids: std::collections::HashSet::new(),
                        inserted_games: Vec::new(),
                    })),
                    idempotency_log: Arc::new(RwLock::new(HashMap::new())),
                });
            }
        }

        let (partition, report) = scan_partition(&vec, &config.parse_options);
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
            let vec_ref = vec.as_slice();
            let cfg_ref = &config;
            let mut chunks_out: Vec<Result<Vec<IndexedPgnRecord>, Error>> =
                Vec::with_capacity(workers);
            std::thread::scope(|s| {
                let mut handles = Vec::with_capacity(workers);
                for chunk in partition.records.chunks(chunk_size) {
                    handles.push(s.spawn(move || {
                        let mut local = Vec::with_capacity(chunk.len());
                        for &span in chunk {
                            let slice = &vec_ref[span.trimmed_range.start as usize
                                ..span.trimmed_range.end as usize];
                            local.push(record_map::build_indexed_record(slice, span, cfg_ref)?);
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
                let slice =
                    &vec[span.trimmed_range.start as usize..span.trimmed_range.end as usize];
                out.push(record_map::build_indexed_record(slice, span, &config)?);
            }
            out
        };

        let metadata_index = Arc::new(InMemoryMetadataIndex::build(&records));
        let board96_anchors = build_anchors_for_records(&records, policy);
        Ok(Self {
            source: Arc::from(vec.into_boxed_slice()),
            snapshot_policy: policy,
            state: Arc::new(RwLock::new(DatabaseState {
                snapshot: Snapshot {
                    source: source_hash,
                    generation,
                },
                records: Arc::new(records),
                metadata_index,
                board96_anchors,
                deleted_ids: std::collections::HashSet::new(),
                inserted_games: Vec::new(),
            })),
            idempotency_log: Arc::new(RwLock::new(HashMap::new())),
        })
    }

    /// Number of indexed playable records in this snapshot.
    pub fn len(&self) -> usize {
        self.state.read().map_or(0, |s| s.records.len())
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Access the verbatim source bytes of this snapshot.
    pub fn source_bytes(&self) -> &[u8] {
        &self.source
    }

    /// Load a [`PgnDatabase`] from any [`std::io::Read`] stream, returning both the
    /// database handle and an [`ImportReport`] recording committed record count and snapshot.
    pub fn from_reader<R: std::io::Read>(
        mut reader: R,
        ingest: DriverIngestConfig,
    ) -> Result<(Self, ImportReport), Error> {
        let mut buf = Vec::new();
        reader
            .read_to_end(&mut buf)
            .map_err(|e| Error::Invalid(format!("failed reading PGN stream: {e}")))?;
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
    /// using [`pgnvault_core::writer::PassthroughWriter`] without mutating `source_bytes`.
    pub fn export_passthrough_for_snapshot(&self, expected: Snapshot) -> Result<Vec<u8>, Error> {
        let state = self
            .state
            .read()
            .map_err(|_| Error::Corrupt("state lock poisoned".into()))?;
        if expected != state.snapshot {
            return Err(Error::Conflict);
        }
        let mut out = Vec::new();
        let src = self.source.as_ref();
        for rec in state
            .records
            .iter()
            .filter(|r| !state.deleted_ids.contains(&r.id.0))
        {
            let start = rec.span.trimmed_range.start as usize;
            let end_idx = (rec.span.trimmed_range.end as usize).min(src.len());
            if start < end_idx {
                if !out.is_empty() {
                    out.extend_from_slice(b"\n\n");
                }
                out.extend_from_slice(&src[start..end_idx]);
            }
        }
        for (gid, game) in state
            .inserted_games
            .iter()
            .filter(|(gid, _)| !state.deleted_ids.contains(gid))
        {
            let _ = gid;
            let formatted = format_game_as_pgn(game);
            if !out.is_empty() {
                out.extend_from_slice(b"\n\n");
            }
            out.extend_from_slice(formatted.as_bytes());
        }
        Ok(out)
    }

    /// Export active (non-tombstoned) PGN records bound to `expected` snapshot
    /// using [`pgnvault_core::writer::CanonicalWriter`] without mutating `source_bytes`.
    pub fn export_canonical_for_snapshot(
        &self,
        expected: Snapshot,
        config: pgnvault_core::writer::CanonicalWriterConfig,
    ) -> Result<Vec<u8>, Error> {
        use pgnvault_core::policy::RecordId;
        use pgnvault_core::replay::ReplayConfig;
        use pgnvault_core::writer::CanonicalWriter;

        let state = self
            .state
            .read()
            .map_err(|_| Error::Corrupt("state lock poisoned".into()))?;
        if expected != state.snapshot {
            return Err(Error::Conflict);
        }
        let writer = CanonicalWriter::new(config);
        let replay_cfg = ReplayConfig::default();
        let mut out = Vec::new();
        let src = self.source.as_ref();
        for rec in state
            .records
            .iter()
            .filter(|r| !state.deleted_ids.contains(&r.id.0))
        {
            let start = rec.span.trimmed_range.start as usize;
            let end_idx = (rec.span.trimmed_range.end as usize).min(src.len());
            if start < end_idx {
                if !out.is_empty() {
                    out.extend_from_slice(b"\n\n");
                }
                writer
                    .write_record_from_source(
                        &src[start..end_idx],
                        rec.span.trimmed_range.start,
                        RecordId(rec.id.0),
                        &replay_cfg,
                        &mut out,
                    )
                    .map_err(|e| Error::Corrupt(format!("canonical export failed: {e}")))?;
            }
        }
        for (gid, game) in state
            .inserted_games
            .iter()
            .filter(|(gid, _)| !state.deleted_ids.contains(gid))
        {
            let formatted = format_game_as_pgn(game);
            if !out.is_empty() {
                out.extend_from_slice(b"\n\n");
            }
            let bytes = formatted.as_bytes();
            if writer
                .write_record_from_source(bytes, 0, RecordId(*gid), &replay_cfg, &mut out)
                .is_err()
            {
                out.extend_from_slice(bytes);
            }
        }
        Ok(out)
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

    /// Total number of `Board96` checkpoint anchors stored across all games.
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
}

/// Scoped read session over a [`PgnDatabase`].
pub struct PgnSession<'a> {
    db: &'a PgnDatabase,
    records: Arc<Vec<IndexedPgnRecord>>,
    deleted_ids: std::collections::HashSet<u64>,
    cancel: &'a Cancel,
}

impl<'a> PgnSession<'a> {
    fn check_cancel(&self, extra: Cancellation<'_>) -> Result<(), Error> {
        self.cancel.check()?;
        extra.check().map_err(Error::from)?;
        Ok(())
    }

    fn record_by_id(&self, id: GameId) -> Result<&IndexedPgnRecord, Error> {
        if self.deleted_ids.contains(&id.0) {
            return Err(Error::NotFound);
        }
        let idx = usize::try_from(id.0).map_err(|_| Error::NotFound)?;
        self.records
            .get(idx)
            .filter(|r| r.id == id)
            .ok_or(Error::NotFound)
    }

    /// Compute a conservative sorted candidate `GameId` set using `InMemoryMetadataIndex`
    /// for top-level metadata atoms or `AND`-conjunctions containing metadata atoms.
    /// Returns `None` when full record scan is required (preserving exact parity).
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

        // Only prune for ordered ID queries without custom sort
        if query.sort() != chessdb::query::Sort::Id {
            return None;
        }

        let mut atoms = Vec::new();
        collect_atoms(query.expression(), &mut atoms);
        if atoms.is_empty() {
            return None;
        }

        let idx = self.db.metadata_index();
        let mut sets: Vec<Vec<u64>> = Vec::new();
        for atom in atoms {
            if let RecordAtom::Metadata(meta) = atom {
                match meta {
                    MetadataAtom::Text {
                        field: TextField::White,
                        value,
                        mode: chessdb::text::TextMatch::Exact,
                    } => {
                        sets.push(idx.lookup_white_exact(value).to_vec());
                    }
                    MetadataAtom::Text {
                        field: TextField::Black,
                        value,
                        mode: chessdb::text::TextMatch::Exact,
                    } => {
                        sets.push(idx.lookup_black_exact(value).to_vec());
                    }
                    MetadataAtom::Text {
                        field: TextField::Event,
                        value,
                        mode: chessdb::text::TextMatch::Exact,
                    } => {
                        sets.push(idx.lookup_event_exact(value).to_vec());
                    }
                    MetadataAtom::Text {
                        field: TextField::Eco,
                        value,
                        mode: chessdb::text::TextMatch::Exact,
                    } => {
                        sets.push(idx.lookup_eco_exact(value).to_vec());
                    }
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

    /// Walk a record's mainline (and variations if required by `state.needs_variations()`)
    /// feeding positions into `chessdb-exec`'s [`ReplayState`].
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

        // Fast header-only short-circuit when metadata alone decides the record
        if let Some(decided) = plan.header_decision(rec, scratch)
            && !decided
        {
            return Ok((Truth::No, Vec::new()));
        }

        state.reset();
        let labels = MoveLabels::new(&rec.start_board);
        let mut path = Vec::new();
        walk_line_for_replay(
            rec.id,
            &rec.playable.game.line,
            rec.start_board,
            0,
            labels,
            &mut path,
            state,
            self.cancel,
            cancel,
        )?;
        let (truth, witnesses) = state.finish(rec, scratch).map_err(Error::from)?;
        Ok((truth, witnesses.to_vec()))
    }

    /// Find the first mainline occurrence of `target` in `rec` using `ExactPositionProbe`.
    /// When `Board96` anchors are available for `rec`, skips ahead to the nearest
    /// anchor at or before `target` (preserving exact `ExactProbeResult` state).
    fn first_mainline_occurrence(
        &self,
        rec: &IndexedPgnRecord,
        probe: &ExactPositionProbe,
    ) -> Result<Option<(u32, Option<u16>)>, Error> {
        let words = &rec.mainline_words;
        let mut board = rec.start_board;
        let mut start_ply = 0usize;

        let anchor_entry = self
            .db
            .state
            .read()
            .ok()
            .and_then(|g| g.board96_anchors.get(rec.id.0 as usize).cloned());
        if let Some((stride, anchors)) = anchor_entry {
            let stride = stride.max(1) as usize;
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
                // Verify whether the target can match strictly before `best_ply` via fast
                // anchor skip: only jump when `best_ply > 0` and `probe` is not already
                // satisfied at `start_board` or earlier plies.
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
fn walk_line_for_replay(
    game_id: GameId,
    line: &Line,
    mut board: Board,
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
        state
            .observe_native(&board, labels, endpoint)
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

        board.make_move_unchecked(Move::from_word(node.word));
    }

    // Observe terminal board of this line (`next: None`)
    let terminal_ply = base_ply + (line.moves.len() as u32);
    let terminal_ep = OccurrenceRef {
        game: game_id,
        variation: path.as_slice(),
        ply: terminal_ply,
        next: None,
    };
    state
        .observe_native(&board, labels, terminal_ep)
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
        let (records, deleted_ids) = {
            let guard = self.state.read().expect("state lock poisoned");
            (Arc::clone(&guard.records), guard.deleted_ids.clone())
        };
        let session = PgnSession {
            db: self,
            records,
            deleted_ids,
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
        SUPPORTED_PROFILES
    }

    fn snapshot(&self) -> Snapshot {
        self.db.snapshot()
    }

    fn consistency(&self) -> Consistency {
        Consistency::ImmutableSnapshot
    }

    fn identity_lifetime(&self) -> IdentityLifetime {
        IdentityLifetime::Snapshot
    }
}

fn mutations_fingerprint(expected: Snapshot, mutations: &[Mutation]) -> [u8; 16] {
    let mut hash: u128 = 0x6c62272e07bb0142_62b821756295c58d;
    const PRIME: u128 = 0x0000000001000000_000000000000013b;
    let mix = |h: &mut u128, bytes: &[u8]| {
        for &b in bytes {
            *h ^= u128::from(b);
            *h = h.wrapping_mul(PRIME);
        }
    };
    mix(&mut hash, &expected.source);
    mix(&mut hash, &expected.generation.to_le_bytes());
    mix(&mut hash, &(mutations.len() as u64).to_le_bytes());
    for m in mutations {
        match m {
            Mutation::Insert(g) => {
                mix(&mut hash, b"insert");
                mix(&mut hash, &g.header.id.0.to_le_bytes());
                mix(&mut hash, &(g.line.moves.len() as u64).to_le_bytes());
            }
            Mutation::Replace(g) => {
                mix(&mut hash, b"replace");
                mix(&mut hash, &g.header.id.0.to_le_bytes());
                mix(&mut hash, &(g.line.moves.len() as u64).to_le_bytes());
            }
            Mutation::InsertRecord(r) => {
                mix(&mut hash, b"insert_record");
                mix(&mut hash, &r.game.header.id.0.to_le_bytes());
                mix(&mut hash, &(r.game.line.moves.len() as u64).to_le_bytes());
            }
            Mutation::ReplaceRecord(r) => {
                mix(&mut hash, b"replace_record");
                mix(&mut hash, &r.game.header.id.0.to_le_bytes());
                mix(&mut hash, &(r.game.line.moves.len() as u64).to_le_bytes());
            }
            Mutation::Delete(gid) => {
                mix(&mut hash, b"delete");
                mix(&mut hash, &gid.0.to_le_bytes());
            }
            _ => {
                mix(&mut hash, b"other");
            }
        }
    }
    hash.to_le_bytes()
}

fn game_to_indexed_record(id: GameId, game: &chessdb::record::Game) -> IndexedPgnRecord {
    let start_board = match &game.start {
        chessdb::record::Start::Standard => Board::startpos(),
        chessdb::record::Start::Fen { fen, .. } => {
            gigachess::fen::parse_fen_with_variant(fen, gigachess::Variant::Standard)
                .unwrap_or_else(|_| Board::startpos())
        }
        _ => Board::startpos(),
    };
    let mainline_words: Vec<u16> = game.line.moves.iter().map(|n| n.word).collect();
    let game_copy = Game {
        header: chessdb::record::Header {
            id,
            ..game.header.clone()
        },
        start: game.start.clone(),
        line: game.line.clone(),
    };
    let attributes =
        RecordAttributes::authored(&game_copy).unwrap_or_else(|_| panic!("authored attributes"));
    let playable = PlayableRecord {
        game: game_copy,
        attributes,
    };
    IndexedPgnRecord {
        id,
        span: RecordSpan {
            id: RecordId(id.0),
            preceding_gap: ByteSpan::new(0, 0),
            trimmed_range: ByteSpan::new(0, 0),
            coverage: pgnvault_core::policy::CoverageLevel::StructuralOnly,
            status: pgnvault_core::policy::RecordStatus::Terminated(
                pgnvault_core::policy::GameTermination::Star,
            ),
        },
        playable,
        start_board,
        mainline_words,
        variations: Vec::new(),
        annotations: Vec::new(),
        coverage: PgnCoverage {
            observed: 0,
            text: 0,
            symbols: 0,
        },
    }
}

impl DurableBatchWriter for PgnDatabase {
    fn max_batch_size(&self) -> Option<NonZeroUsize> {
        NonZeroUsize::new(10_000)
    }

    fn commit_batch(
        &self,
        expected: Snapshot,
        mutations: Vec<Mutation>,
        cancel: &Cancel,
    ) -> Result<CommitReceipt, Self::Error> {
        cancel.check()?;
        if let Some(limit) = self.max_batch_size()
            && mutations.len() > limit.get()
        {
            return Err(Error::Invalid(format!(
                "batch size {} exceeds max_batch_size {}",
                mutations.len(),
                limit.get()
            )));
        }

        let mut state_guard = self
            .state
            .write()
            .map_err(|_| Error::Corrupt("state lock poisoned".into()))?;

        if expected != state_guard.snapshot {
            return Err(Error::Conflict);
        }

        let mut next_records = (*state_guard.records).clone();
        let mut deleted = state_guard.deleted_ids.clone();
        let mut inserted_games = state_guard.inserted_games.clone();
        let mut inserted = Vec::new();
        let mut next_id = next_records.len() as u64;

        for m in &mutations {
            cancel.check()?;
            match m {
                Mutation::Insert(g) => {
                    let gid = GameId(next_id);
                    next_id += 1;
                    next_records.push(game_to_indexed_record(gid, g));
                    inserted_games.push((gid.0, g.clone()));
                    inserted.push(gid);
                }
                Mutation::InsertRecord(r) => {
                    let gid = GameId(next_id);
                    next_id += 1;
                    let mut rec = game_to_indexed_record(gid, &r.game);
                    rec.playable.attributes = r.attributes.clone();
                    next_records.push(rec);
                    inserted_games.push((gid.0, r.game.clone()));
                    inserted.push(gid);
                }
                Mutation::Replace(g) => {
                    let idx = g.header.id.0 as usize;
                    if idx >= next_records.len() || deleted.contains(&g.header.id.0) {
                        return Err(Error::Invalid(format!(
                            "replace targets missing or deleted game {}",
                            g.header.id.0
                        )));
                    }
                    next_records[idx] = game_to_indexed_record(g.header.id, g);
                }
                Mutation::ReplaceRecord(r) => {
                    let gid = r.game.header.id;
                    let idx = gid.0 as usize;
                    if idx >= next_records.len() || deleted.contains(&gid.0) {
                        return Err(Error::Invalid(format!(
                            "replace_record targets missing or deleted game {}",
                            gid.0
                        )));
                    }
                    let mut rec = game_to_indexed_record(gid, &r.game);
                    rec.playable.attributes = r.attributes.clone();
                    next_records[idx] = rec;
                }
                Mutation::Delete(gid) => {
                    if (gid.0 as usize) >= next_records.len() || !deleted.insert(gid.0) {
                        return Err(Error::Invalid(format!(
                            "delete targets missing or already deleted game {}",
                            gid.0
                        )));
                    }
                }
                _ => return Err(Error::Invalid("unsupported mutation variant".into())),
            }
        }

        let new_gen = state_guard.snapshot.generation.saturating_add(1);
        let new_snapshot = Snapshot {
            source: state_guard.snapshot.source,
            generation: new_gen,
        };
        let new_index = Arc::new(InMemoryMetadataIndex::build(&next_records));
        let new_anchors = build_anchors_for_records(&next_records, self.snapshot_policy);

        state_guard.snapshot = new_snapshot;
        state_guard.records = Arc::new(next_records);
        state_guard.metadata_index = new_index;
        state_guard.board96_anchors = new_anchors;
        state_guard.deleted_ids = deleted;
        state_guard.inserted_games = inserted_games;

        Ok(CommitReceipt {
            snapshot: new_snapshot,
            inserted,
        })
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
        let req_fp = mutations_fingerprint(expected, &mutations);
        if let Some(existing) = self
            .idempotency_log
            .read()
            .map_err(|_| Error::Corrupt("idempotency_log lock poisoned".into()))?
            .get(&key)
            .cloned()
        {
            if existing.request_fingerprint == req_fp {
                return Ok(existing.receipt);
            }
            return Err(Error::Conflict);
        }

        let receipt = self.commit_batch(expected, mutations, cancel)?;
        let mut log = self
            .idempotency_log
            .write()
            .map_err(|_| Error::Corrupt("idempotency_log lock poisoned".into()))?;
        log.entry(key).or_insert(IdempotencyEntry {
            request_fingerprint: req_fp,
            receipt: receipt.clone(),
        });
        Ok(receipt)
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
        for rec in self
            .records
            .iter()
            .filter(|r| !self.deleted_ids.contains(&r.id.0))
        {
            self.cancel.check()?;
            if let Some(after) = collector.ordered_resume_after()
                && rec.id <= after
            {
                continue;
            }
            if scope.accepts(rec.playable.attributes.kind) {
                collector.push(rec.id, rec).map_err(Error::from)?;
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
        Ok(ReadRecord {
            record: rec.playable.clone(),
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
                if self.deleted_ids.contains(&gid) {
                    continue;
                }
                let Some(rec) = self.records.get(gid as usize).filter(|r| r.id.0 == gid) else {
                    continue;
                };
                if eval_rec(rec, &mut state, &mut scratch, &mut collector)? {
                    break;
                }
            }
        } else {
            for rec in self
                .records
                .iter()
                .filter(|r| !self.deleted_ids.contains(&r.id.0))
            {
                if eval_rec(rec, &mut state, &mut scratch, &mut collector)? {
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
                if self.deleted_ids.contains(&gid) {
                    continue;
                }
                let Some(rec) = self.records.get(gid as usize).filter(|r| r.id.0 == gid) else {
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
            for rec in self
                .records
                .iter()
                .filter(|r| !self.deleted_ids.contains(&r.id.0))
            {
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

        for rec in self
            .records
            .iter()
            .filter(|r| !self.deleted_ids.contains(&r.id.0))
        {
            self.cancel.check()?;
            if !query.eligibility().accepts(rec.playable.attributes.kind) {
                continue;
            }
            if !collector
                .matches_header(rec, &mut scratch)
                .map_err(Error::from)?
            {
                continue;
            }
            if let Some((ply, next)) = self.first_mainline_occurrence(rec, &probe)? {
                collector
                    .push(rec.id, ply, next, rec)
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

        for rec in self
            .records
            .iter()
            .filter(|r| !self.deleted_ids.contains(&r.id.0))
        {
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
                .matches_header(rec, &mut scratch)
                .map_err(Error::from)?
            {
                continue;
            }
            if let Some((ply, next)) = self.first_mainline_occurrence(rec, &probe)? {
                collector
                    .push(rec.id, ply, next, rec)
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

        for rec in self
            .records
            .iter()
            .filter(|r| !self.deleted_ids.contains(&r.id.0))
        {
            self.cancel.check()?;
            if !query.eligibility().accepts(rec.playable.attributes.kind) {
                continue;
            }
            if metadata.evaluate(rec, &mut scratch).map_err(Error::from)? != Truth::Yes {
                continue;
            }
            if let Some((ply, next)) = self.first_mainline_occurrence(rec, &probe)? {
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

fn format_game_as_pgn(game: &chessdb::record::Game) -> String {
    let mut out = String::new();
    let event = game.header.event.name.as_deref().unwrap_or("?");
    let site = game.header.site.name.as_deref().unwrap_or("?");
    let date = format!(
        "{:04}.{:02}.{:02}",
        game.header.date.year,
        game.header.date.month.unwrap_or(0),
        game.header.date.day.unwrap_or(0),
    );
    let round = game.header.round.as_deref().unwrap_or("?");
    let white = game.header.white.name.as_deref().unwrap_or("?");
    let black = game.header.black.name.as_deref().unwrap_or("?");
    let result = match game.header.result {
        chessdb::metadata::Fact::Value(chessdb::metadata::Score::WhiteWin) => "1-0",
        chessdb::metadata::Fact::Value(chessdb::metadata::Score::BlackWin) => "0-1",
        chessdb::metadata::Fact::Value(chessdb::metadata::Score::Draw) => "1/2-1/2",
        _ => "*",
    };

    for (tag, val) in [
        ("Event", event),
        ("Site", site),
        ("Date", date.as_str()),
        ("Round", round),
        ("White", white),
        ("Black", black),
        ("Result", result),
    ] {
        out.push_str(&format!("[{tag} \"{val}\"]\n"));
    }
    out.push('\n');
    out.push_str(result);
    out.push('\n');
    out
}
