//! ForcePly-native direct PGN `ChessDB` driver (`N11`, profiles `Q0`–`Q3`).
//!
//! Implements `chessdb =0.5.0` read, query, annotation, opening-explorer, and
//! prepared-opening-explorer contracts directly over `pgnvault-core` and
//! `chessdb-exec =0.5.0` with `#![forbid(unsafe_code)]` and zero `cbvault` dependency.

#![forbid(unsafe_code)]

pub mod record_map;

use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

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
use chessdb::record::{Cancel, Error, Line};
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
    pub eco_exact: BTreeMap<String, Vec<u64>>,
}

impl InMemoryMetadataIndex {
    pub fn build(records: &[IndexedPgnRecord]) -> Self {
        let mut white_exact: HashMap<String, Vec<u64>> = HashMap::new();
        let mut black_exact: HashMap<String, Vec<u64>> = HashMap::new();
        let mut eco_exact: BTreeMap<String, Vec<u64>> = BTreeMap::new();

        for rec in records {
            let gid = rec.id.0;
            if let Fact::Value(w) = rec.text(TextField::White) {
                white_exact.entry(w.to_owned()).or_default().push(gid);
            }
            if let Fact::Value(b) = rec.text(TextField::Black) {
                black_exact.entry(b.to_owned()).or_default().push(gid);
            }
            if let Fact::Value(eco) = rec.text(TextField::Eco) {
                eco_exact.entry(eco.to_owned()).or_default().push(gid);
            }
        }

        Self {
            white_exact,
            black_exact,
            eco_exact,
        }
    }

    pub fn lookup_white_exact(&self, name: &str) -> &[u64] {
        self.white_exact.get(name).map_or(&[], Vec::as_slice)
    }

    pub fn lookup_black_exact(&self, name: &str) -> &[u64] {
        self.black_exact.get(name).map_or(&[], Vec::as_slice)
    }

    pub fn lookup_eco_exact(&self, eco: &str) -> &[u64] {
        self.eco_exact.get(eco).map_or(&[], Vec::as_slice)
    }
}

/// Direct PGN `ChessDB` database handle (`N11`).
#[derive(Clone, Debug)]
pub struct PgnDatabase {
    source: Arc<[u8]>,
    snapshot: Snapshot,
    snapshot_policy: SnapshotPolicy,
    records: Arc<Vec<IndexedPgnRecord>>,
    metadata_index: Arc<InMemoryMetadataIndex>,
    /// Sparse/dense mainline `Board96` anchors indexed by `game_id` (`None` when `Compact`).
    /// Each entry is `(ply_stride, boards)` where `boards[i]` is the `Board96` after
    /// `(i + 1) * ply_stride` plies (for `FullSnapshots`, `ply_stride == 1`).
    board96_anchors: Arc<Vec<(u16, Vec<[u8; BOARD96_SIZE]>)>>,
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
                    snapshot: Snapshot {
                        source: source_hash,
                        generation,
                    },
                    snapshot_policy: policy,
                    records: Arc::new(merged),
                    metadata_index,
                    board96_anchors,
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
            snapshot: Snapshot {
                source: source_hash,
                generation,
            },
            snapshot_policy: policy,
            records: Arc::new(records),
            metadata_index,
            board96_anchors,
        })
    }

    /// Number of indexed playable records in this snapshot.
    pub fn len(&self) -> usize {
        self.records.len()
    }

    pub fn is_empty(&self) -> bool {
        self.records.is_empty()
    }

    /// Access the verbatim source bytes of this snapshot.
    pub fn source_bytes(&self) -> &[u8] {
        &self.source
    }

    /// Snapshot identity bound to this database handle.
    pub fn snapshot(&self) -> Snapshot {
        self.snapshot
    }

    /// Snapshot-materialization policy used when building this database.
    pub fn snapshot_policy(&self) -> SnapshotPolicy {
        self.snapshot_policy
    }

    /// Borrow the disposable in-memory metadata and ECO lookup index.
    pub fn metadata_index(&self) -> &InMemoryMetadataIndex {
        &self.metadata_index
    }

    /// Total number of `Board96` checkpoint anchors stored across all games.
    pub fn anchor_count(&self) -> usize {
        self.board96_anchors.iter().map(|(_, v)| v.len()).sum()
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
        let (stride, anchors) = self.board96_anchors.get(game_id as usize)?;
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
    cancel: &'a Cancel,
}

impl<'a> PgnSession<'a> {
    fn check_cancel(&self, extra: Cancellation<'_>) -> Result<(), Error> {
        self.cancel.check()?;
        extra.check().map_err(Error::from)?;
        Ok(())
    }

    fn record_by_id(&self, id: GameId) -> Result<&'a IndexedPgnRecord, Error> {
        let idx = usize::try_from(id.0).map_err(|_| Error::NotFound)?;
        self.db
            .records
            .get(idx)
            .filter(|r| r.id == id)
            .ok_or(Error::NotFound)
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

        if let Some((stride, anchors)) = self.db.board96_anchors.get(rec.id.0 as usize) {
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
        let session = PgnSession { db: self, cancel };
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
        self.db.snapshot
    }

    fn consistency(&self) -> Consistency {
        Consistency::ImmutableSnapshot
    }

    fn identity_lifetime(&self) -> IdentityLifetime {
        IdentityLifetime::Snapshot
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
        for rec in self.db.records.iter() {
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

        for rec in self.db.records.iter() {
            self.check_cancel(cancel)?;
            if !query.eligibility().accepts(rec.playable.attributes.kind) {
                continue;
            }
            if let Some(after) = collector.ordered_resume_after()
                && rec.id <= after
            {
                continue;
            }
            let (truth, _) =
                self.evaluate_record_with_plan(rec, &plan, &mut state, &mut scratch, cancel)?;
            if truth == Truth::Yes {
                collector.push(rec.id, rec).map_err(Error::from)?;
                if collector.ordered_id_complete() {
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

        for rec in self.db.records.iter() {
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

        for rec in self.db.records.iter() {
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

        for rec in self.db.records.iter() {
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

        for rec in self.db.records.iter() {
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
