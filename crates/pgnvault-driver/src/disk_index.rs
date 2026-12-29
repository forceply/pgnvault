//! Disposable, rebuildable disk-backed sidecar index (`PVIDX002`) for bounded-memory
//! ChessDB queries over large original `.pgn` files (`qualify-disk-backed-pgn-query-scale`).
//!
//! Architecture, integrity & provenance:
//! - Original `.pgn` remains the **sole authoritative durable game source**; the sidecar
//!   file is optional, disposable, read-only once built, and cryptographically bound to:
//!   1. Exact source `.pgn` byte length and full streaming SHA-256 digest;
//!   2. Exact [`ReplayConfig`] policy fingerprint (parse mode, duplicate tags, NAG width,
//!      null moves, move indicators, suffix policy, variant mode, resource budget);
//!   3. Full streaming SHA-256 digest over the entire sidecar payload (`[HEADER_LEN..EOF]`)
//!      plus SHA-256 over the 256-byte header, full structural bounds verification of every
//!      record span, posting block, block directory entry, and hot opening tree entry on
//!      `open()`;
//!   4. Pinned open file descriptors (`Arc<File>`) with lock-free positional I/O
//!      (`#![forbid(unsafe_code)]`) and in-memory per-chunk/per-block tamper seals plus
//!      per-record `.pgn` slice hashes, eliminating TOCTOU reopens and preventing validated
//!      sessions from silently switching to modified, truncated, or replaced files.
//! - Position postings layout (4,096-entry delta-varint blocks + 16-byte block index +
//!   pre-aggregated hot opening tree) is clean-room implemented in pure Rust inspired by
//!   MIT-licensed `bragd-gamefiles 0.3.1` (`positions.rs`) and MIT-licensed `coxswain`
//!   commit `5e945ab` (bounded external k-way merge straight into a single output file).
//! - All fast-path metadata evaluations strictly preserve ChessDB three-valued logic
//!   (`Truth::Yes` / `Truth::No` / `Truth::Unknown`) and undecodable-fact error propagation,
//!   falling back to authoritative `.pgn` slice verification through `chessdb-exec` whenever
//!   an atom cannot be decided with 100% mathematical exactness.

use std::cell::RefCell;
use std::cmp::Reverse;
use std::collections::BinaryHeap;
use std::fs::{self, File};
use std::io::{self, BufReader, BufWriter, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, RwLock};

use chessdb::GameId;
use chessdb::annotation::Criterion as AnnotationCriterion;
use chessdb::lifecycle::RecordState;
use chessdb::metadata::{
    CompiledDateRange, EcoCode, Fact, Field, MetadataView, NumberField, PartialDate, PlayerSide,
    RatingKind, Score, TextField,
};
use chessdb::profile::SupportedProfile;
use chessdb::query::{
    BoardAtom, Cancellation, Eligibility, ExactPosition, ExplorerRow, Expr, MetadataAtom,
    MoveLabels, OpeningRows, OpeningStatistics, Page, PageRequest, Query, QueryError, QueryPages,
    QueryWitnesses, RecordAtom, Snapshot, Sort, Truth, VariationScope, Witness,
};
use chessdb::read::{
    Consistency, Database, DriverDescriptor, IdentityLifetime, OpeningCount,
    OpeningPreparationLimits, OpeningRows as OpeningRowsTrait,
    OpeningStatistics as OpeningStatisticsTrait, PreparedOpeningExplorer, ReadRecord, RecordBrowse,
    RecordRead, SearchCount, Session,
};
use chessdb::record::{Cancel, Error};
use chessdb::text::{Needle, TextMatch};
use chessdb_exec::query::{
    ExactPositionProbe, ExactProbeResult, ExplorerCollector, ExplorerOutput, MatchCount,
    PageCollector, PreparedOpeningRows, PreparedOpeningRowsBuilder, ReplayPlan, ReplayState,
};
use gigachess::{Board, Color, Move, Role, Variant};
use pgnvault_core::policy::{
    CoverageLevel, DuplicateTagPolicy, GameTermination, ParseMode, RecordId, RecordStatus,
    SuffixPolicy, VariantMode,
};
use pgnvault_core::publisher::PublisherDialect;
use pgnvault_core::replay::ReplayConfig;
use pgnvault_core::san::resolve_san_and_play_fast_bytes_with_castling_notation;
use pgnvault_core::scan::RecordSpan;
use pgnvault_core::source::scan_partition_reader_with_observer;
use pgnvault_core::stream_visit::{PgnVisitor, visit_pgn_bytes, visit_pgn_bytes_with_dialect};

use crate::PgnCapabilities;
use crate::record_map::{IndexedPgnRecord, build_indexed_record_with_optional_dialect};

const MAGIC: [u8; 8] = *b"PVIDX002";
const END_MAGIC: [u8; 8] = *b"ENDPVIDX";
const FORMAT_VERSION: u32 = 2;
const HEADER_LEN: usize = 256;
const RECORD_STRIDE: usize = 80;
const BLOCK_ENTRIES: usize = 4096;
const POSTING_BLOCK_HEADER_LEN: usize = 16;
/// Hard ceiling on a single compressed 4,096-entry posting block payload (4096 * 24 B = 96 KiB).
const MAX_POSTING_BLOCK_PAYLOAD: usize = BLOCK_ENTRIES * 24;
const BLOCK_INDEX_STRIDE: usize = 16;
const TREE_ENTRY_STRIDE: usize = 48;
const RECORD_CHUNK_LEN: usize = 128;
const BLOCK_DIR_CHUNK_LEN: usize = 1024;
const TREE_CHUNK_LEN: usize = 1024;
const END_MOVE_WORD: u16 = 0xFFFF;
/// Files at or below 512 KiB undergo full fast-hash verification on their pinned handle
/// before/after every operation, deterministically catching even same-timer-tick same-size
/// in-place edits. Larger files combine pinned OS metadata (`len`, `mtime`, and Unix `ctime`
/// and `nlink`) with bounded head/mid/tail window probes and per-slice seals.
/// A legitimate Unix unlink/replacement needs full revalidation before accepting its new stamp.
const INLINE_VERIFY_MAX_BYTES: u64 = 512 * 1024;
/// Upper bound for coarse-clock ambiguity fallback when a file's mtime is within 50 ms of now.
const COARSE_CLOCK_VERIFY_MAX_BYTES: u64 = 4 * 1024 * 1024;
const SAMPLE_WINDOW_BYTES: usize = 4096;

const FLAG_HAS_COMMENTS: u32 = 1 << 3;
const FLAG_HAS_NAGS: u32 = 1 << 4;
const FLAG_HAS_VARIATIONS: u32 = 1 << 5;
const FLAG_IS_ANALYSIS: u32 = 1 << 6;
const FLAG_CUSTOM_START: u32 = 1 << 7;
const FLAG_HAS_ECO: u32 = 1 << 8;
const FLAG_ECO_EXACT: u32 = 1 << 9;
const FLAG_WHITE_ELO_EXACT: u32 = 1 << 10;
const FLAG_BLACK_ELO_EXACT: u32 = 1 << 11;
const FLAG_RESULT_EXACT: u32 = 1 << 12;
const FLAG_DATE_EXACT: u32 = 1 << 13;
const FLAG_RECORD_KIND_EXACT: u32 = 1 << 14;
/// Set whenever ANY indexed tag or field in the record had an undecodable, duplicate-error,
/// or non-exact representation, forcing authoritative `.pgn` evaluation so ChessDB error
/// propagation (`QueryError::Undecodable` / strict rejections) matches resident `PgnDatabase`.
const FLAG_HAS_NON_EXACT: u32 = 1 << 15;

/// Configuration for building and opening a disposable disk-backed PGN sidecar index.
#[derive(Clone, Debug)]
pub struct DiskIndexConfig {
    /// Maximum mainline plies per game indexed into position postings.
    /// `0` indexes the **full mainline** of every game (complete exact candidate set for
    /// any mainline position at any depth). A positive value (e.g., `24`) bounds index size
    /// to opening plies while preserving 100% exact parity via automatic union with games
    /// exceeding `max_position_plies`.
    pub max_position_plies: u16,
    /// Minimum games reaching a position to emit a pre-aggregated hot opening tree entry.
    pub hot_tree_threshold: u16,
    /// Maximum buffered postings in RAM before sorting and spilling a compressed run file
    /// during index construction (default `1_500_000` ≈ `24 MiB` peak sort buffer).
    pub chunk_postings_limit: usize,
    /// Replay configuration bound into the sidecar header and used when reading authoritative
    /// game slices from the `.pgn`.
    pub replay_config: ReplayConfig,
    /// Optional custom scratch directory for temporary compressed merge runs (defaults to
    /// the sidecar's parent directory).
    pub scratch_dir: Option<PathBuf>,
}

impl Default for DiskIndexConfig {
    fn default() -> Self {
        Self {
            max_position_plies: 24,
            hot_tree_threshold: 32,
            chunk_postings_limit: 1_500_000,
            replay_config: ReplayConfig::compact(),
            scratch_dir: None,
        }
    }
}

impl DiskIndexConfig {
    /// Index every mainline ply of every game (`max_position_plies = 0`).
    pub fn full_mainline() -> Self {
        Self {
            max_position_plies: 0,
            ..Self::default()
        }
    }
}

/// Statistics returned after building a disposable sidecar index.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DiskIndexBuildStats {
    pub records: u64,
    pub total_postings: u64,
    pub posting_blocks: u64,
    pub hot_tree_entries: u64,
    pub runs_merged: usize,
    pub peak_scratch_bytes: u64,
    pub index_bytes: u64,
    pub source_bytes: u64,
    pub source_sha256: [u8; 32],
    pub payload_sha256: [u8; 32],
}

/// Typed validation errors for missing, stale, incompatible, or corrupted sidecar indexes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DiskIndexError {
    Missing,
    StaleSource { expected_len: u64, actual_len: u64 },
    ConfigMismatch,
    UnsupportedVersion(u32),
    Corrupt(String),
    Cancelled,
    Io(String),
}

impl std::fmt::Display for DiskIndexError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Missing => write!(f, "disk sidecar index is missing"),
            Self::StaleSource {
                expected_len,
                actual_len,
            } => write!(
                f,
                "disk sidecar index is stale for source PGN (indexed len={expected_len}, actual len={actual_len})"
            ),
            Self::ConfigMismatch => {
                write!(
                    f,
                    "disk sidecar index was built with a different ReplayConfig"
                )
            }
            Self::UnsupportedVersion(v) => {
                write!(f, "unsupported disk sidecar index version {v}")
            }
            Self::Corrupt(msg) => write!(f, "corrupt disk sidecar index: {msg}"),
            Self::Cancelled => write!(f, "disk sidecar operation cancelled"),
            Self::Io(msg) => write!(f, "disk sidecar I/O error: {msg}"),
        }
    }
}

impl std::error::Error for DiskIndexError {}

impl From<io::Error> for DiskIndexError {
    fn from(e: io::Error) -> Self {
        Self::Io(e.to_string())
    }
}

impl From<DiskIndexError> for Error {
    fn from(e: DiskIndexError) -> Self {
        match e {
            DiskIndexError::Cancelled => Error::Cancelled,
            DiskIndexError::Io(msg) => Error::Io(msg),
            other => Error::Corrupt(other.to_string()),
        }
    }
}

/// Default sidecar path adjacent to a source `.pgn` file (`<source>.pvidx`).
pub fn default_sidecar_path(pgn_path: &Path) -> PathBuf {
    let mut os = pgn_path.as_os_str().to_os_string();
    os.push(".pvidx");
    PathBuf::from(os)
}

/// Stable 64-bit fingerprint binding all semantic `ReplayConfig` policies into the sidecar header.
pub fn replay_config_fingerprint(cfg: &ReplayConfig) -> u64 {
    let mut buf = Vec::with_capacity(64);
    buf.push(cfg.semantic_level as u8);
    buf.push(cfg.suffix_policy as u8);
    buf.push(cfg.variant_mode as u8);
    buf.push(cfg.null_move_policy as u8);
    buf.push(cfg.move_indicator_policy as u8);
    buf.push(cfg.parse_options.parse_mode as u8);
    buf.push(cfg.parse_options.duplicate_tag_policy as u8);
    buf.push(cfg.parse_options.nag_policy as u8);
    let b = &cfg.parse_options.budget;
    buf.extend_from_slice(&(b.max_tag_name_bytes as u64).to_le_bytes());
    buf.extend_from_slice(&(b.max_tags_per_record as u64).to_le_bytes());
    buf.extend_from_slice(&(b.max_tag_value_bytes as u64).to_le_bytes());
    buf.extend_from_slice(&(b.max_comment_bytes as u64).to_le_bytes());
    buf.extend_from_slice(&(b.max_rav_depth as u64).to_le_bytes());
    buf.extend_from_slice(&(b.max_moves_per_record as u64).to_le_bytes());
    buf.extend_from_slice(&(b.max_working_memory_bytes as u64).to_le_bytes());
    // Older tolerant indexes excluded noncanonical castling; rebuild them on upgrade.
    if cfg.parse_options.parse_mode == ParseMode::Tolerant {
        buf.extend_from_slice(b"castling-alias-v1");
    }
    fnv1a_64(&buf)
}

/// Stable domain-separated fingerprint for opted-in publisher indexes. Includes
/// the sorted, deduplicated caller vocabulary. The legacy default fingerprint stays unchanged.
pub fn replay_config_fingerprint_with_dialect(
    cfg: &ReplayConfig,
    dialect: &PublisherDialect,
) -> u64 {
    let mut bytes = b"publisher-dialect-v1\0".to_vec();
    bytes.extend_from_slice(&replay_config_fingerprint(cfg).to_le_bytes());
    for word in dialect.words() {
        bytes.push(word.len() as u8);
        bytes.extend_from_slice(word.as_bytes());
    }
    fnv1a_64(&bytes)
}
fn optional_fingerprint(cfg: &ReplayConfig, dialect: Option<&PublisherDialect>) -> u64 {
    dialect.map_or_else(
        || replay_config_fingerprint(cfg),
        |d| replay_config_fingerprint_with_dialect(cfg, d),
    )
}

/// Positional read from an already-opened pinned `File` handle without modifying any seek cursor.
/// Zero `unsafe` code; safe for concurrent readers across Linux, macOS, and Windows.
#[cfg(unix)]
fn read_exact_at(file: &File, mut offset: u64, mut buf: &mut [u8]) -> Result<(), DiskIndexError> {
    use std::os::unix::fs::FileExt;
    while !buf.is_empty() {
        match file.read_at(buf, offset) {
            Ok(0) => {
                return Err(DiskIndexError::Corrupt(
                    "unexpected EOF during positional read (file truncated)".into(),
                ));
            }
            Ok(n) => {
                offset = offset
                    .checked_add(n as u64)
                    .ok_or_else(|| DiskIndexError::Corrupt("file offset overflow".into()))?;
                buf = &mut buf[n..];
            }
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(e.into()),
        }
    }
    Ok(())
}

#[cfg(windows)]
fn read_exact_at(file: &File, mut offset: u64, mut buf: &mut [u8]) -> Result<(), DiskIndexError> {
    use std::os::windows::fs::FileExt;
    while !buf.is_empty() {
        match file.seek_read(buf, offset) {
            Ok(0) => {
                return Err(DiskIndexError::Corrupt(
                    "unexpected EOF during positional read (file truncated)".into(),
                ));
            }
            Ok(n) => {
                offset = offset
                    .checked_add(n as u64)
                    .ok_or_else(|| DiskIndexError::Corrupt("file offset overflow".into()))?;
                buf = &mut buf[n..];
            }
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(e.into()),
        }
    }
    Ok(())
}

#[cfg(not(any(unix, windows)))]
fn read_exact_at(file: &File, offset: u64, buf: &mut [u8]) -> Result<(), DiskIndexError> {
    let mut cloned = file.try_clone()?;
    cloned.seek(SeekFrom::Start(offset))?;
    cloned.read_exact(buf).map_err(|e| {
        if e.kind() == io::ErrorKind::UnexpectedEof {
            DiskIndexError::Corrupt("unexpected EOF during positional read".into())
        } else {
            e.into()
        }
    })
}

fn sync_parent_dir(path: &Path) {
    if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty())
        && let Ok(d) = File::open(parent)
    {
        let _ = d.sync_all();
    }
}

/// OS metadata stamp captured from an already-opened pinned `File` descriptor (`fstat` on Unix,
/// `GetFileInformationByHandle` on Windows). Never re-opens by path, so atomic path replacement
/// preserves the pinned original inode while in-place edits, truncation, or extension are detected.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct FileStamp {
    len: u64,
    mtime_secs: i64,
    mtime_nanos: u32,
    #[cfg(unix)]
    ctime_secs: i64,
    #[cfg(unix)]
    ctime_nanos: u32,
    #[cfg(unix)]
    nlink: u64,
    #[cfg(unix)]
    dev: u64,
    #[cfg(unix)]
    ino: u64,
}

impl FileStamp {
    fn from_file(file: &File) -> io::Result<Self> {
        let meta = file.metadata()?;
        let len = meta.len();
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            Ok(Self {
                len,
                mtime_secs: meta.mtime(),
                mtime_nanos: meta.mtime_nsec() as u32,
                ctime_secs: meta.ctime(),
                ctime_nanos: meta.ctime_nsec() as u32,
                nlink: meta.nlink(),
                dev: meta.dev(),
                ino: meta.ino(),
            })
        }
        #[cfg(not(unix))]
        {
            let (mtime_secs, mtime_nanos) =
                match meta.modified()?.duration_since(std::time::UNIX_EPOCH) {
                    Ok(d) => (d.as_secs() as i64, d.subsec_nanos()),
                    Err(e) => (
                        -(e.duration().as_secs() as i64),
                        e.duration().subsec_nanos(),
                    ),
                };
            Ok(Self {
                len,
                mtime_secs,
                mtime_nanos,
            })
        }
    }

    /// A decreased link count can be caused by atomic path replacement. It
    /// is NOT itself proof of immutability: a complete content check and
    /// a second exact stamp observation are required before rebaselining.
    fn can_revalidate_unlink(&self, current: &Self) -> bool {
        #[cfg(unix)]
        {
            self.len == current.len
                && self.mtime_secs == current.mtime_secs
                && self.mtime_nanos == current.mtime_nanos
                && self.dev == current.dev
                && self.ino == current.ino
                && current.nlink < self.nlink
        }
        #[cfg(not(unix))]
        {
            let _ = current;
            false
        }
    }

    /// True if `mtime` falls within a 50 ms coarse OS timer-tick window of wall-clock `now`.
    fn within_coarse_clock_window(&self) -> bool {
        let Ok(now) = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH) else {
            return true;
        };
        let now_ns = (now.as_secs() as i128) * 1_000_000_000 + (now.subsec_nanos() as i128);
        let mtime_ns = (self.mtime_secs as i128) * 1_000_000_000 + (self.mtime_nanos as i128);
        (now_ns - mtime_ns).abs() <= 50_000_000
    }
}

/// Bounded content seal for the pinned `.pgn` source file computed during `open()`'s single-pass
/// SHA-256 verification without extra I/O.
#[derive(Clone, Copy, Debug)]
enum SourceContentSeal {
    /// Full-file 64-bit fast hash (`len <= INLINE_VERIFY_MAX_BYTES`).
    Full(u64),
    /// Bounded 3-window probe (`head 4 KiB || mid 4 KiB || tail 4 KiB`) for larger files,
    /// plus an optional full fast-hash when `len <= COARSE_CLOCK_VERIFY_MAX_BYTES`.
    Sampled {
        mid_offset: u64,
        window_hash: u64,
        coarse_full_hash: Option<u64>,
    },
}

fn compute_sampled_window_hash(
    file: &File,
    len: u64,
    mid_offset: u64,
) -> Result<u64, DiskIndexError> {
    let mut combined = [0u8; SAMPLE_WINDOW_BYTES * 3];
    read_exact_at(file, 0, &mut combined[0..SAMPLE_WINDOW_BYTES])?;
    read_exact_at(
        file,
        mid_offset,
        &mut combined[SAMPLE_WINDOW_BYTES..SAMPLE_WINDOW_BYTES * 2],
    )?;
    read_exact_at(
        file,
        len - SAMPLE_WINDOW_BYTES as u64,
        &mut combined[SAMPLE_WINDOW_BYTES * 2..SAMPLE_WINDOW_BYTES * 3],
    )?;
    Ok(fnv1a_64(&combined))
}

fn compute_full_fast_hash(file: &File, len: u64) -> Result<u64, DiskIndexError> {
    let mut buf = vec![0u8; len as usize];
    if len > 0 {
        read_exact_at(file, 0, &mut buf)?;
    }
    Ok(fnv1a_64(&buf))
}

#[derive(Clone, Copy, Debug)]
struct IndexHeader {
    format_version: u32,
    max_position_plies: u16,
    hot_tree_threshold: u16,
    record_count: u64,
    source_len: u64,
    source_sha256: [u8; 32],
    records_offset: u64,
    postings_offset: u64,
    blocks_offset: u64,
    block_count: u64,
    tree_offset: u64,
    tree_count: u64,
    custom_start_count: u64,
    config_fingerprint: u64,
    payload_sha256: [u8; 32],
    total_file_len: u64,
    max_record_bytes: u64,
    total_postings: u64,
    non_exact_count: u64,
}

impl IndexHeader {
    fn encode(&self) -> [u8; HEADER_LEN] {
        let mut buf = [0u8; HEADER_LEN];
        buf[0..8].copy_from_slice(&MAGIC);
        buf[8..12].copy_from_slice(&self.format_version.to_le_bytes());
        buf[12..14].copy_from_slice(&self.max_position_plies.to_le_bytes());
        buf[14..16].copy_from_slice(&self.hot_tree_threshold.to_le_bytes());
        buf[16..24].copy_from_slice(&self.record_count.to_le_bytes());
        buf[24..32].copy_from_slice(&self.source_len.to_le_bytes());
        buf[32..64].copy_from_slice(&self.source_sha256);
        buf[64..72].copy_from_slice(&self.records_offset.to_le_bytes());
        buf[72..80].copy_from_slice(&self.postings_offset.to_le_bytes());
        buf[80..88].copy_from_slice(&self.blocks_offset.to_le_bytes());
        buf[88..96].copy_from_slice(&self.block_count.to_le_bytes());
        buf[96..104].copy_from_slice(&self.tree_offset.to_le_bytes());
        buf[104..112].copy_from_slice(&self.tree_count.to_le_bytes());
        buf[112..120].copy_from_slice(&self.custom_start_count.to_le_bytes());
        buf[120..128].copy_from_slice(&self.config_fingerprint.to_le_bytes());
        buf[128..160].copy_from_slice(&self.payload_sha256);
        buf[160..168].copy_from_slice(&self.total_file_len.to_le_bytes());
        buf[168..176].copy_from_slice(&self.max_record_bytes.to_le_bytes());
        buf[176..184].copy_from_slice(&self.total_postings.to_le_bytes());
        buf[184..192].copy_from_slice(&self.non_exact_count.to_le_bytes());
        // 192..224 reserved zero bytes
        let hdr_sha = sha256_slice(&buf[0..224]);
        buf[224..256].copy_from_slice(&hdr_sha);
        buf
    }

    fn decode(buf: &[u8; HEADER_LEN]) -> Result<Self, DiskIndexError> {
        if buf[0..8] != MAGIC {
            // Distinguish legacy PVIDX001 cleanly from arbitrary corruption
            if &buf[0..8] == b"PVIDX001" {
                return Err(DiskIndexError::UnsupportedVersion(1));
            }
            return Err(DiskIndexError::Corrupt("bad sidecar magic".into()));
        }
        let format_version = u32::from_le_bytes(buf[8..12].try_into().unwrap());
        if format_version != FORMAT_VERSION {
            return Err(DiskIndexError::UnsupportedVersion(format_version));
        }
        let expected_hdr_sha: [u8; 32] = buf[224..256].try_into().unwrap();
        let actual_hdr_sha = sha256_slice(&buf[0..224]);
        if expected_hdr_sha != actual_hdr_sha {
            return Err(DiskIndexError::Corrupt("header SHA-256 mismatch".into()));
        }
        if buf[192..224].iter().any(|&b| b != 0) {
            return Err(DiskIndexError::Corrupt(
                "non-zero reserved header bytes".into(),
            ));
        }
        let mut source_sha256 = [0u8; 32];
        source_sha256.copy_from_slice(&buf[32..64]);
        let mut payload_sha256 = [0u8; 32];
        payload_sha256.copy_from_slice(&buf[128..160]);
        Ok(Self {
            format_version,
            max_position_plies: u16::from_le_bytes(buf[12..14].try_into().unwrap()),
            hot_tree_threshold: u16::from_le_bytes(buf[14..16].try_into().unwrap()),
            record_count: u64::from_le_bytes(buf[16..24].try_into().unwrap()),
            source_len: u64::from_le_bytes(buf[24..32].try_into().unwrap()),
            source_sha256,
            records_offset: u64::from_le_bytes(buf[64..72].try_into().unwrap()),
            postings_offset: u64::from_le_bytes(buf[72..80].try_into().unwrap()),
            blocks_offset: u64::from_le_bytes(buf[80..88].try_into().unwrap()),
            block_count: u64::from_le_bytes(buf[88..96].try_into().unwrap()),
            tree_offset: u64::from_le_bytes(buf[96..104].try_into().unwrap()),
            tree_count: u64::from_le_bytes(buf[104..112].try_into().unwrap()),
            custom_start_count: u64::from_le_bytes(buf[112..120].try_into().unwrap()),
            config_fingerprint: u64::from_le_bytes(buf[120..128].try_into().unwrap()),
            payload_sha256,
            total_file_len: u64::from_le_bytes(buf[160..168].try_into().unwrap()),
            max_record_bytes: u64::from_le_bytes(buf[168..176].try_into().unwrap()),
            total_postings: u64::from_le_bytes(buf[176..184].try_into().unwrap()),
            non_exact_count: u64::from_le_bytes(buf[184..192].try_into().unwrap()),
        })
    }

    fn validate_layout(
        &self,
        actual_file_len: u64,
        max_allowed_record_bytes: u64,
    ) -> Result<(), DiskIndexError> {
        if self.records_offset != HEADER_LEN as u64 {
            return Err(DiskIndexError::Corrupt(format!(
                "invalid records_offset {}, expected {HEADER_LEN}",
                self.records_offset
            )));
        }
        let records_bytes = self
            .record_count
            .checked_mul(RECORD_STRIDE as u64)
            .ok_or_else(|| DiskIndexError::Corrupt("record_count byte size overflow".into()))?;
        let expected_postings_off = self
            .records_offset
            .checked_add(records_bytes)
            .ok_or_else(|| DiskIndexError::Corrupt("postings_offset overflow".into()))?;
        if self.postings_offset != expected_postings_off {
            return Err(DiskIndexError::Corrupt(format!(
                "postings_offset mismatch: header={}, expected={expected_postings_off}",
                self.postings_offset
            )));
        }
        if self.blocks_offset < self.postings_offset {
            return Err(DiskIndexError::Corrupt(
                "blocks_offset precedes postings_offset".into(),
            ));
        }
        if (self.block_count == 0) != (self.blocks_offset == self.postings_offset) {
            return Err(DiskIndexError::Corrupt(
                "inconsistent block_count vs postings section length".into(),
            ));
        }
        let block_dir_bytes = self
            .block_count
            .checked_mul(BLOCK_INDEX_STRIDE as u64)
            .ok_or_else(|| DiskIndexError::Corrupt("block_count byte size overflow".into()))?;
        let expected_tree_off = self
            .blocks_offset
            .checked_add(block_dir_bytes)
            .ok_or_else(|| DiskIndexError::Corrupt("tree_offset overflow".into()))?;
        if self.tree_offset != expected_tree_off {
            return Err(DiskIndexError::Corrupt(format!(
                "tree_offset mismatch: header={}, expected={expected_tree_off}",
                self.tree_offset
            )));
        }
        let tree_bytes = self
            .tree_count
            .checked_mul(TREE_ENTRY_STRIDE as u64)
            .ok_or_else(|| DiskIndexError::Corrupt("tree_count byte size overflow".into()))?;
        let expected_end = self
            .tree_offset
            .checked_add(tree_bytes)
            .and_then(|v| v.checked_add(END_MAGIC.len() as u64))
            .ok_or_else(|| DiskIndexError::Corrupt("total_file_len overflow".into()))?;
        if self.total_file_len != expected_end || actual_file_len != expected_end {
            return Err(DiskIndexError::Corrupt(format!(
                "section layout mismatch: expected={expected_end}, header={}, file={actual_file_len}",
                self.total_file_len
            )));
        }
        if self.custom_start_count > self.record_count {
            return Err(DiskIndexError::Corrupt(
                "custom_start_count exceeds record_count".into(),
            ));
        }
        if self.non_exact_count > self.record_count {
            return Err(DiskIndexError::Corrupt(
                "non_exact_count exceeds record_count".into(),
            ));
        }
        if self.max_record_bytes > max_allowed_record_bytes {
            return Err(DiskIndexError::Corrupt(format!(
                "max_record_bytes {} exceeds budget {}",
                self.max_record_bytes, max_allowed_record_bytes
            )));
        }
        if self.max_record_bytes > self.source_len {
            return Err(DiskIndexError::Corrupt(
                "max_record_bytes exceeds source_len".into(),
            ));
        }
        Ok(())
    }
}

/// Fixed 80-byte compact record summary stored on disk per game.
#[derive(Clone, Copy, Debug)]
struct DiskRecordEntry {
    pgn_offset: u64,
    pgn_len: u32,
    flags: u32,
    mainline_plies: u16,
    year: u16,
    month: u8,
    day: u8,
    white_elo: u32,
    black_elo: u32,
    eco: [u8; 4],
    white_hash: u64,
    black_hash: u64,
    event_hash: u64,
    site_hash: u64,
    pgn_slice_hash: u64,
}

impl DiskRecordEntry {
    fn encode(&self) -> [u8; RECORD_STRIDE] {
        let mut b = [0u8; RECORD_STRIDE];
        b[0..8].copy_from_slice(&self.pgn_offset.to_le_bytes());
        b[8..12].copy_from_slice(&self.pgn_len.to_le_bytes());
        b[12..16].copy_from_slice(&self.flags.to_le_bytes());
        b[16..18].copy_from_slice(&self.mainline_plies.to_le_bytes());
        b[18..20].copy_from_slice(&self.year.to_le_bytes());
        b[20] = self.month;
        b[21] = self.day;
        // b[22..24] reserved 0
        b[24..28].copy_from_slice(&self.white_elo.to_le_bytes());
        b[28..32].copy_from_slice(&self.black_elo.to_le_bytes());
        b[32..36].copy_from_slice(&self.eco);
        b[36..44].copy_from_slice(&self.white_hash.to_le_bytes());
        b[44..52].copy_from_slice(&self.black_hash.to_le_bytes());
        b[52..60].copy_from_slice(&self.event_hash.to_le_bytes());
        b[60..68].copy_from_slice(&self.site_hash.to_le_bytes());
        b[68..76].copy_from_slice(&self.pgn_slice_hash.to_le_bytes());
        // b[76..80] reserved 0
        b
    }

    #[inline]
    fn decode_checked(
        b: &[u8],
        source_len: u64,
        max_record_bytes: u64,
    ) -> Result<Self, DiskIndexError> {
        if b[22] != 0 || b[23] != 0 || b[76..80] != [0, 0, 0, 0] {
            return Err(DiskIndexError::Corrupt(
                "non-zero reserved bytes in DiskRecordEntry".into(),
            ));
        }
        let pgn_offset = u64::from_le_bytes(b[0..8].try_into().unwrap());
        let pgn_len = u32::from_le_bytes(b[8..12].try_into().unwrap());
        if u64::from(pgn_len) > max_record_bytes {
            return Err(DiskIndexError::Corrupt(format!(
                "record pgn_len {pgn_len} exceeds max_record_bytes {max_record_bytes}"
            )));
        }
        let end = pgn_offset.checked_add(u64::from(pgn_len)).ok_or_else(|| {
            DiskIndexError::Corrupt("record pgn_offset + pgn_len overflow".into())
        })?;
        if end > source_len {
            return Err(DiskIndexError::Corrupt(format!(
                "record span [{pgn_offset}..{end}) exceeds source_len {source_len}"
            )));
        }
        let eco: [u8; 4] = b[32..36].try_into().unwrap();
        if eco[0] > 3 {
            return Err(DiskIndexError::Corrupt(
                "invalid ECO length in record entry".into(),
            ));
        }
        Ok(Self {
            pgn_offset,
            pgn_len,
            flags: u32::from_le_bytes(b[12..16].try_into().unwrap()),
            mainline_plies: u16::from_le_bytes(b[16..18].try_into().unwrap()),
            year: u16::from_le_bytes(b[18..20].try_into().unwrap()),
            month: b[20],
            day: b[21],
            white_elo: u32::from_le_bytes(b[24..28].try_into().unwrap()),
            black_elo: u32::from_le_bytes(b[28..32].try_into().unwrap()),
            eco,
            white_hash: u64::from_le_bytes(b[36..44].try_into().unwrap()),
            black_hash: u64::from_le_bytes(b[44..52].try_into().unwrap()),
            event_hash: u64::from_le_bytes(b[52..60].try_into().unwrap()),
            site_hash: u64::from_le_bytes(b[60..68].try_into().unwrap()),
            pgn_slice_hash: u64::from_le_bytes(b[68..76].try_into().unwrap()),
        })
    }

    #[inline]
    fn decode_unchecked(b: &[u8]) -> Self {
        Self {
            pgn_offset: u64::from_le_bytes(b[0..8].try_into().unwrap()),
            pgn_len: u32::from_le_bytes(b[8..12].try_into().unwrap()),
            flags: u32::from_le_bytes(b[12..16].try_into().unwrap()),
            mainline_plies: u16::from_le_bytes(b[16..18].try_into().unwrap()),
            year: u16::from_le_bytes(b[18..20].try_into().unwrap()),
            month: b[20],
            day: b[21],
            white_elo: u32::from_le_bytes(b[24..28].try_into().unwrap()),
            black_elo: u32::from_le_bytes(b[28..32].try_into().unwrap()),
            eco: b[32..36].try_into().unwrap(),
            white_hash: u64::from_le_bytes(b[36..44].try_into().unwrap()),
            black_hash: u64::from_le_bytes(b[44..52].try_into().unwrap()),
            event_hash: u64::from_le_bytes(b[52..60].try_into().unwrap()),
            site_hash: u64::from_le_bytes(b[60..68].try_into().unwrap()),
            pgn_slice_hash: u64::from_le_bytes(b[68..76].try_into().unwrap()),
        }
    }

    #[inline]
    fn result_code(&self) -> u8 {
        (self.flags & 0x07) as u8
    }

    #[inline]
    fn eco_str(&self) -> Option<&str> {
        let len = (self.eco[0] as usize).min(3);
        if len == 0 {
            None
        } else {
            std::str::from_utf8(&self.eco[1..1 + len]).ok()
        }
    }
}

/// Zero-allocation `MetadataView` over a fixed 80-byte [`DiskRecordEntry`].
struct DiskEntryView(DiskRecordEntry);

impl MetadataView for DiskEntryView {
    fn text(&self, field: TextField) -> Fact<&str> {
        match field {
            TextField::Eco => self.0.eco_str().map_or(Fact::Missing, Fact::Value),
            _ => Fact::Missing,
        }
    }

    fn number(&self, field: NumberField) -> Fact<u32> {
        match field {
            NumberField::Year => {
                if self.0.year > 0 {
                    Fact::Value(u32::from(self.0.year))
                } else {
                    Fact::Missing
                }
            }
            NumberField::MainlinePlies => Fact::Value(u32::from(self.0.mainline_plies)),
            _ => Fact::Missing,
        }
    }

    fn eco_code(&self) -> Fact<EcoCode> {
        self.0
            .eco_str()
            .and_then(|s| s.parse::<EcoCode>().ok())
            .map_or(Fact::Missing, Fact::Value)
    }

    fn date(&self) -> Fact<PartialDate> {
        if self.0.year == 0 {
            Fact::Missing
        } else {
            Fact::Value(PartialDate {
                year: self.0.year,
                month: (self.0.month > 0).then_some(self.0.month),
                day: (self.0.day > 0).then_some(self.0.day),
            })
        }
    }

    fn event_date(&self) -> Fact<PartialDate> {
        Fact::Missing
    }

    fn rating(&self, side: PlayerSide, kind: RatingKind) -> Fact<u32> {
        if kind != RatingKind::ELO {
            return Fact::Missing;
        }
        let v = match side {
            PlayerSide::White => self.0.white_elo,
            PlayerSide::Black => self.0.black_elo,
        };
        if v > 0 { Fact::Value(v) } else { Fact::Missing }
    }

    fn reported_count(
        &self,
        _unit: chessdb::metadata::CountUnit,
    ) -> Fact<chessdb::metadata::ReportedCount> {
        Fact::Missing
    }

    fn score(&self) -> Fact<Score> {
        match self.0.result_code() {
            1 => Fact::Value(Score::WhiteWin),
            2 => Fact::Value(Score::BlackWin),
            3 => Fact::Value(Score::Draw),
            4 => Fact::Value(Score::Unfinished),
            5 => Fact::Value(Score::BothLost),
            _ => Fact::Missing,
        }
    }

    fn award_method(&self) -> Fact<chessdb::metadata::AwardMethod> {
        Fact::Missing
    }

    fn time_controls(&self) -> Fact<chessdb::metadata::TimeControls> {
        Fact::Missing
    }
}

#[inline]
fn sort_supported_by_entry(sort: Sort, entry: &DiskRecordEntry) -> bool {
    match sort {
        Sort::Id => true,
        Sort::YearAscending | Sort::YearDescending | Sort::DateAscending | Sort::DateDescending => {
            (entry.flags & FLAG_DATE_EXACT) != 0
        }
        Sort::WhiteEloDescending => (entry.flags & FLAG_WHITE_ELO_EXACT) != 0,
        Sort::BlackEloDescending => (entry.flags & FLAG_BLACK_ELO_EXACT) != 0,
        Sort::StrongestDescending => {
            (entry.flags & (FLAG_WHITE_ELO_EXACT | FLAG_BLACK_ELO_EXACT))
                == (FLAG_WHITE_ELO_EXACT | FLAG_BLACK_ELO_EXACT)
        }
        _ => false,
    }
}

/// Pre-compiled, zero-allocation three-valued evaluator over an 80-byte [`DiskRecordEntry`].
/// Compiles `Needle` / `CompiledDateRange` once per query instead of per record, preserving
/// exact ChessDB three-valued logic (`Truth::Yes`, `Truth::No`, `Truth::Unknown`) and
/// left-to-right error short-circuit ordering.
enum CompiledEntryExpr {
    True,
    False,
    Not(Box<CompiledEntryExpr>),
    All(Vec<CompiledEntryExpr>),
    Any(Vec<CompiledEntryExpr>),
    EcoExactAscii([u8; 3], u8),
    EcoText(Needle),
    YearRange(Option<u32>, Option<u32>),
    PliesRange(Option<u32>, Option<u32>),
    Date(CompiledDateRange),
    EloRange {
        side: PlayerSide,
        min: Option<u32>,
        max: Option<u32>,
    },
    Score(u8),
    Presence {
        field: Field,
        want_present: bool,
    },
    Fallback,
}

impl CompiledEntryExpr {
    fn compile(expr: &Expr<RecordAtom>) -> Self {
        match expr {
            Expr::True => Self::True,
            Expr::False => Self::False,
            Expr::Not(inner) => Self::Not(Box::new(Self::compile(inner))),
            Expr::All(parts) => Self::All(parts.iter().map(Self::compile).collect()),
            Expr::Any(parts) => Self::Any(parts.iter().map(Self::compile).collect()),
            Expr::Atom(RecordAtom::Metadata(meta)) => Self::compile_meta(meta),
            _ => Self::Fallback,
        }
    }

    fn compile_meta(meta: &MetadataAtom) -> Self {
        match meta {
            MetadataAtom::Text {
                field: TextField::Eco,
                mode,
                value,
            } => {
                let Some(needle) = Needle::new(value, *mode) else {
                    return Self::Fallback;
                };
                if *mode == TextMatch::Exact {
                    let mut folded = String::new();
                    chessdb::text::fold_into(value, &mut folded);
                    let fb = folded.as_bytes();
                    if fb.len() <= 3 && fb.is_ascii() {
                        let mut arr = [0u8; 3];
                        arr[..fb.len()].copy_from_slice(fb);
                        return Self::EcoExactAscii(arr, fb.len() as u8);
                    }
                }
                Self::EcoText(needle)
            }
            MetadataAtom::Number {
                field: NumberField::Year,
                min,
                max,
            } => Self::YearRange(*min, *max),
            MetadataAtom::Number {
                field: NumberField::MainlinePlies,
                min,
                max,
            } => Self::PliesRange(*min, *max),
            MetadataAtom::Date(range) => match CompiledDateRange::new(*range) {
                Ok(c) => Self::Date(c),
                Err(_) => Self::Fallback,
            },
            MetadataAtom::Rating {
                side,
                kind: RatingKind::ELO,
                min,
                max,
            } => Self::EloRange {
                side: *side,
                min: *min,
                max: *max,
            },
            MetadataAtom::Score(want) => {
                let code = match want {
                    Score::WhiteWin => 1u8,
                    Score::BlackWin => 2u8,
                    Score::Draw => 3u8,
                    Score::Unfinished => 4u8,
                    Score::BothLost => 5u8,
                    _ => return Self::Fallback,
                };
                Self::Score(code)
            }
            MetadataAtom::Present(field) => Self::Presence {
                field: *field,
                want_present: true,
            },
            MetadataAtom::Missing(field) => Self::Presence {
                field: *field,
                want_present: false,
            },
            _ => Self::Fallback,
        }
    }

    #[inline]
    fn eval(&self, entry: &DiskRecordEntry, scratch: &mut String) -> Option<Truth> {
        match self {
            Self::True => Some(Truth::Yes),
            Self::False => Some(Truth::No),
            Self::Fallback => None,
            Self::Not(inner) => inner.eval(entry, scratch).map(Truth::negate),
            Self::All(parts) => {
                let mut had_unknown = false;
                let mut had_none = false;
                for part in parts {
                    match part.eval(entry, scratch) {
                        Some(Truth::No) => {
                            if !had_none {
                                return Some(Truth::No);
                            }
                        }
                        Some(Truth::Unknown) => had_unknown = true,
                        Some(Truth::Yes) => {}
                        None => had_none = true,
                    }
                }
                if had_none {
                    None
                } else if had_unknown {
                    Some(Truth::Unknown)
                } else {
                    Some(Truth::Yes)
                }
            }
            Self::Any(parts) => {
                let mut had_unknown = false;
                let mut had_none = false;
                for part in parts {
                    match part.eval(entry, scratch) {
                        Some(Truth::Yes) => {
                            if !had_none {
                                return Some(Truth::Yes);
                            }
                        }
                        Some(Truth::Unknown) => had_unknown = true,
                        Some(Truth::No) => {}
                        None => had_none = true,
                    }
                }
                if had_none {
                    None
                } else if had_unknown {
                    Some(Truth::Unknown)
                } else {
                    Some(Truth::No)
                }
            }
            Self::EcoExactAscii(want, wlen) => {
                if (entry.flags & FLAG_ECO_EXACT) == 0 {
                    return None;
                }
                let elen = entry.eco[0];
                if elen == 0 {
                    return Some(Truth::Unknown);
                }
                if elen != *wlen {
                    return Some(Truth::No);
                }
                let got = &entry.eco[1..1 + elen as usize];
                let eq = got
                    .iter()
                    .zip(&want[..*wlen as usize])
                    .all(|(&a, &b)| a.to_ascii_lowercase() == b);
                Some(Truth::known(eq))
            }
            Self::EcoText(needle) => {
                if (entry.flags & FLAG_ECO_EXACT) == 0 {
                    return None;
                }
                let Some(got) = entry.eco_str() else {
                    return Some(Truth::Unknown);
                };
                scratch.clear();
                chessdb::text::fold_into(got, scratch);
                Some(Truth::known(needle.matches_folded(scratch)))
            }
            Self::YearRange(min, max) => {
                if (entry.flags & FLAG_DATE_EXACT) == 0 {
                    return None;
                }
                if entry.year == 0 {
                    return Some(Truth::Unknown);
                }
                let y = u32::from(entry.year);
                Some(Truth::known(
                    min.is_none_or(|lo| y >= lo) && max.is_none_or(|hi| y <= hi),
                ))
            }
            Self::PliesRange(min, max) => {
                if entry.mainline_plies == u16::MAX || (entry.flags & FLAG_HAS_NON_EXACT) != 0 {
                    return None;
                }
                let pl = u32::from(entry.mainline_plies);
                Some(Truth::known(
                    min.is_none_or(|lo| pl >= lo) && max.is_none_or(|hi| pl <= hi),
                ))
            }
            Self::Date(compiled) => {
                if (entry.flags & FLAG_DATE_EXACT) == 0 {
                    return None;
                }
                let view = DiskEntryView(*entry);
                compiled.evaluate(view.date()).ok()
            }
            Self::EloRange { side, min, max } => {
                let exact_bit = match side {
                    PlayerSide::White => FLAG_WHITE_ELO_EXACT,
                    PlayerSide::Black => FLAG_BLACK_ELO_EXACT,
                };
                if (entry.flags & exact_bit) == 0 {
                    return None;
                }
                let elo = match side {
                    PlayerSide::White => entry.white_elo,
                    PlayerSide::Black => entry.black_elo,
                };
                if elo == 0 {
                    return Some(Truth::Unknown);
                }
                Some(Truth::known(
                    min.is_none_or(|lo| elo >= lo) && max.is_none_or(|hi| elo <= hi),
                ))
            }
            Self::Score(want_code) => {
                if (entry.flags & FLAG_RESULT_EXACT) == 0 {
                    return None;
                }
                if entry.result_code() == 0 {
                    return Some(Truth::Unknown);
                }
                Some(Truth::known(entry.result_code() == *want_code))
            }
            Self::Presence {
                field,
                want_present,
            } => eval_presence_exact(*field, *want_present, entry),
        }
    }
}

fn eval_presence_exact(field: Field, want_present: bool, entry: &DiskRecordEntry) -> Option<Truth> {
    match field {
        Field::Text(TextField::Eco) if (entry.flags & FLAG_ECO_EXACT) != 0 => {
            Some(Truth::known(entry.eco_str().is_some() == want_present))
        }
        Field::Number(NumberField::Year) | Field::Date if (entry.flags & FLAG_DATE_EXACT) != 0 => {
            Some(Truth::known((entry.year > 0) == want_present))
        }
        Field::Number(NumberField::MainlinePlies) => Some(Truth::known(want_present)),
        Field::Rating(PlayerSide::White, RatingKind::ELO)
            if (entry.flags & FLAG_WHITE_ELO_EXACT) != 0 =>
        {
            Some(Truth::known((entry.white_elo > 0) == want_present))
        }
        Field::Rating(PlayerSide::Black, RatingKind::ELO)
            if (entry.flags & FLAG_BLACK_ELO_EXACT) != 0 =>
        {
            Some(Truth::known((entry.black_elo > 0) == want_present))
        }
        Field::Score if (entry.flags & FLAG_RESULT_EXACT) != 0 => {
            Some(Truth::known((entry.result_code() != 0) == want_present))
        }
        _ => None,
    }
}

/// Pre-compiled zero-allocation positive conjunct prefilter built once per query.
struct CompiledPrefilter {
    eligibility: Eligibility,
    exact_checks: Vec<CompiledEntryExpr>,
    white_hash: Option<u64>,
    black_hash: Option<u64>,
    event_hash: Option<u64>,
    site_hash: Option<u64>,
    need_comments: bool,
    need_nags: bool,
    need_any_ann: bool,
}

impl CompiledPrefilter {
    fn compile(query: &Query, atoms: &[&RecordAtom]) -> Self {
        let mut exact_checks = Vec::new();
        let mut white_hash = None;
        let mut black_hash = None;
        let mut event_hash = None;
        let mut site_hash = None;
        let mut need_comments = false;
        let mut need_nags = false;
        let mut need_any_ann = false;

        for atom in atoms {
            match atom {
                RecordAtom::Metadata(meta) => {
                    let compiled = CompiledEntryExpr::compile_meta(meta);
                    if !matches!(compiled, CompiledEntryExpr::Fallback) {
                        exact_checks.push(compiled);
                    } else if let MetadataAtom::Text {
                        field,
                        value,
                        mode: TextMatch::Exact,
                    } = meta
                    {
                        let h = str_text_prefilter_hash(value);
                        match field {
                            TextField::White => white_hash = Some(h),
                            TextField::Black => black_hash = Some(h),
                            TextField::Event => event_hash = Some(h),
                            TextField::Site => site_hash = Some(h),
                            _ => {}
                        }
                    }
                }
                RecordAtom::Annotation(ann) => match &ann.criterion {
                    AnnotationCriterion::Text { .. }
                    | AnnotationCriterion::WholeWord(_)
                    | AnnotationCriterion::Kind(chessdb::annotation::Kind::Text) => {
                        need_comments = true;
                    }
                    AnnotationCriterion::Kind(chessdb::annotation::Kind::Symbol)
                    | AnnotationCriterion::Symbol(_) => {
                        need_nags = true;
                    }
                    AnnotationCriterion::Any => {
                        need_any_ann = true;
                    }
                    _ => {}
                },
                _ => {}
            }
        }
        Self {
            eligibility: query.eligibility(),
            exact_checks,
            white_hash,
            black_hash,
            event_hash,
            site_hash,
            need_comments,
            need_nags,
            need_any_ann,
        }
    }

    #[inline]
    fn accepts(&self, entry: &DiskRecordEntry, scratch: &mut String) -> bool {
        if (entry.flags & FLAG_RECORD_KIND_EXACT) != 0 {
            let kind = if (entry.flags & FLAG_IS_ANALYSIS) != 0 {
                chessdb::record::records::RecordKind::Analysis
            } else {
                chessdb::record::records::RecordKind::Game
            };
            if !self.eligibility.accepts(kind) {
                return false;
            }
        }
        if (entry.flags & FLAG_HAS_NON_EXACT) != 0 {
            return true;
        }
        if let Some(h) = self.white_hash
            && entry.white_hash != h
        {
            return false;
        }
        if let Some(h) = self.black_hash
            && entry.black_hash != h
        {
            return false;
        }
        if let Some(h) = self.event_hash
            && entry.event_hash != h
        {
            return false;
        }
        if let Some(h) = self.site_hash
            && entry.site_hash != h
        {
            return false;
        }
        if self.need_comments && (entry.flags & FLAG_HAS_COMMENTS) == 0 {
            return false;
        }
        if self.need_nags && (entry.flags & FLAG_HAS_NAGS) == 0 {
            return false;
        }
        if self.need_any_ann && (entry.flags & (FLAG_HAS_COMMENTS | FLAG_HAS_NAGS)) == 0 {
            return false;
        }
        for chk in &self.exact_checks {
            if let Some(t) = chk.eval(entry, scratch)
                && t != Truth::Yes
            {
                return false;
            }
        }
        true
    }
}

/// Pre-aggregated hot opening tree row (48 bytes on disk, sorted by `(pos_key, move_word)`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HotTreeEntry {
    pub pos_key: u64,
    pub move_word: u16,
    pub games: u32,
    pub white_wins: u32,
    pub draws: u32,
    pub black_wins: u32,
    pub elo_sum: u64,
    pub elo_count: u32,
    pub best_elo: u32,
    pub first_year: u16,
    pub last_year: u16,
}

impl HotTreeEntry {
    fn encode(&self) -> [u8; TREE_ENTRY_STRIDE] {
        let mut b = [0u8; TREE_ENTRY_STRIDE];
        b[0..8].copy_from_slice(&self.pos_key.to_le_bytes());
        b[8..10].copy_from_slice(&self.move_word.to_le_bytes());
        b[12..16].copy_from_slice(&self.games.to_le_bytes());
        b[16..20].copy_from_slice(&self.white_wins.to_le_bytes());
        b[20..24].copy_from_slice(&self.draws.to_le_bytes());
        b[24..28].copy_from_slice(&self.black_wins.to_le_bytes());
        b[28..36].copy_from_slice(&self.elo_sum.to_le_bytes());
        b[36..40].copy_from_slice(&self.elo_count.to_le_bytes());
        b[40..44].copy_from_slice(&self.best_elo.to_le_bytes());
        b[44..46].copy_from_slice(&self.first_year.to_le_bytes());
        b[46..48].copy_from_slice(&self.last_year.to_le_bytes());
        b
    }

    fn decode(b: &[u8]) -> Self {
        Self {
            pos_key: u64::from_le_bytes(b[0..8].try_into().unwrap()),
            move_word: u16::from_le_bytes(b[8..10].try_into().unwrap()),
            games: u32::from_le_bytes(b[12..16].try_into().unwrap()),
            white_wins: u32::from_le_bytes(b[16..20].try_into().unwrap()),
            draws: u32::from_le_bytes(b[20..24].try_into().unwrap()),
            black_wins: u32::from_le_bytes(b[24..28].try_into().unwrap()),
            elo_sum: u64::from_le_bytes(b[28..36].try_into().unwrap()),
            elo_count: u32::from_le_bytes(b[36..40].try_into().unwrap()),
            best_elo: u32::from_le_bytes(b[40..44].try_into().unwrap()),
            first_year: u16::from_le_bytes(b[44..46].try_into().unwrap()),
            last_year: u16::from_le_bytes(b[46..48].try_into().unwrap()),
        }
    }
}

/// Fast, deterministic 4-lane 64-bit hash (pure Rust, `#![forbid(unsafe_code)]`) used for
/// per-chunk tamper seals, posting-block seals, and per-record `.pgn` slice seals.
/// (End-to-end authentication of the header, full sidecar payload, and full `.pgn` source
/// uses FIPS 180-4 SHA-256.)
#[inline]
fn fnv1a_64(bytes: &[u8]) -> u64 {
    const P1: u64 = 0x9e3779b185ebca87;
    const P2: u64 = 0xc2b2ae3d27d4eb4f;
    const P3: u64 = 0x165667b19e3779f9;
    const P4: u64 = 0x85ebca77c2b2ae63;
    const P5: u64 = 0x27d4eb2f165667c5;

    let mut chunks = bytes.chunks_exact(32);
    let mut v1 = P1.wrapping_add(P2);
    let mut v2 = P2;
    let mut v3 = 0u64;
    let mut v4 = 0u64.wrapping_sub(P1);
    for c in &mut chunks {
        let w0 = u64::from_le_bytes(c[0..8].try_into().unwrap());
        let w1 = u64::from_le_bytes(c[8..16].try_into().unwrap());
        let w2 = u64::from_le_bytes(c[16..24].try_into().unwrap());
        let w3 = u64::from_le_bytes(c[24..32].try_into().unwrap());
        v1 = v1
            .wrapping_add(w0.wrapping_mul(P2))
            .rotate_left(31)
            .wrapping_mul(P1);
        v2 = v2
            .wrapping_add(w1.wrapping_mul(P2))
            .rotate_left(31)
            .wrapping_mul(P1);
        v3 = v3
            .wrapping_add(w2.wrapping_mul(P2))
            .rotate_left(31)
            .wrapping_mul(P1);
        v4 = v4
            .wrapping_add(w3.wrapping_mul(P2))
            .rotate_left(31)
            .wrapping_mul(P1);
    }
    let mut h = if bytes.len() >= 32 {
        v1.rotate_left(1)
            .wrapping_add(v2.rotate_left(7))
            .wrapping_add(v3.rotate_left(12))
            .wrapping_add(v4.rotate_left(18))
    } else {
        P5
    };
    h = h.wrapping_add(bytes.len() as u64);
    let mut rem = chunks.remainder();
    while rem.len() >= 8 {
        let w = u64::from_le_bytes(rem[0..8].try_into().unwrap());
        let k = w.wrapping_mul(P2).rotate_left(31).wrapping_mul(P1);
        h ^= k;
        h = h.rotate_left(27).wrapping_mul(P1).wrapping_add(P4);
        rem = &rem[8..];
    }
    for &b in rem {
        h ^= u64::from(b).wrapping_mul(P5);
        h = h.rotate_left(11).wrapping_mul(P1);
    }
    h ^= h >> 33;
    h = h.wrapping_mul(P2);
    h ^= h >> 29;
    h = h.wrapping_mul(P3);
    h ^ (h >> 32)
}

/// Folded FNV-1a 64-bit hash for STR text fields (`White`, `Black`, `Event`, `Site`) matching
/// `record_map::str_text_opt` (`""` and `"?"` map to `0`, all other values folded verbatim).
#[inline]
fn str_text_prefilter_hash(s: &str) -> u64 {
    if s.is_empty() || s == "?" {
        return 0;
    }
    let mut folded = String::with_capacity(s.len());
    chessdb::text::fold_into(s, &mut folded);
    let h = fnv1a_64(folded.as_bytes());
    if h == 0 { 1 } else { h }
}

/// Deterministic 64-bit position key over piece bitboards, turn, variant, and castling state.
#[inline]
pub fn position_key_from_board(b: &Board) -> u64 {
    let mut h = 0x9e3779b97f4a7c15u64;
    for color in [Color::White, Color::Black] {
        for role in [
            Role::Pawn,
            Role::Knight,
            Role::Bishop,
            Role::Rook,
            Role::Queen,
            Role::King,
        ] {
            h ^= b.piece_bb(color, role).wrapping_mul(0xbf58476d1ce4e5b9);
            h = h.rotate_left(27).wrapping_mul(0x94d049bb133111eb);
        }
    }
    let rights = b.castling_rights();
    let mut meta = u64::from(rights)
        | (u64::from(b.turn() == Color::Black) << 4)
        | (u64::from(b.is_chess960()) << 5);
    if b.is_chess960() && rights != 0 {
        for i in 0..4u8 {
            if rights & (1 << i) != 0 {
                meta |= (b.castling_rook_square(i).index() as u64) << (8 + i * 8);
            }
        }
    }
    h ^= meta.wrapping_mul(0xbf58476d1ce4e5b9);
    h ^= h >> 30;
    h = h.wrapping_mul(0xbf58476d1ce4e5b9);
    h ^= h >> 27;
    h = h.wrapping_mul(0x94d049bb133111eb);
    h ^ (h >> 31)
}

/// Identical deterministic 64-bit position key computed directly from a `chessdb::query::ExactPosition`.
#[inline]
pub fn position_key_from_exact(pos: &ExactPosition) -> u64 {
    let mut h = 0x9e3779b97f4a7c15u64;
    for color in [Color::White, Color::Black] {
        for role in [
            Role::Pawn,
            Role::Knight,
            Role::Bishop,
            Role::Rook,
            Role::Queen,
            Role::King,
        ] {
            h ^= pos.piece_bb(color, role).wrapping_mul(0xbf58476d1ce4e5b9);
            h = h.rotate_left(27).wrapping_mul(0x94d049bb133111eb);
        }
    }
    let rights = pos.castling_rights();
    let is_c960 = pos.variant() == Variant::Chess960;
    let mut meta = u64::from(rights)
        | (u64::from(pos.turn() == Color::Black) << 4)
        | (u64::from(is_c960) << 5);
    if is_c960 && rights != 0 {
        for i in 0..4u8 {
            if let Some(sq) = pos.castling_rook(i) {
                meta |= (sq.index() as u64) << (8 + i * 8);
            }
        }
    }
    h ^= meta.wrapping_mul(0xbf58476d1ce4e5b9);
    h ^= h >> 30;
    h = h.wrapping_mul(0xbf58476d1ce4e5b9);
    h ^= h >> 27;
    h = h.wrapping_mul(0x94d049bb133111eb);
    h ^ (h >> 31)
}

#[inline]
fn put_varint(out: &mut Vec<u8>, mut v: u64) {
    while v >= 0x80 {
        out.push((v as u8 & 0x7f) | 0x80);
        v >>= 7;
    }
    out.push(v as u8);
}

#[inline]
fn get_varint(buf: &[u8], pos: &mut usize) -> Result<u64, DiskIndexError> {
    let mut out = 0u64;
    let mut shift = 0u32;
    loop {
        if *pos >= buf.len() || shift >= 64 {
            return Err(DiskIndexError::Corrupt(
                "truncated varint in posting block".into(),
            ));
        }
        let b = buf[*pos];
        *pos += 1;
        out |= u64::from(b & 0x7f) << shift;
        if (b & 0x80) == 0 {
            return Ok(out);
        }
        shift += 7;
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Posting {
    pos_key: u64,
    game_id: u64,
    move_word: u16,
}

/// Delta-varint compressed block writer with 16-byte authenticated block headers
/// (`payload_len: u32`, `count: u32`, `block_hash: u64`).
struct PostingBlockWriter<W: Write> {
    out: W,
    buf: Vec<Posting>,
    payload: Vec<u8>,
    blocks: Vec<(u64, u64)>,
    bytes_written: u64,
    total_postings: u64,
}

impl<W: Write> PostingBlockWriter<W> {
    fn new(out: W) -> Self {
        Self {
            out,
            buf: Vec::with_capacity(BLOCK_ENTRIES),
            payload: Vec::with_capacity(BLOCK_ENTRIES * 8),
            blocks: Vec::new(),
            bytes_written: 0,
            total_postings: 0,
        }
    }

    #[inline]
    fn push(&mut self, p: Posting) -> io::Result<()> {
        self.buf.push(p);
        if self.buf.len() >= BLOCK_ENTRIES {
            self.flush_block()?;
        }
        Ok(())
    }

    fn flush_block(&mut self) -> io::Result<()> {
        if self.buf.is_empty() {
            return Ok(());
        }
        let first_key = self.buf[0].pos_key;
        self.blocks.push((first_key, self.bytes_written));
        self.payload.clear();
        let mut prev_key = 0u64;
        let mut prev_game = 0u64;
        for &p in &self.buf {
            let dk = p.pos_key - prev_key;
            put_varint(&mut self.payload, dk);
            let dg = if p.pos_key == prev_key {
                p.game_id - prev_game
            } else {
                p.game_id
            };
            put_varint(&mut self.payload, dg);
            self.payload.extend_from_slice(&p.move_word.to_le_bytes());
            prev_key = p.pos_key;
            prev_game = p.game_id;
        }
        let block_hash = fnv1a_64(&self.payload);
        let mut hdr = [0u8; POSTING_BLOCK_HEADER_LEN];
        hdr[0..4].copy_from_slice(&(self.payload.len() as u32).to_le_bytes());
        hdr[4..8].copy_from_slice(&(self.buf.len() as u32).to_le_bytes());
        hdr[8..16].copy_from_slice(&block_hash.to_le_bytes());
        self.out.write_all(&hdr)?;
        self.out.write_all(&self.payload)?;
        self.bytes_written += (POSTING_BLOCK_HEADER_LEN + self.payload.len()) as u64;
        self.total_postings += self.buf.len() as u64;
        self.buf.clear();
        Ok(())
    }

    #[allow(clippy::type_complexity)]
    fn finish(mut self) -> io::Result<(W, Vec<(u64, u64)>, u64, u64)> {
        self.flush_block()?;
        Ok((
            self.out,
            self.blocks,
            self.bytes_written,
            self.total_postings,
        ))
    }
}

/// Streaming reader for a delta-varint compressed temporary run file.
struct RunReader {
    reader: BufReader<File>,
    block: Vec<Posting>,
    idx: usize,
    payload: Vec<u8>,
}

impl RunReader {
    fn open(path: &Path) -> io::Result<Self> {
        let f = File::open(path)?;
        Ok(Self {
            reader: BufReader::with_capacity(64 * 1024, f),
            block: Vec::with_capacity(BLOCK_ENTRIES),
            idx: 0,
            payload: Vec::with_capacity(BLOCK_ENTRIES * 8),
        })
    }

    fn next_posting(&mut self) -> Result<Option<Posting>, DiskIndexError> {
        if self.idx < self.block.len() {
            let p = self.block[self.idx];
            self.idx += 1;
            return Ok(Some(p));
        }
        let mut hdr = [0u8; POSTING_BLOCK_HEADER_LEN];
        match self.reader.read_exact(&mut hdr) {
            Ok(()) => {}
            Err(e) if e.kind() == io::ErrorKind::UnexpectedEof => return Ok(None),
            Err(e) => return Err(e.into()),
        }
        let payload_len = u32::from_le_bytes(hdr[0..4].try_into().unwrap()) as usize;
        let count = u32::from_le_bytes(hdr[4..8].try_into().unwrap()) as usize;
        let expected_hash = u64::from_le_bytes(hdr[8..16].try_into().unwrap());
        if count > BLOCK_ENTRIES || payload_len > MAX_POSTING_BLOCK_PAYLOAD {
            return Err(DiskIndexError::Corrupt(
                "run block exceeds posting block bounds".into(),
            ));
        }
        self.payload.resize(payload_len, 0);
        self.reader.read_exact(&mut self.payload)?;
        if fnv1a_64(&self.payload) != expected_hash {
            return Err(DiskIndexError::Corrupt(
                "temporary run block checksum mismatch".into(),
            ));
        }
        decode_posting_block(&self.payload, count, &mut self.block)?;
        self.idx = 0;
        if self.block.is_empty() {
            Ok(None)
        } else {
            let p = self.block[0];
            self.idx = 1;
            Ok(Some(p))
        }
    }
}

fn decode_posting_block(
    payload: &[u8],
    count: usize,
    out: &mut Vec<Posting>,
) -> Result<(), DiskIndexError> {
    if count > BLOCK_ENTRIES || payload.len() > MAX_POSTING_BLOCK_PAYLOAD {
        return Err(DiskIndexError::Corrupt(
            "posting block count or payload exceeds limit".into(),
        ));
    }
    out.clear();
    out.reserve(count);
    let mut pos = 0usize;
    let mut prev_key = 0u64;
    let mut prev_game = 0u64;
    for _ in 0..count {
        let dk = get_varint(payload, &mut pos)?;
        let key = prev_key
            .checked_add(dk)
            .ok_or_else(|| DiskIndexError::Corrupt("posting key overflow".into()))?;
        let dg = get_varint(payload, &mut pos)?;
        let game_id = if key == prev_key {
            prev_game
                .checked_add(dg)
                .ok_or_else(|| DiskIndexError::Corrupt("posting game_id overflow".into()))?
        } else {
            dg
        };
        if pos + 2 > payload.len() {
            return Err(DiskIndexError::Corrupt(
                "truncated move word in posting block".into(),
            ));
        }
        let move_word = u16::from_le_bytes([payload[pos], payload[pos + 1]]);
        pos += 2;
        out.push(Posting {
            pos_key: key,
            game_id,
            move_word,
        });
        prev_key = key;
        prev_game = game_id;
    }
    if pos != payload.len() {
        return Err(DiskIndexError::Corrupt(
            "trailing unconsumed bytes in posting block".into(),
        ));
    }
    Ok(())
}

/// Pure-Rust incremental SHA-256 engine shared across build & verification passes.
struct Sha256State {
    state: [u32; 8],
    buf: [u8; 64],
    buf_len: usize,
    total_len: u64,
}

impl Sha256State {
    fn new() -> Self {
        Self {
            state: [
                0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
                0x5be0cd19,
            ],
            buf: [0u8; 64],
            buf_len: 0,
            total_len: 0,
        }
    }

    fn update(&mut self, mut data: &[u8]) {
        self.total_len = self.total_len.wrapping_add(data.len() as u64);
        if self.buf_len > 0 {
            let take = (64 - self.buf_len).min(data.len());
            self.buf[self.buf_len..self.buf_len + take].copy_from_slice(&data[..take]);
            self.buf_len += take;
            data = &data[take..];
            if self.buf_len == 64 {
                let blk = self.buf;
                sha256_compress(&mut self.state, &blk);
                self.buf_len = 0;
            }
        }
        while data.len() >= 64 {
            sha256_compress(&mut self.state, &data[..64]);
            data = &data[64..];
        }
        if !data.is_empty() {
            self.buf[..data.len()].copy_from_slice(data);
            self.buf_len = data.len();
        }
    }

    fn finish(mut self) -> ([u8; 32], u64) {
        let bit_len = self.total_len.wrapping_mul(8);
        self.buf[self.buf_len] = 0x80;
        self.buf_len += 1;
        if self.buf_len > 56 {
            self.buf[self.buf_len..64].fill(0);
            let blk = self.buf;
            sha256_compress(&mut self.state, &blk);
            self.buf_len = 0;
        }
        self.buf[self.buf_len..56].fill(0);
        self.buf[56..64].copy_from_slice(&bit_len.to_be_bytes());
        let blk = self.buf;
        sha256_compress(&mut self.state, &blk);
        let mut out = [0u8; 32];
        for (i, w) in self.state.iter().enumerate() {
            out[i * 4..i * 4 + 4].copy_from_slice(&w.to_be_bytes());
        }
        (out, self.total_len)
    }
}

fn sha256_slice(data: &[u8]) -> [u8; 32] {
    let mut s = Sha256State::new();
    s.update(data);
    s.finish().0
}

struct Sha256Reader<R> {
    inner: R,
    hasher: Sha256State,
}

impl<R: Read> Sha256Reader<R> {
    fn new(inner: R) -> Self {
        Self {
            inner,
            hasher: Sha256State::new(),
        }
    }

    fn finish(self) -> ([u8; 32], u64) {
        self.hasher.finish()
    }
}

impl<R: Read> Read for Sha256Reader<R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let n = self.inner.read(buf)?;
        if n > 0 {
            self.hasher.update(&buf[..n]);
        }
        Ok(n)
    }
}

struct Sha256Writer<W> {
    inner: W,
    hasher: Sha256State,
}

impl<W: Write> Sha256Writer<W> {
    fn new(inner: W) -> Self {
        Self {
            inner,
            hasher: Sha256State::new(),
        }
    }

    fn into_inner_and_sha(self) -> (W, [u8; 32], u64) {
        let (sha, len) = self.hasher.finish();
        (self.inner, sha, len)
    }
}

impl<W: Write> Write for Sha256Writer<W> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        let n = self.inner.write(buf)?;
        if n > 0 {
            self.hasher.update(&buf[..n]);
        }
        Ok(n)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.inner.flush()
    }
}

const SHA256_K: [u32; 64] = [
    0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
    0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
    0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
    0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
    0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
    0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
    0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
    0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
];

fn sha256_compress(state: &mut [u32; 8], chunk: &[u8]) {
    let mut w = [0u32; 64];
    for i in 0..16 {
        w[i] = u32::from_be_bytes([
            chunk[i * 4],
            chunk[i * 4 + 1],
            chunk[i * 4 + 2],
            chunk[i * 4 + 3],
        ]);
    }
    for i in 16..64 {
        let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
        let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
        w[i] = w[i - 16]
            .wrapping_add(s0)
            .wrapping_add(w[i - 7])
            .wrapping_add(s1);
    }
    let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h] = *state;
    for i in 0..64 {
        let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
        let ch = (e & f) ^ ((!e) & g);
        let t1 = h
            .wrapping_add(s1)
            .wrapping_add(ch)
            .wrapping_add(SHA256_K[i])
            .wrapping_add(w[i]);
        let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
        let maj = (a & b) ^ (a & c) ^ (b & c);
        let t2 = s0.wrapping_add(maj);
        h = g;
        g = f;
        f = e;
        e = d.wrapping_add(t1);
        d = c;
        c = b;
        b = a;
        a = t1.wrapping_add(t2);
    }
    state[0] = state[0].wrapping_add(a);
    state[1] = state[1].wrapping_add(b);
    state[2] = state[2].wrapping_add(c);
    state[3] = state[3].wrapping_add(d);
    state[4] = state[4].wrapping_add(e);
    state[5] = state[5].wrapping_add(f);
    state[6] = state[6].wrapping_add(g);
    state[7] = state[7].wrapping_add(h);
}

fn sha256_pinned_file(
    file: &File,
    expected_len: u64,
    cancel: &Cancel,
) -> Result<[u8; 32], DiskIndexError> {
    sha256_pinned_range(file, 0, expected_len, cancel)
}

fn sha256_pinned_range(
    file: &File,
    mut off: u64,
    expected_len: u64,
    cancel: &Cancel,
) -> Result<[u8; 32], DiskIndexError> {
    let mut hasher = Sha256State::new();
    let mut buf = vec![0u8; 64 * 1024];
    while off < expected_len {
        if cancel.check().is_err() {
            return Err(DiskIndexError::Cancelled);
        }
        let take = (expected_len - off).min(buf.len() as u64) as usize;
        read_exact_at(file, off, &mut buf[..take])?;
        hasher.update(&buf[..take]);
        off += take as u64;
    }
    Ok(hasher.finish().0)
}

fn unescape_tag_value(raw: &[u8]) -> Option<String> {
    if !raw.contains(&b'\\') {
        return std::str::from_utf8(raw).ok().map(ToOwned::to_owned);
    }
    let mut out = Vec::with_capacity(raw.len());
    let mut i = 0;
    while i < raw.len() {
        if raw[i] == b'\\' && i + 1 < raw.len() && (raw[i + 1] == b'\\' || raw[i + 1] == b'"') {
            out.push(raw[i + 1]);
            i += 2;
        } else {
            out.push(raw[i]);
            i += 1;
        }
    }
    String::from_utf8(out).ok()
}

/// Fast single-record visitor used during disk index build to extract the compact 80-byte
/// metadata summary + mainline position postings without allocating `Game` trees.
struct RecordIndexer<'a> {
    game_id: u64,
    max_plies: usize,
    parse_mode: ParseMode,
    dup_policy: DuplicateTagPolicy,
    variant_mode: VariantMode,
    null_move_policy: pgnvault_core::policy::NullMovePolicy,
    suffix_policy: SuffixPolicy,
    board: Board,
    board_ready: bool,
    fen_buf: Option<String>,
    variant_tag: Option<String>,
    flags: u32,
    plies: u16,
    year: u16,
    month: u8,
    day: u8,
    white_elo: u32,
    black_elo: u32,
    eco: [u8; 4],
    white_hash: u64,
    black_hash: u64,
    event_hash: u64,
    site_hash: u64,
    result_tag: Option<String>,
    movetext_term: Option<GameTermination>,
    seen_mask: u32,
    rav_depth: usize,
    postings: &'a mut Vec<Posting>,
    pending_key: Option<u64>,
    failed: bool,
}

const SEEN_WHITE: u32 = 1 << 0;
const SEEN_BLACK: u32 = 1 << 1;
const SEEN_EVENT: u32 = 1 << 2;
const SEEN_SITE: u32 = 1 << 3;
const SEEN_DATE: u32 = 1 << 4;
const SEEN_WHITE_ELO: u32 = 1 << 5;
const SEEN_BLACK_ELO: u32 = 1 << 6;
const SEEN_ECO: u32 = 1 << 7;
const SEEN_RESULT: u32 = 1 << 8;
const SEEN_FEN: u32 = 1 << 9;
const SEEN_VARIANT: u32 = 1 << 10;
const SEEN_KIND: u32 = 1 << 11;

impl<'a> RecordIndexer<'a> {
    fn new(
        game_id: u64,
        max_plies: usize,
        config: &ReplayConfig,
        postings: &'a mut Vec<Posting>,
    ) -> Self {
        Self {
            game_id,
            max_plies,
            parse_mode: config.parse_options.parse_mode,
            dup_policy: config.parse_options.duplicate_tag_policy,
            variant_mode: config.variant_mode,
            null_move_policy: config.null_move_policy,
            suffix_policy: config.suffix_policy,
            board: Board::startpos(),
            board_ready: false,
            fen_buf: None,
            variant_tag: None,
            flags: FLAG_ECO_EXACT
                | FLAG_WHITE_ELO_EXACT
                | FLAG_BLACK_ELO_EXACT
                | FLAG_RESULT_EXACT
                | FLAG_DATE_EXACT
                | FLAG_RECORD_KIND_EXACT,
            plies: 0,
            year: 0,
            month: 0,
            day: 0,
            white_elo: 0,
            black_elo: 0,
            eco: [0; 4],
            white_hash: 0,
            black_hash: 0,
            event_hash: 0,
            site_hash: 0,
            result_tag: None,
            movetext_term: None,
            seen_mask: 0,
            rav_depth: 0,
            postings,
            pending_key: None,
            failed: false,
        }
    }

    fn mark_non_exact(&mut self, clear_exact_bit: u32) {
        self.flags &= !clear_exact_bit;
        self.flags |= FLAG_HAS_NON_EXACT;
    }

    /// Check duplicate tag policy for `bit`. Returns `false` if this tag should be ignored (`FirstWins`).
    fn accept_tag(&mut self, bit: u32, clear_exact_bit: u32) -> bool {
        if (self.seen_mask & bit) != 0 {
            match self.dup_policy {
                DuplicateTagPolicy::FirstWins => return false,
                DuplicateTagPolicy::LastWins => return true,
                DuplicateTagPolicy::ErrorOnDuplicate => {
                    self.mark_non_exact(clear_exact_bit);
                    return false;
                }
            }
        }
        self.seen_mask |= bit;
        true
    }

    fn ensure_board(&mut self) {
        if self.board_ready {
            return;
        }
        self.board_ready = true;
        if let Some(ref fen_str) = self.fen_buf {
            self.flags |= FLAG_CUSTOM_START;
            let var = match self.variant_mode {
                VariantMode::Standard => Variant::Standard,
                VariantMode::Chess960 => Variant::Chess960,
                VariantMode::AutoFromTag => {
                    let tag_c960 = self.variant_tag.as_deref().is_some_and(|v| {
                        let lo = v.to_ascii_lowercase();
                        lo.contains("960") || lo.contains("fischer")
                    });
                    let fen_c960 = fen_str.split_whitespace().nth(2).is_some_and(|c| {
                        c.bytes().any(|b| {
                            matches!(b, b'A'..=b'H' | b'a'..=b'h')
                                && !matches!(b, b'K' | b'Q' | b'k' | b'q')
                        })
                    });
                    if tag_c960 || fen_c960 {
                        Variant::Chess960
                    } else {
                        Variant::Standard
                    }
                }
            };
            if let Ok(b) = gigachess::fen::parse_fen_with_variant(fen_str, var) {
                self.board = b;
            } else {
                self.failed = true;
                self.flags |= FLAG_HAS_NON_EXACT;
                return;
            }
        }
        self.pending_key = Some(position_key_from_board(&self.board));
    }

    fn finish(mut self, pgn_offset: u64, pgn_len: u32, pgn_slice_hash: u64) -> DiskRecordEntry {
        if !self.failed
            && let Some(key) = self.pending_key.take()
            && (self.max_plies == 0 || (self.plies as usize) <= self.max_plies)
        {
            self.postings.push(Posting {
                pos_key: key,
                game_id: self.game_id,
                move_word: END_MOVE_WORD,
            });
        }

        // Resolve authoritative result matching `record_map::resolve_authoritative_result`
        let result_code = resolve_result_code(
            self.result_tag.as_deref(),
            self.movetext_term,
            self.parse_mode,
        );
        let final_code = match result_code {
            Some(c) => c,
            None => {
                self.mark_non_exact(FLAG_RESULT_EXACT);
                0
            }
        };

        DiskRecordEntry {
            pgn_offset,
            pgn_len,
            flags: (self.flags & !0x07) | (u32::from(final_code) & 0x07),
            mainline_plies: self.plies,
            year: self.year,
            month: self.month,
            day: self.day,
            white_elo: self.white_elo,
            black_elo: self.black_elo,
            eco: self.eco,
            white_hash: self.white_hash,
            black_hash: self.black_hash,
            event_hash: self.event_hash,
            site_hash: self.site_hash,
            pgn_slice_hash,
        }
    }
}

/// Returns `Some(0..=5)` when result is exact (0=Missing, 1=WhiteWin, 2=BlackWin, 3=Draw,
/// 4=Unfinished, 5=BothLost), or `None` when undecodable/contradictory (must fall back).
fn resolve_result_code(
    raw_tag: Option<&str>,
    movetext_term: Option<GameTermination>,
    mode: ParseMode,
) -> Option<u8> {
    let term_code = movetext_term.map(|m| match m {
        GameTermination::WhiteWins => 1u8,
        GameTermination::BlackWins => 2u8,
        GameTermination::Draw => 3u8,
        GameTermination::Star => 4u8,
    });
    let tag_code = match raw_tag.map(str::trim).filter(|s| !s.is_empty()) {
        None | Some("?") => Ok(0u8),
        Some("1-0") => Ok(1u8),
        Some("0-1") => Ok(2u8),
        Some("1/2-1/2") => Ok(3u8),
        Some("*") => Ok(4u8),
        Some("0-0") => Ok(5u8),
        Some(_) => Err(()),
    };
    match (tag_code, term_code) {
        (Ok(0), None) => Some(0),
        (Ok(0), Some(m)) => Some(m),
        (Ok(t), None) => Some(t),
        (Ok(t), Some(m)) => {
            if t == m {
                Some(t)
            } else if t == 5 && m == 4 {
                Some(5)
            } else if mode == ParseMode::Strict {
                None
            } else if m != 4 {
                Some(m)
            } else {
                Some(t)
            }
        }
        (Err(()), Some(m)) => {
            if mode == ParseMode::Strict {
                None
            } else {
                Some(m)
            }
        }
        (Err(()), None) => None,
    }
}

fn parse_date_compact(raw: &str) -> (u16, u8, u8) {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.starts_with('?') {
        return (0, 0, 0);
    }
    let mut parts = trimmed.split('.');
    let year = parts
        .next()
        .and_then(|s| s.parse::<u16>().ok())
        .filter(|&y| y > 0)
        .unwrap_or(0);
    if year == 0 {
        return (0, 0, 0);
    }
    let month = parts
        .next()
        .and_then(|s| s.parse::<u8>().ok())
        .filter(|m| (1..=12).contains(m))
        .unwrap_or(0);
    let day = if month > 0 {
        parts
            .next()
            .and_then(|s| s.parse::<u8>().ok())
            .filter(|d| (1..=31).contains(d))
            .unwrap_or(0)
    } else {
        0
    };
    let cand = PartialDate {
        year,
        month: (month > 0).then_some(month),
        day: (day > 0).then_some(day),
    };
    if cand.valid() {
        (year, month, day)
    } else {
        (0, 0, 0)
    }
}

impl PgnVisitor for RecordIndexer<'_> {
    fn tag(&mut self, name: &[u8], raw_value: &[u8]) -> std::ops::ControlFlow<()> {
        let Some(val) = unescape_tag_value(raw_value) else {
            self.flags |= FLAG_HAS_NON_EXACT;
            return std::ops::ControlFlow::Continue(());
        };
        match name {
            b"White" => {
                if self.accept_tag(SEEN_WHITE, 0) {
                    self.white_hash = str_text_prefilter_hash(&val);
                }
            }
            b"Black" => {
                if self.accept_tag(SEEN_BLACK, 0) {
                    self.black_hash = str_text_prefilter_hash(&val);
                }
            }
            b"Event" => {
                if self.accept_tag(SEEN_EVENT, 0) {
                    self.event_hash = str_text_prefilter_hash(&val);
                }
            }
            b"Site" => {
                if self.accept_tag(SEEN_SITE, 0) {
                    self.site_hash = str_text_prefilter_hash(&val);
                }
            }
            b"Date" => {
                if self.accept_tag(SEEN_DATE, FLAG_DATE_EXACT) {
                    let (y, m, d) = parse_date_compact(&val);
                    self.year = y;
                    self.month = m;
                    self.day = d;
                }
            }
            b"WhiteElo" => {
                if self.accept_tag(SEEN_WHITE_ELO, FLAG_WHITE_ELO_EXACT) {
                    let t = val.trim();
                    if t.is_empty() || t == "?" || t == "-" || t == "0" {
                        self.white_elo = 0;
                    } else if let Ok(v) = t.parse::<u32>()
                        && v > 0
                    {
                        self.white_elo = v;
                    } else {
                        self.white_elo = 0;
                        self.mark_non_exact(FLAG_WHITE_ELO_EXACT);
                    }
                }
            }
            b"BlackElo" => {
                if self.accept_tag(SEEN_BLACK_ELO, FLAG_BLACK_ELO_EXACT) {
                    let t = val.trim();
                    if t.is_empty() || t == "?" || t == "-" || t == "0" {
                        self.black_elo = 0;
                    } else if let Ok(v) = t.parse::<u32>()
                        && v > 0
                    {
                        self.black_elo = v;
                    } else {
                        self.black_elo = 0;
                        self.mark_non_exact(FLAG_BLACK_ELO_EXACT);
                    }
                }
            }
            b"ECO" => {
                if self.accept_tag(SEEN_ECO, FLAG_ECO_EXACT) {
                    // Matches `record_map::non_empty_opt`: empty string is Missing;
                    // verbatim ASCII up to 3 bytes (including `"?"`) is stored exact;
                    // longer or non-ASCII ECO clears FLAG_ECO_EXACT for authoritative fallback.
                    let b = val.as_bytes();
                    if b.is_empty() {
                        self.eco = [0; 4];
                        self.flags &= !FLAG_HAS_ECO;
                    } else if b.len() <= 3 && b.is_ascii() {
                        self.eco = [0; 4];
                        self.eco[0] = b.len() as u8;
                        self.eco[1..1 + b.len()].copy_from_slice(b);
                        self.flags |= FLAG_HAS_ECO;
                        if val.parse::<EcoCode>().is_err() {
                            self.flags |= FLAG_HAS_NON_EXACT;
                        }
                    } else {
                        self.eco = [0; 4];
                        self.flags |= FLAG_HAS_ECO;
                        self.mark_non_exact(FLAG_ECO_EXACT);
                    }
                }
            }
            b"Result" => {
                if self.accept_tag(SEEN_RESULT, FLAG_RESULT_EXACT) {
                    self.result_tag = Some(val);
                }
            }
            b"FEN" => {
                if self.accept_tag(SEEN_FEN, 0) {
                    self.fen_buf = Some(val);
                }
            }
            b"Variant" => {
                if self.accept_tag(SEEN_VARIANT, 0) {
                    self.variant_tag = Some(val);
                }
            }
            b"PgnVaultRecordKind" if self.accept_tag(SEEN_KIND, FLAG_RECORD_KIND_EXACT) => {
                let t = val.trim();
                if t.eq_ignore_ascii_case("analysis") {
                    self.flags |= FLAG_IS_ANALYSIS;
                } else if t.eq_ignore_ascii_case("game") {
                    self.flags &= !FLAG_IS_ANALYSIS;
                } else {
                    self.mark_non_exact(FLAG_RECORD_KIND_EXACT);
                }
            }
            _ => {}
        }
        std::ops::ControlFlow::Continue(())
    }

    fn begin_movetext(&mut self) -> std::ops::ControlFlow<()> {
        self.ensure_board();
        std::ops::ControlFlow::Continue(())
    }

    fn san(&mut self, san: &[u8], symbolic_nag: Option<u8>) -> std::ops::ControlFlow<()> {
        if symbolic_nag.is_some() {
            self.flags |= FLAG_HAS_NAGS;
        }
        if self.rav_depth > 0 || self.failed {
            return std::ops::ControlFlow::Continue(());
        }
        self.ensure_board();
        if self.failed {
            return std::ops::ControlFlow::Continue(());
        }
        match resolve_san_and_play_fast_bytes_with_castling_notation(
            &mut self.board,
            san,
            self.suffix_policy,
            self.null_move_policy,
            self.parse_mode.into(),
        ) {
            Ok(res) => {
                let ply_idx = self.plies as usize;
                if let Some(key) = self.pending_key.take()
                    && (self.max_plies == 0 || ply_idx < self.max_plies)
                {
                    self.postings.push(Posting {
                        pos_key: key,
                        game_id: self.game_id,
                        move_word: res.mv.word(),
                    });
                }
                self.plies = self.plies.saturating_add(1);
                if self.max_plies == 0 || (self.plies as usize) <= self.max_plies {
                    self.pending_key = Some(position_key_from_board(&self.board));
                }
            }
            Err(_) => {
                self.failed = true;
                self.flags |= FLAG_HAS_NON_EXACT;
                self.pending_key = None;
            }
        }
        std::ops::ControlFlow::Continue(())
    }

    fn nag(&mut self, _code: u16) -> std::ops::ControlFlow<()> {
        self.flags |= FLAG_HAS_NAGS;
        std::ops::ControlFlow::Continue(())
    }

    fn comment(
        &mut self,
        _style: pgnvault_core::lex::CommentStyle,
        _body: &[u8],
    ) -> std::ops::ControlFlow<()> {
        self.flags |= FLAG_HAS_COMMENTS;
        std::ops::ControlFlow::Continue(())
    }

    fn begin_variation(&mut self) -> std::ops::ControlFlow<()> {
        self.flags |= FLAG_HAS_VARIATIONS;
        self.rav_depth += 1;
        std::ops::ControlFlow::Continue(())
    }

    fn end_variation(&mut self) -> std::ops::ControlFlow<()> {
        self.rav_depth = self.rav_depth.saturating_sub(1);
        std::ops::ControlFlow::Continue(())
    }

    fn end_game(&mut self, _id: RecordId, status: RecordStatus) -> std::ops::ControlFlow<()> {
        if let RecordStatus::Terminated(m) | RecordStatus::RecoveredWithErrors(Some(m)) = status {
            self.movetext_term = Some(m);
        }
        std::ops::ControlFlow::Continue(())
    }
}

fn spill_compressed_run(postings: &mut Vec<Posting>, run_path: &Path) -> io::Result<u64> {
    postings.sort_unstable();
    postings.dedup_by(|b, a| a.pos_key == b.pos_key && a.game_id == b.game_id);
    let f = File::create(run_path)?;
    let mut bw = PostingBlockWriter::new(BufWriter::with_capacity(128 * 1024, f));
    for p in postings.drain(..) {
        bw.push(p)?;
    }
    let (mut w, _, bytes_written, _) = bw.finish()?;
    w.flush()?;
    Ok(bytes_written)
}

/// Build a disposable, end-to-end SHA-256-authenticated disk-backed sidecar index (`PVIDX002`)
/// directly from an original immutable `.pgn` file using bounded memory and bounded scratch disk.
pub fn build_disk_index(
    pgn_path: &Path,
    sidecar_path: &Path,
    config: &DiskIndexConfig,
    cancel: &Cancel,
) -> Result<DiskIndexBuildStats, DiskIndexError> {
    build_disk_index_optional(pgn_path, sidecar_path, config, None, cancel)
}
/// Build a disposable disk index bound to a specified publisher policy.
pub fn build_disk_index_with_dialect(
    pgn_path: &Path,
    sidecar_path: &Path,
    config: &DiskIndexConfig,
    dialect: &PublisherDialect,
    cancel: &Cancel,
) -> Result<DiskIndexBuildStats, DiskIndexError> {
    build_disk_index_optional(pgn_path, sidecar_path, config, Some(dialect), cancel)
}
fn build_disk_index_optional(
    pgn_path: &Path,
    sidecar_path: &Path,
    config: &DiskIndexConfig,
    dialect: Option<&PublisherDialect>,
    cancel: &Cancel,
) -> Result<DiskIndexBuildStats, DiskIndexError> {
    if cancel.check().is_err() {
        return Err(DiskIndexError::Cancelled);
    }
    let parent = sidecar_path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    fs::create_dir_all(parent)?;
    let scratch_base = config.scratch_dir.as_deref().unwrap_or(parent);
    fs::create_dir_all(scratch_base)?;

    let pid = std::process::id();
    let nonce = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let tmp_dir = scratch_base.join(format!(".pvidx-build-{pid}-{nonce}"));
    fs::create_dir_all(&tmp_dir)?;

    let result = build_disk_index_inner(pgn_path, sidecar_path, &tmp_dir, config, dialect, cancel);
    let _ = fs::remove_dir_all(&tmp_dir);
    result
}

fn build_disk_index_inner(
    pgn_path: &Path,
    sidecar_path: &Path,
    tmp_dir: &Path,
    config: &DiskIndexConfig,
    dialect: Option<&PublisherDialect>,
    cancel: &Cancel,
) -> Result<DiskIndexBuildStats, DiskIndexError> {
    let source_file = File::open(pgn_path)?;
    let mut sha_reader = Sha256Reader::new(BufReader::with_capacity(256 * 1024, source_file));

    let records_tmp = tmp_dir.join("records.bin");
    let mut rec_writer = BufWriter::with_capacity(256 * 1024, File::create(&records_tmp)?);

    let chunk_limit = config.chunk_postings_limit.max(65_536);
    let max_rec_budget = config
        .replay_config
        .parse_options
        .budget
        .max_working_memory_bytes as u64;
    let mut postings_buf: Vec<Posting> = Vec::with_capacity(chunk_limit.min(512_000));
    let mut run_paths: Vec<PathBuf> = Vec::new();
    let mut run_scratch_bytes = 0u64;
    let mut rec_scratch_bytes = 0u64;

    let mut record_count = 0u64;
    let mut custom_start_count = 0u64;
    let mut non_exact_count = 0u64;
    let mut max_record_bytes = 0u64;
    let mut parse_err: Option<DiskIndexError> = None;

    let mut scan_opts = config.replay_config.parse_options.clone();
    scan_opts.parse_mode = ParseMode::Tolerant;

    let _report = scan_partition_reader_with_observer(
        &mut sha_reader,
        &scan_opts,
        |span: RecordSpan, rec_slice: &[u8]| {
            if cancel.check().is_err() {
                parse_err = Some(DiskIndexError::Cancelled);
                return std::ops::ControlFlow::Break(());
            }
            let off = span.trimmed_range.start;
            let len = rec_slice.len();
            if len as u64 > max_rec_budget || len > u32::MAX as usize {
                parse_err = Some(DiskIndexError::Corrupt(format!(
                    "record {record_count} length {len} exceeds max_record_bytes budget {max_rec_budget}"
                )));
                return std::ops::ControlFlow::Break(());
            }
            let slice_hash = fnv1a_64(rec_slice);
            max_record_bytes = max_record_bytes.max(len as u64);

            let gid = record_count;
            let mut indexer = RecordIndexer::new(
                gid,
                config.max_position_plies as usize,
                &config.replay_config,
                &mut postings_buf,
            );
            if let Some(dialect) = dialect {
                // Validate full authoritative replay before committing postings; unknown/malformed
                // SAN is not silently omitted by the opt-in indexing path.
                if let Err(e) = build_indexed_record_with_optional_dialect(
                    rec_slice,
                    span,
                    &config.replay_config,
                    Some(dialect),
                    false,
                ) {
                    parse_err = Some(DiskIndexError::Corrupt(format!(
                        "publisher index record: {e}"
                    )));
                    return std::ops::ControlFlow::Break(());
                }
                let report =
                    visit_pgn_bytes_with_dialect(rec_slice, &scan_opts, dialect, &mut indexer);
                if !report.decoder_verified || report.error_records > 0 {
                    parse_err = Some(DiskIndexError::Corrupt(
                        "publisher index lexical error".into(),
                    ));
                    return std::ops::ControlFlow::Break(());
                }
            } else {
                let _ = visit_pgn_bytes(rec_slice, &scan_opts, &mut indexer);
            }
            let entry = indexer.finish(off, len as u32, slice_hash);
            if (entry.flags & FLAG_CUSTOM_START) != 0 {
                custom_start_count += 1;
            }
            if (entry.flags & FLAG_HAS_NON_EXACT) != 0 {
                non_exact_count += 1;
            }
            if let Err(e) = rec_writer.write_all(&entry.encode()) {
                parse_err = Some(e.into());
                return std::ops::ControlFlow::Break(());
            }
            rec_scratch_bytes += RECORD_STRIDE as u64;
            record_count += 1;

            if postings_buf.len() >= chunk_limit {
                let rp = tmp_dir.join(format!("run_{:05}.bin", run_paths.len()));
                match spill_compressed_run(&mut postings_buf, &rp) {
                    Ok(sz) => {
                        run_scratch_bytes += sz;
                        run_paths.push(rp);
                    }
                    Err(e) => {
                        parse_err = Some(e.into());
                        return std::ops::ControlFlow::Break(());
                    }
                }
            }
            std::ops::ControlFlow::Continue(())
        },
    );

    if let Some(err) = parse_err {
        return Err(err);
    }
    rec_writer.flush()?;
    drop(rec_writer);

    let mut drain = [0u8; 16 * 1024];
    while sha_reader.read(&mut drain)? > 0 {}
    let (source_sha256, source_len) = sha_reader.finish();

    let mut peak_scratch_bytes = rec_scratch_bytes + run_scratch_bytes;
    let runs_merged;

    let pid = std::process::id();
    let nonce = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let tmp_out = sidecar_path.with_extension(format!("pvidx.tmp.{pid}.{nonce}"));
    let mut raw_out = File::create(&tmp_out)?;
    raw_out.write_all(&[0u8; HEADER_LEN])?;

    // Stream ALL payload bytes [HEADER_LEN..EOF] through Sha256Writer in one sequential pass.
    let mut payload_writer = Sha256Writer::new(BufWriter::with_capacity(256 * 1024, raw_out));

    let records_offset = HEADER_LEN as u64;
    let mut compact_stats: Vec<u32> = Vec::with_capacity(record_count as usize);
    {
        let mut rf = BufReader::with_capacity(256 * 1024, File::open(&records_tmp)?);
        let mut rbuf = [0u8; RECORD_STRIDE];
        for _ in 0..record_count {
            rf.read_exact(&mut rbuf)?;
            payload_writer.write_all(&rbuf)?;
            let e = DiskRecordEntry::decode_unchecked(&rbuf);
            let elo = match (e.white_elo > 0, e.black_elo > 0) {
                (true, true) => ((e.white_elo + e.black_elo) / 2).min(8191),
                (true, false) => e.white_elo.min(8191),
                (false, true) => e.black_elo.min(8191),
                (false, false) => 0,
            };
            let yr = e.year.min(16383) as u32;
            let packed = (u32::from(e.result_code()) & 0x7) | (yr << 3) | (elo << 17);
            compact_stats.push(packed);
        }
    }
    let _ = fs::remove_file(&records_tmp);

    let postings_offset = records_offset + record_count * RECORD_STRIDE as u64;
    let hot_thresh = config.hot_tree_threshold.max(1) as u32;
    let mut hot_tree: Vec<HotTreeEntry> = Vec::new();

    let flush_pos_group =
        |pos_key: u64, group: &[(u64, u16)], stats: &[u32], hot_tree: &mut Vec<HotTreeEntry>| {
            if (group.len() as u32) < hot_thresh {
                return;
            }
            let mut by_move: Vec<(u16, HotTreeEntry)> = Vec::new();
            let mut total = HotTreeEntry {
                pos_key,
                move_word: END_MOVE_WORD,
                games: 0,
                white_wins: 0,
                draws: 0,
                black_wins: 0,
                elo_sum: 0,
                elo_count: 0,
                best_elo: 0,
                first_year: u16::MAX,
                last_year: 0,
            };
            for &(gid, mv) in group {
                let packed = stats.get(gid as usize).copied().unwrap_or(0);
                let res = (packed & 0x7) as u8;
                let yr = ((packed >> 3) & 0x3FFF) as u16;
                let elo = (packed >> 17) & 0x1FFF;
                let observe = |acc: &mut HotTreeEntry| {
                    acc.games += 1;
                    match res {
                        1 => acc.white_wins += 1,
                        2 => acc.black_wins += 1,
                        3 => acc.draws += 1,
                        _ => {}
                    }
                    if elo > 0 {
                        acc.elo_sum += u64::from(elo);
                        acc.elo_count += 1;
                        if elo > acc.best_elo {
                            acc.best_elo = elo;
                        }
                    }
                    if yr > 0 {
                        if yr < acc.first_year {
                            acc.first_year = yr;
                        }
                        if yr > acc.last_year {
                            acc.last_year = yr;
                        }
                    }
                };
                observe(&mut total);
                if mv != END_MOVE_WORD {
                    if let Some((_, entry)) = by_move.iter_mut().find(|(m, _)| *m == mv) {
                        observe(entry);
                    } else {
                        let mut entry = HotTreeEntry {
                            pos_key,
                            move_word: mv,
                            games: 0,
                            white_wins: 0,
                            draws: 0,
                            black_wins: 0,
                            elo_sum: 0,
                            elo_count: 0,
                            best_elo: 0,
                            first_year: u16::MAX,
                            last_year: 0,
                        };
                        observe(&mut entry);
                        by_move.push((mv, entry));
                    }
                }
            }
            by_move.sort_unstable_by_key(|(m, _)| *m);
            for (_, mut e) in by_move {
                if e.first_year == u16::MAX {
                    e.first_year = 0;
                }
                hot_tree.push(e);
            }
            if total.first_year == u16::MAX {
                total.first_year = 0;
            }
            hot_tree.push(total);
        };

    let mut bw = PostingBlockWriter::new(payload_writer);
    let mut cur_key: Option<u64> = None;
    let mut cur_group: Vec<(u64, u16)> = Vec::new();
    let mut last_emitted: Option<(u64, u64)> = None;

    if run_paths.is_empty() {
        runs_merged = 0;
        postings_buf.sort_unstable();
        postings_buf.dedup_by(|b, a| a.pos_key == b.pos_key && a.game_id == b.game_id);
        for p in postings_buf.drain(..) {
            if cur_key != Some(p.pos_key) {
                if let Some(k) = cur_key {
                    flush_pos_group(k, &cur_group, &compact_stats, &mut hot_tree);
                    cur_group.clear();
                }
                cur_key = Some(p.pos_key);
            }
            cur_group.push((p.game_id, p.move_word));
            bw.push(p)?;
        }
    } else {
        if !postings_buf.is_empty() {
            let rp = tmp_dir.join(format!("run_{:05}.bin", run_paths.len()));
            let sz = spill_compressed_run(&mut postings_buf, &rp)?;
            run_scratch_bytes += sz;
            run_paths.push(rp);
        }
        postings_buf.shrink_to_fit();
        peak_scratch_bytes = peak_scratch_bytes.max(run_scratch_bytes);
        runs_merged = run_paths.len();

        let mut readers: Vec<RunReader> = Vec::with_capacity(run_paths.len());
        let mut heap: BinaryHeap<Reverse<(Posting, usize)>> =
            BinaryHeap::with_capacity(run_paths.len());
        for (i, rp) in run_paths.iter().enumerate() {
            let mut rr = RunReader::open(rp)?;
            if let Some(p) = rr.next_posting()? {
                heap.push(Reverse((p, i)));
            }
            readers.push(rr);
        }
        let mut steps = 0u64;
        while let Some(Reverse((p, idx))) = heap.pop() {
            steps += 1;
            if steps.is_multiple_of(65_536) && cancel.check().is_err() {
                let _ = fs::remove_file(&tmp_out);
                return Err(DiskIndexError::Cancelled);
            }
            if let Some(nxt) = readers[idx].next_posting()? {
                heap.push(Reverse((nxt, idx)));
            }
            if last_emitted == Some((p.pos_key, p.game_id)) {
                continue;
            }
            last_emitted = Some((p.pos_key, p.game_id));
            if cur_key != Some(p.pos_key) {
                if let Some(k) = cur_key {
                    flush_pos_group(k, &cur_group, &compact_stats, &mut hot_tree);
                    cur_group.clear();
                }
                cur_key = Some(p.pos_key);
            }
            cur_group.push((p.game_id, p.move_word));
            bw.push(p)?;
        }
        drop(readers);
        for rp in &run_paths {
            let _ = fs::remove_file(rp);
        }
    }
    if let Some(k) = cur_key {
        flush_pos_group(k, &cur_group, &compact_stats, &mut hot_tree);
    }

    let (mut payload_writer, blocks, postings_bytes, total_postings) = bw.finish()?;
    let blocks_offset = postings_offset + postings_bytes;
    for &(first_key, rel_off) in &blocks {
        payload_writer.write_all(&first_key.to_le_bytes())?;
        payload_writer.write_all(&rel_off.to_le_bytes())?;
    }
    let tree_offset = blocks_offset + (blocks.len() as u64) * (BLOCK_INDEX_STRIDE as u64);
    for e in &hot_tree {
        payload_writer.write_all(&e.encode())?;
    }
    payload_writer.write_all(&END_MAGIC)?;
    payload_writer.flush()?;

    let (buf_writer, payload_sha256, payload_len) = payload_writer.into_inner_and_sha();
    let mut raw_file = buf_writer
        .into_inner()
        .map_err(|e| DiskIndexError::Io(e.to_string()))?;
    let total_file_len = HEADER_LEN as u64 + payload_len;
    let header = IndexHeader {
        format_version: FORMAT_VERSION,
        max_position_plies: config.max_position_plies,
        hot_tree_threshold: config.hot_tree_threshold,
        record_count,
        source_len,
        source_sha256,
        records_offset,
        postings_offset,
        blocks_offset,
        block_count: blocks.len() as u64,
        tree_offset,
        tree_count: hot_tree.len() as u64,
        custom_start_count,
        config_fingerprint: optional_fingerprint(&config.replay_config, dialect),
        payload_sha256,
        total_file_len,
        max_record_bytes,
        total_postings,
        non_exact_count,
    };
    raw_file.seek(SeekFrom::Start(0))?;
    raw_file.write_all(&header.encode())?;
    raw_file.sync_all()?;
    let index_bytes = raw_file.metadata()?.len();
    debug_assert_eq!(index_bytes, total_file_len);
    drop(raw_file);

    // Atomic replacement (on Windows, remove existing destination first if present)
    #[cfg(windows)]
    if sidecar_path.exists() {
        let _ = fs::remove_file(sidecar_path);
    }
    fs::rename(&tmp_out, sidecar_path).inspect_err(|_| {
        let _ = fs::remove_file(&tmp_out);
    })?;
    sync_parent_dir(sidecar_path);

    Ok(DiskIndexBuildStats {
        records: record_count,
        total_postings,
        posting_blocks: blocks.len() as u64,
        hot_tree_entries: hot_tree.len() as u64,
        runs_merged,
        peak_scratch_bytes,
        index_bytes,
        source_bytes: source_len,
        source_sha256,
        payload_sha256,
    })
}

/// Verified per-section in-memory integrity seals built during `open()`'s single-pass SHA-256
/// verification. Consumes < 50 KiB RAM at 1M games and prevents post-open in-place tampering.
#[derive(Debug)]
struct SidecarIntegritySeals {
    record_chunk_hashes: Vec<u64>,
    posting_block_hashes: Vec<u64>,
    block_dir_chunk_hashes: Vec<u64>,
    tree_chunk_hashes: Vec<u64>,
}

/// Single-pass end-to-end verification of the entire sidecar payload `[HEADER_LEN..EOF]`:
/// verifies SHA-256 over every byte, trailing `END_MAGIC`, every record offset/len/budget,
/// every posting block header/checksum/bounds, every block directory entry, and monotonic keys.
fn verify_sidecar_payload_and_build_seals(
    sf: &File,
    header: &IndexHeader,
    cancel: &Cancel,
) -> Result<SidecarIntegritySeals, DiskIndexError> {
    let mut sha = Sha256State::new();

    // 1. Records section: validate every DiskRecordEntry and hash each RECORD_CHUNK_LEN chunk
    let rec_chunks = (header.record_count as usize).div_ceil(RECORD_CHUNK_LEN);
    let mut record_chunk_hashes = Vec::with_capacity(rec_chunks);
    let mut rec_buf = vec![0u8; RECORD_CHUNK_LEN * RECORD_STRIDE];
    let mut off = header.records_offset;
    let mut remaining_recs = header.record_count;
    while remaining_recs > 0 {
        if cancel.check().is_err() {
            return Err(DiskIndexError::Cancelled);
        }
        let take = (remaining_recs as usize).min(RECORD_CHUNK_LEN);
        let bytes = take * RECORD_STRIDE;
        let slice = &mut rec_buf[..bytes];
        read_exact_at(sf, off, slice)?;
        sha.update(slice);
        record_chunk_hashes.push(fnv1a_64(slice));
        for i in 0..take {
            let _ = DiskRecordEntry::decode_checked(
                &slice[i * RECORD_STRIDE..(i + 1) * RECORD_STRIDE],
                header.source_len,
                header.max_record_bytes,
            )?;
        }
        off += bytes as u64;
        remaining_recs -= take as u64;
    }
    debug_assert_eq!(off, header.postings_offset);

    // 2. Postings section: validate every block header, payload bounds, checksum, and block count
    let mut posting_block_hashes = Vec::with_capacity(header.block_count as usize);
    let mut expected_block_rel_offs = Vec::with_capacity(header.block_count as usize);
    let mut payload_buf = Vec::new();
    let mut blk_hdr = [0u8; POSTING_BLOCK_HEADER_LEN];
    let mut total_postings_seen = 0u64;
    for _ in 0..header.block_count {
        if cancel.check().is_err() {
            return Err(DiskIndexError::Cancelled);
        }
        if off
            .checked_add(POSTING_BLOCK_HEADER_LEN as u64)
            .is_none_or(|e| e > header.blocks_offset)
        {
            return Err(DiskIndexError::Corrupt(
                "posting block header overflows postings section".into(),
            ));
        }
        expected_block_rel_offs.push(off - header.postings_offset);
        read_exact_at(sf, off, &mut blk_hdr)?;
        sha.update(&blk_hdr);
        let payload_len = u32::from_le_bytes(blk_hdr[0..4].try_into().unwrap()) as usize;
        let count = u32::from_le_bytes(blk_hdr[4..8].try_into().unwrap()) as usize;
        let block_hash = u64::from_le_bytes(blk_hdr[8..16].try_into().unwrap());
        if count == 0 || count > BLOCK_ENTRIES || payload_len > MAX_POSTING_BLOCK_PAYLOAD {
            return Err(DiskIndexError::Corrupt(format!(
                "invalid posting block bounds (count={count}, payload_len={payload_len})"
            )));
        }
        off += POSTING_BLOCK_HEADER_LEN as u64;
        if off
            .checked_add(payload_len as u64)
            .is_none_or(|e| e > header.blocks_offset)
        {
            return Err(DiskIndexError::Corrupt(
                "posting block payload overflows postings section".into(),
            ));
        }
        payload_buf.resize(payload_len, 0);
        read_exact_at(sf, off, &mut payload_buf)?;
        sha.update(&payload_buf);
        if fnv1a_64(&payload_buf) != block_hash {
            return Err(DiskIndexError::Corrupt(
                "posting block checksum mismatch during open".into(),
            ));
        }
        posting_block_hashes.push(block_hash);
        total_postings_seen = total_postings_seen.saturating_add(count as u64);
        off += payload_len as u64;
    }
    if off != header.blocks_offset {
        return Err(DiskIndexError::Corrupt(format!(
            "postings section end {off} does not match blocks_offset {}",
            header.blocks_offset
        )));
    }
    if total_postings_seen != header.total_postings {
        return Err(DiskIndexError::Corrupt(format!(
            "total_postings mismatch: scanned={total_postings_seen}, header={}",
            header.total_postings
        )));
    }

    // 3. Block directory section: validate monotonic first_key and exact rel_off match
    let bd_chunks = (header.block_count as usize).div_ceil(BLOCK_DIR_CHUNK_LEN);
    let mut block_dir_chunk_hashes = Vec::with_capacity(bd_chunks);
    let mut bd_buf = vec![0u8; BLOCK_DIR_CHUNK_LEN * BLOCK_INDEX_STRIDE];
    let mut blk_idx = 0usize;
    let mut prev_first_key = 0u64;
    let mut remaining_blks = header.block_count;
    while remaining_blks > 0 {
        if cancel.check().is_err() {
            return Err(DiskIndexError::Cancelled);
        }
        let take = (remaining_blks as usize).min(BLOCK_DIR_CHUNK_LEN);
        let bytes = take * BLOCK_INDEX_STRIDE;
        let slice = &mut bd_buf[..bytes];
        read_exact_at(sf, off, slice)?;
        sha.update(slice);
        block_dir_chunk_hashes.push(fnv1a_64(slice));
        for i in 0..take {
            let e = &slice[i * BLOCK_INDEX_STRIDE..(i + 1) * BLOCK_INDEX_STRIDE];
            let fk = u64::from_le_bytes(e[0..8].try_into().unwrap());
            let rel_off = u64::from_le_bytes(e[8..16].try_into().unwrap());
            if blk_idx > 0 && fk < prev_first_key {
                return Err(DiskIndexError::Corrupt(
                    "block directory first_key not non-decreasing".into(),
                ));
            }
            if rel_off != expected_block_rel_offs[blk_idx] {
                return Err(DiskIndexError::Corrupt(format!(
                    "block directory rel_off mismatch at block {blk_idx}"
                )));
            }
            prev_first_key = fk;
            blk_idx += 1;
        }
        off += bytes as u64;
        remaining_blks -= take as u64;
    }
    debug_assert_eq!(off, header.tree_offset);

    // 4. Hot opening tree section: validate monotonic pos_key and hash chunks
    let tree_chunks = (header.tree_count as usize).div_ceil(TREE_CHUNK_LEN);
    let mut tree_chunk_hashes = Vec::with_capacity(tree_chunks);
    let mut tree_buf = vec![0u8; TREE_CHUNK_LEN * TREE_ENTRY_STRIDE];
    let mut prev_tree_key = 0u64;
    let mut tree_idx = 0u64;
    let mut remaining_tree = header.tree_count;
    while remaining_tree > 0 {
        if cancel.check().is_err() {
            return Err(DiskIndexError::Cancelled);
        }
        let take = (remaining_tree as usize).min(TREE_CHUNK_LEN);
        let bytes = take * TREE_ENTRY_STRIDE;
        let slice = &mut tree_buf[..bytes];
        read_exact_at(sf, off, slice)?;
        sha.update(slice);
        tree_chunk_hashes.push(fnv1a_64(slice));
        for i in 0..take {
            let k = u64::from_le_bytes(
                slice[i * TREE_ENTRY_STRIDE..i * TREE_ENTRY_STRIDE + 8]
                    .try_into()
                    .unwrap(),
            );
            if tree_idx > 0 && k < prev_tree_key {
                return Err(DiskIndexError::Corrupt(
                    "hot opening tree keys not non-decreasing".into(),
                ));
            }
            prev_tree_key = k;
            tree_idx += 1;
        }
        off += bytes as u64;
        remaining_tree -= take as u64;
    }

    // 5. Trailing END_MAGIC sentinel & full payload SHA-256 verification
    let mut end_buf = [0u8; 8];
    read_exact_at(sf, off, &mut end_buf)?;
    sha.update(&end_buf);
    if end_buf != END_MAGIC {
        return Err(DiskIndexError::Corrupt(
            "missing trailing END_MAGIC sentinel".into(),
        ));
    }
    let (actual_payload_sha, _) = sha.finish();
    if actual_payload_sha != header.payload_sha256 {
        return Err(DiskIndexError::Corrupt(
            "sidecar payload SHA-256 mismatch".into(),
        ));
    }

    Ok(SidecarIntegritySeals {
        record_chunk_hashes,
        posting_block_hashes,
        block_dir_chunk_hashes,
        tree_chunk_hashes,
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct PinnedStamps {
    pgn: FileStamp,
    sidecar: FileStamp,
}

/// Bounded-memory, disk-indexed ChessDB database backed by pinned open descriptors to an
/// immutable `.pgn` file and a cryptographically verified `PVIDX002` sidecar index.
#[derive(Clone, Debug)]
pub struct DiskIndexedPgnDatabase {
    pgn_path: PathBuf,
    sidecar_path: PathBuf,
    pgn_file: Arc<File>,
    sidecar_file: Arc<File>,
    stamps: Arc<RwLock<PinnedStamps>>,
    source_seal: SourceContentSeal,
    header: IndexHeader,
    seals: Arc<SidecarIntegritySeals>,
    snapshot: Snapshot,
    replay_config: ReplayConfig,
    dialect: Option<PublisherDialect>,
}

impl DiskIndexedPgnDatabase {
    /// Open an existing `.pgn` + sidecar pair with strict end-to-end payload SHA-256,
    /// structural layout, `ReplayConfig` fingerprint, and source `.pgn` SHA-256 verification.
    ///
    /// Pins both open file descriptors so validated sessions never reopen by path (eliminating
    /// TOCTOU and silent switching to modified/replaced files). Fails closed on missing,
    /// stale, incompatible, truncated, or corrupted sidecars.
    pub fn open(
        pgn_path: impl AsRef<Path>,
        sidecar_path: impl AsRef<Path>,
        replay_config: ReplayConfig,
        cancel: &Cancel,
    ) -> Result<Self, DiskIndexError> {
        Self::open_optional(pgn_path, sidecar_path, replay_config, None, cancel)
    }
    /// Open with explicit policy. A sidecar built with another vocabulary or
    /// the default policy is rejected, never silently rebuilt.
    pub fn open_with_dialect(
        pgn_path: impl AsRef<Path>,
        sidecar_path: impl AsRef<Path>,
        replay_config: ReplayConfig,
        dialect: PublisherDialect,
        cancel: &Cancel,
    ) -> Result<Self, DiskIndexError> {
        Self::open_optional(pgn_path, sidecar_path, replay_config, Some(dialect), cancel)
    }
    fn open_optional(
        pgn_path: impl AsRef<Path>,
        sidecar_path: impl AsRef<Path>,
        replay_config: ReplayConfig,
        dialect: Option<PublisherDialect>,
        cancel: &Cancel,
    ) -> Result<Self, DiskIndexError> {
        if cancel.check().is_err() {
            return Err(DiskIndexError::Cancelled);
        }
        let pgn_path = pgn_path.as_ref().to_path_buf();
        let sidecar_path = sidecar_path.as_ref().to_path_buf();

        let sidecar_file = match File::open(&sidecar_path) {
            Ok(f) => f,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Err(DiskIndexError::Missing),
            Err(e) => return Err(e.into()),
        };
        let sidecar_stamp_before = FileStamp::from_file(&sidecar_file)?;
        let file_len = sidecar_stamp_before.len;
        if file_len < (HEADER_LEN + END_MAGIC.len()) as u64 {
            // Check legacy PVIDX001 prefix if at least 8 bytes exist
            if file_len >= 8 {
                let mut m = [0u8; 8];
                read_exact_at(&sidecar_file, 0, &mut m)?;
                if &m == b"PVIDX001" {
                    return Err(DiskIndexError::UnsupportedVersion(1));
                }
            }
            return Err(DiskIndexError::Corrupt(
                "sidecar shorter than header+footer".into(),
            ));
        }

        let mut hbuf = [0u8; HEADER_LEN];
        read_exact_at(&sidecar_file, 0, &mut hbuf)?;
        let header = IndexHeader::decode(&hbuf)?;

        let expected_cfg_fp = optional_fingerprint(&replay_config, dialect.as_ref());
        if header.config_fingerprint != expected_cfg_fp {
            return Err(DiskIndexError::ConfigMismatch);
        }

        header.validate_layout(
            file_len,
            replay_config.parse_options.budget.max_working_memory_bytes as u64,
        )?;

        // Open and verify source PGN on its pinned handle (zero TOCTOU)
        let pgn_file = File::open(&pgn_path)?;
        let pgn_stamp_before = FileStamp::from_file(&pgn_file)?;
        let actual_len = pgn_stamp_before.len;
        if actual_len != header.source_len {
            return Err(DiskIndexError::StaleSource {
                expected_len: header.source_len,
                actual_len,
            });
        }

        // Verify entire sidecar payload end-to-end (SHA-256 + bounds + per-chunk seals)
        let seals = verify_sidecar_payload_and_build_seals(&sidecar_file, &header, cancel)?;

        // Verify entire source PGN end-to-end on the pinned handle
        let actual_sha = sha256_pinned_file(&pgn_file, actual_len, cancel)?;
        if actual_sha != header.source_sha256 {
            return Err(DiskIndexError::StaleSource {
                expected_len: header.source_len,
                actual_len,
            });
        }

        // Build bounded source content seal for runtime same-size mutation detection
        let source_seal = if actual_len <= INLINE_VERIFY_MAX_BYTES {
            SourceContentSeal::Full(compute_full_fast_hash(&pgn_file, actual_len)?)
        } else {
            let mid_offset = (actual_len - SAMPLE_WINDOW_BYTES as u64) / 2;
            let window_hash = compute_sampled_window_hash(&pgn_file, actual_len, mid_offset)?;
            let coarse_full_hash = if actual_len <= COARSE_CLOCK_VERIFY_MAX_BYTES {
                Some(compute_full_fast_hash(&pgn_file, actual_len)?)
            } else {
                None
            };
            SourceContentSeal::Sampled {
                mid_offset,
                window_hash,
                coarse_full_hash,
            }
        };

        // Re-check pinned file stamps to catch concurrent in-place edits or truncation during open
        let sidecar_stamp_after = FileStamp::from_file(&sidecar_file)?;
        if sidecar_stamp_before != sidecar_stamp_after
            || sidecar_stamp_after.len != header.total_file_len
        {
            return Err(DiskIndexError::Corrupt(
                "sidecar file mutated during open".into(),
            ));
        }
        let pgn_stamp_after = FileStamp::from_file(&pgn_file)?;
        if pgn_stamp_before != pgn_stamp_after || pgn_stamp_after.len != header.source_len {
            return Err(DiskIndexError::StaleSource {
                expected_len: header.source_len,
                actual_len: pgn_stamp_after.len,
            });
        }

        let mut snap_fp = [0u8; 16];
        snap_fp.copy_from_slice(&header.source_sha256[0..16]);
        if let Some(d) = dialect.as_ref() {
            snap_fp = crate::policy_snapshot(snap_fp, &replay_config, d);
        }
        let snapshot = Snapshot {
            source: snap_fp,
            generation: 1,
        };

        Ok(Self {
            pgn_path,
            sidecar_path,
            pgn_file: Arc::new(pgn_file),
            sidecar_file: Arc::new(sidecar_file),
            stamps: Arc::new(RwLock::new(PinnedStamps {
                pgn: pgn_stamp_after,
                sidecar: sidecar_stamp_after,
            })),
            source_seal,
            header,
            seals: Arc::new(seals),
            snapshot,
            replay_config,
            dialect,
        })
    }

    /// Open a verified sidecar index, or explicitly rebuild it atomically when missing, stale,
    /// config-mismatched, legacy-versioned, or corrupted.
    pub fn open_or_build(
        pgn_path: impl AsRef<Path>,
        sidecar_path: impl AsRef<Path>,
        config: &DiskIndexConfig,
        cancel: &Cancel,
    ) -> Result<(Self, Option<DiskIndexBuildStats>), DiskIndexError> {
        let pgn_path = pgn_path.as_ref();
        let sidecar_path = sidecar_path.as_ref();
        match Self::open(pgn_path, sidecar_path, config.replay_config.clone(), cancel) {
            Ok(db) => Ok((db, None)),
            Err(
                DiskIndexError::Missing
                | DiskIndexError::StaleSource { .. }
                | DiskIndexError::ConfigMismatch
                | DiskIndexError::Corrupt(_)
                | DiskIndexError::UnsupportedVersion(_),
            ) => {
                let stats = build_disk_index(pgn_path, sidecar_path, config, cancel)?;
                let db = Self::open(pgn_path, sidecar_path, config.replay_config.clone(), cancel)?;
                Ok((db, Some(stats)))
            }
            Err(e) => Err(e),
        }
    }

    /// Explicitly open or rebuild an opted-in sidecar. Existing default APIs are unchanged.
    pub fn open_or_build_with_dialect(
        pgn_path: impl AsRef<Path>,
        sidecar_path: impl AsRef<Path>,
        config: &DiskIndexConfig,
        dialect: &PublisherDialect,
        cancel: &Cancel,
    ) -> Result<(Self, Option<DiskIndexBuildStats>), DiskIndexError> {
        let pgn_path = pgn_path.as_ref();
        let sidecar_path = sidecar_path.as_ref();
        match Self::open_with_dialect(
            pgn_path,
            sidecar_path,
            config.replay_config.clone(),
            dialect.clone(),
            cancel,
        ) {
            Ok(db) => Ok((db, None)),
            Err(
                DiskIndexError::Missing
                | DiskIndexError::StaleSource { .. }
                | DiskIndexError::ConfigMismatch
                | DiskIndexError::Corrupt(_)
                | DiskIndexError::UnsupportedVersion(_),
            ) => {
                let stats =
                    build_disk_index_with_dialect(pgn_path, sidecar_path, config, dialect, cancel)?;
                let db = Self::open_with_dialect(
                    pgn_path,
                    sidecar_path,
                    config.replay_config.clone(),
                    dialect.clone(),
                    cancel,
                )?;
                Ok((db, Some(stats)))
            }
            Err(e) => Err(e),
        }
    }

    /// Number of indexed PGN records.
    pub fn len(&self) -> u64 {
        self.header.record_count
    }

    pub fn is_empty(&self) -> bool {
        self.header.record_count == 0
    }

    pub fn snapshot(&self) -> Snapshot {
        self.snapshot
    }

    pub fn max_position_plies(&self) -> u16 {
        self.header.max_position_plies
    }

    pub fn pgn_path(&self) -> &Path {
        &self.pgn_path
    }

    pub fn sidecar_path(&self) -> &Path {
        &self.sidecar_path
    }

    pub fn source_sha256(&self) -> [u8; 32] {
        self.header.source_sha256
    }

    pub fn payload_sha256(&self) -> [u8; 32] {
        self.header.payload_sha256
    }

    fn current_stamps(&self) -> Result<PinnedStamps, DiskIndexError> {
        Ok(PinnedStamps {
            pgn: FileStamp::from_file(&self.pgn_file)?,
            sidecar: FileStamp::from_file(&self.sidecar_file)?,
        })
    }

    fn stale_source(&self, current: FileStamp) -> DiskIndexError {
        DiskIndexError::StaleSource {
            expected_len: self.header.source_len,
            actual_len: current.len,
        }
    }

    /// Usually only two pinned fstats under a shared lock. On Unix a link
    /// count decrease (e.g. atomic replacement at the path) may change ctime.
    /// Revalidate the exact original contents once and install the fresh
    /// stamp, shared by clones. Never ignore ctime indefinitely after unlink.
    /// Link count increases and all other unexplained changes fail closed.
    fn verify_stamps(&self, cancel: &Cancel) -> Result<FileStamp, DiskIndexError> {
        {
            let expected = self
                .stamps
                .read()
                .map_err(|_| DiskIndexError::Corrupt("pinned stamp lock poisoned".into()))?;
            let current = self.current_stamps()?;
            if *expected == current {
                return Ok(current.pgn);
            }
        }
        let mut expected = self
            .stamps
            .write()
            .map_err(|_| DiskIndexError::Corrupt("pinned stamp lock poisoned".into()))?;
        // Another reader may already have verified this transition.
        let current = self.current_stamps()?;
        let sidecar_changed = expected.sidecar != current.sidecar;
        let pgn_changed = expected.pgn != current.pgn;
        if sidecar_changed && !expected.sidecar.can_revalidate_unlink(&current.sidecar) {
            return Err(DiskIndexError::Corrupt(
                "pinned sidecar stamp changed".into(),
            ));
        }
        if pgn_changed && !expected.pgn.can_revalidate_unlink(&current.pgn) {
            return Err(self.stale_source(current.pgn));
        }
        if sidecar_changed {
            let mut header = [0u8; HEADER_LEN];
            read_exact_at(&self.sidecar_file, 0, &mut header)?;
            if header != self.header.encode()
                || sha256_pinned_range(
                    &self.sidecar_file,
                    HEADER_LEN as u64,
                    self.header.total_file_len,
                    cancel,
                )? != self.header.payload_sha256
            {
                return Err(DiskIndexError::Corrupt(
                    "pinned sidecar changed during unlink transition".into(),
                ));
            }
        }
        if pgn_changed
            && sha256_pinned_file(&self.pgn_file, self.header.source_len, cancel)?
                != self.header.source_sha256
        {
            return Err(self.stale_source(current.pgn));
        }
        let after = self.current_stamps()?;
        if after.sidecar != current.sidecar {
            return Err(DiskIndexError::Corrupt(
                "pinned sidecar changed during revalidation".into(),
            ));
        }
        if after.pgn != current.pgn {
            return Err(self.stale_source(after.pgn));
        }
        *expected = after;
        Ok(after.pgn)
    }

    /// Verify both pinned stamps and bounded source content seals. Large-file
    /// metadata scans require an immutable source; they are not cryptographic
    /// checks of every source byte on every query.
    fn verify_pinned_integrity(&self, cancel: &Cancel) -> Result<(), DiskIndexError> {
        let cur_pgn = self.verify_stamps(cancel)?;
        match self.source_seal {
            SourceContentSeal::Full(expected_hash) => {
                let actual_hash = compute_full_fast_hash(&self.pgn_file, self.header.source_len)?;
                if actual_hash != expected_hash {
                    return Err(DiskIndexError::StaleSource {
                        expected_len: self.header.source_len,
                        actual_len: cur_pgn.len,
                    });
                }
            }
            SourceContentSeal::Sampled {
                mid_offset,
                window_hash,
                coarse_full_hash,
            } => {
                let actual_win = compute_sampled_window_hash(
                    &self.pgn_file,
                    self.header.source_len,
                    mid_offset,
                )?;
                if actual_win != window_hash {
                    return Err(DiskIndexError::StaleSource {
                        expected_len: self.header.source_len,
                        actual_len: cur_pgn.len,
                    });
                }
                if let Some(expected_full) = coarse_full_hash
                    && (!cfg!(unix) || cur_pgn.within_coarse_clock_window())
                {
                    let actual_full =
                        compute_full_fast_hash(&self.pgn_file, self.header.source_len)?;
                    if actual_full != expected_full {
                        return Err(DiskIndexError::StaleSource {
                            expected_len: self.header.source_len,
                            actual_len: cur_pgn.len,
                        });
                    }
                }
            }
        }
        Ok(())
    }

    fn read_verified_tree_chunk(&self, chunk_idx: usize) -> Result<Vec<u8>, DiskIndexError> {
        let start = (chunk_idx * TREE_CHUNK_LEN) as u64;
        let take = ((self.header.tree_count - start) as usize).min(TREE_CHUNK_LEN);
        let bytes = take * TREE_ENTRY_STRIDE;
        let mut buf = vec![0u8; bytes];
        read_exact_at(
            &self.sidecar_file,
            self.header.tree_offset + start * TREE_ENTRY_STRIDE as u64,
            &mut buf,
        )?;
        let expected = *self
            .seals
            .tree_chunk_hashes
            .get(chunk_idx)
            .ok_or_else(|| DiskIndexError::Corrupt("tree chunk index out of range".into()))?;
        if fnv1a_64(&buf) != expected {
            return Err(DiskIndexError::Corrupt(format!(
                "hot opening tree chunk {chunk_idx} mutated after open"
            )));
        }
        Ok(buf)
    }

    /// Look up pre-aggregated hot opening tree rows directly from the pinned, verified sidecar
    /// handle for `target`. Never re-opens by path and verifies chunk tamper seals.
    pub fn lookup_hot_tree(
        &self,
        target: &ExactPosition,
    ) -> Result<Option<Vec<HotTreeEntry>>, DiskIndexError> {
        self.verify_pinned_integrity(&Cancel::default())?;
        if self.header.tree_count == 0 {
            return Ok(None);
        }
        let key = position_key_from_exact(target);
        let mut lo = 0u64;
        let mut hi = self.header.tree_count;
        let mut cached_chunk_idx: Option<usize> = None;
        let mut cached_chunk: Vec<u8> = Vec::new();

        let mut get_entry = |idx: u64| -> Result<HotTreeEntry, DiskIndexError> {
            let cidx = (idx as usize) / TREE_CHUNK_LEN;
            if cached_chunk_idx != Some(cidx) {
                cached_chunk = self.read_verified_tree_chunk(cidx)?;
                cached_chunk_idx = Some(cidx);
            }
            let local = (idx as usize) % TREE_CHUNK_LEN;
            Ok(HotTreeEntry::decode(
                &cached_chunk[local * TREE_ENTRY_STRIDE..(local + 1) * TREE_ENTRY_STRIDE],
            ))
        };

        while lo < hi {
            let mid = lo + (hi - lo) / 2;
            let e = get_entry(mid)?;
            if e.pos_key < key {
                lo = mid + 1;
            } else {
                hi = mid;
            }
        }
        if lo >= self.header.tree_count {
            self.verify_pinned_integrity(&Cancel::default())?;
            return Ok(None);
        }
        let mut rows = Vec::new();
        let mut idx = lo;
        while idx < self.header.tree_count {
            let e = get_entry(idx)?;
            if e.pos_key != key {
                break;
            }
            rows.push(e);
            idx += 1;
        }
        self.verify_pinned_integrity(&Cancel::default())?;
        if rows.is_empty() {
            Ok(None)
        } else {
            Ok(Some(rows))
        }
    }
}

/// Active read session over a [`DiskIndexedPgnDatabase`]. Uses the database's pinned `Arc<File>`
/// handles via positional I/O with a single 80 KiB verified record-chunk cache (bounded O(1) RAM).
pub struct DiskIndexedPgnSession<'a> {
    db: &'a DiskIndexedPgnDatabase,
    cancel: &'a Cancel,
    rec_chunk_cache: RefCell<Option<(usize, Vec<u8>)>>,
    bd_chunk_cache: RefCell<Option<(usize, Vec<u8>)>>,
}

impl<'a> DiskIndexedPgnSession<'a> {
    fn check_cancel(&self, q_cancel: Cancellation<'_>) -> Result<(), Error> {
        self.cancel.check()?;
        q_cancel.check().map_err(Error::from)?;
        Ok(())
    }

    #[inline]
    fn verify_snapshot_intact(&self) -> Result<(), Error> {
        self.db
            .verify_pinned_integrity(self.cancel)
            .map_err(Error::from)
    }

    fn read_verified_record_chunk(
        &self,
        chunk_idx: usize,
        dst: &mut Vec<u8>,
    ) -> Result<usize, Error> {
        let start_gid = (chunk_idx * RECORD_CHUNK_LEN) as u64;
        let take = ((self.db.header.record_count - start_gid) as usize).min(RECORD_CHUNK_LEN);
        let bytes = take * RECORD_STRIDE;
        dst.resize(bytes, 0);
        read_exact_at(
            &self.db.sidecar_file,
            self.db.header.records_offset + start_gid * RECORD_STRIDE as u64,
            &mut dst[..bytes],
        )
        .map_err(Error::from)?;
        let expected = *self
            .db
            .seals
            .record_chunk_hashes
            .get(chunk_idx)
            .ok_or_else(|| Error::Corrupt("record chunk index out of range".into()))?;
        if fnv1a_64(&dst[..bytes]) != expected {
            return Err(Error::Corrupt(format!(
                "sidecar record chunk {chunk_idx} mutated after open"
            )));
        }
        Ok(take)
    }

    fn read_disk_record_entry(&self, gid: u64) -> Result<DiskRecordEntry, Error> {
        if gid >= self.db.header.record_count {
            return Err(Error::NotFound);
        }
        let cidx = (gid as usize) / RECORD_CHUNK_LEN;
        let local = (gid as usize) % RECORD_CHUNK_LEN;
        let mut cache = self.rec_chunk_cache.borrow_mut();
        let needs_load = cache.as_ref().is_none_or(|(idx, _)| *idx != cidx);
        if needs_load {
            let mut buf = cache
                .take()
                .map(|(_, b)| b)
                .unwrap_or_else(|| Vec::with_capacity(RECORD_CHUNK_LEN * RECORD_STRIDE));
            self.read_verified_record_chunk(cidx, &mut buf)?;
            *cache = Some((cidx, buf));
        }
        let buf = &cache.as_ref().unwrap().1;
        DiskRecordEntry::decode_checked(
            &buf[local * RECORD_STRIDE..(local + 1) * RECORD_STRIDE],
            self.db.header.source_len,
            self.db.header.max_record_bytes,
        )
        .map_err(Error::from)
    }

    fn read_verified_block_dir_entry(&self, blk_idx: u64) -> Result<(u64, u64), Error> {
        let cidx = (blk_idx as usize) / BLOCK_DIR_CHUNK_LEN;
        let local = (blk_idx as usize) % BLOCK_DIR_CHUNK_LEN;
        let mut cache = self.bd_chunk_cache.borrow_mut();
        let needs_load = cache.as_ref().is_none_or(|(idx, _)| *idx != cidx);
        if needs_load {
            let start = (cidx * BLOCK_DIR_CHUNK_LEN) as u64;
            let take = ((self.db.header.block_count - start) as usize).min(BLOCK_DIR_CHUNK_LEN);
            let bytes = take * BLOCK_INDEX_STRIDE;
            let mut buf = cache
                .take()
                .map(|(_, b)| b)
                .unwrap_or_else(|| Vec::with_capacity(BLOCK_DIR_CHUNK_LEN * BLOCK_INDEX_STRIDE));
            buf.resize(bytes, 0);
            read_exact_at(
                &self.db.sidecar_file,
                self.db.header.blocks_offset + start * BLOCK_INDEX_STRIDE as u64,
                &mut buf[..bytes],
            )
            .map_err(Error::from)?;
            let expected = *self
                .db
                .seals
                .block_dir_chunk_hashes
                .get(cidx)
                .ok_or_else(|| Error::Corrupt("block directory chunk index out of range".into()))?;
            if fnv1a_64(&buf[..bytes]) != expected {
                return Err(Error::Corrupt(format!(
                    "sidecar block directory chunk {cidx} mutated after open"
                )));
            }
            *cache = Some((cidx, buf));
        }
        let buf = &cache.as_ref().unwrap().1;
        let e = &buf[local * BLOCK_INDEX_STRIDE..(local + 1) * BLOCK_INDEX_STRIDE];
        let fk = u64::from_le_bytes(e[0..8].try_into().unwrap());
        let rel_off = u64::from_le_bytes(e[8..16].try_into().unwrap());
        Ok((fk, rel_off))
    }

    fn load_indexed_record(
        &self,
        gid: u64,
        materialize_line: bool,
    ) -> Result<IndexedPgnRecord, Error> {
        let entry = self.read_disk_record_entry(gid)?;
        self.load_indexed_record_from_entry(gid, &entry, materialize_line)
    }

    fn load_indexed_record_from_entry(
        &self,
        gid: u64,
        entry: &DiskRecordEntry,
        materialize_line: bool,
    ) -> Result<IndexedPgnRecord, Error> {
        let len = entry.pgn_len as usize;
        if len as u64 > self.db.header.max_record_bytes
            || entry
                .pgn_offset
                .checked_add(len as u64)
                .is_none_or(|e| e > self.db.header.source_len)
        {
            return Err(Error::Corrupt(
                "record PGN span exceeds verified bounds".into(),
            ));
        }
        let mut raw = vec![0u8; len];
        read_exact_at(&self.db.pgn_file, entry.pgn_offset, &mut raw).map_err(Error::from)?;
        if fnv1a_64(&raw) != entry.pgn_slice_hash {
            return Err(Error::Corrupt(format!(
                "source PGN slice for record {gid} modified after open"
            )));
        }
        let span = RecordSpan {
            id: RecordId(gid),
            trimmed_range: pgnvault_core::policy::ByteSpan::new(
                entry.pgn_offset,
                entry.pgn_offset + u64::from(entry.pgn_len),
            ),
            preceding_gap: pgnvault_core::policy::ByteSpan::new(entry.pgn_offset, entry.pgn_offset),
            status: RecordStatus::Terminated(GameTermination::Star),
            coverage: CoverageLevel::StructuralOnly,
        };
        build_indexed_record_with_optional_dialect(
            &raw,
            span,
            &self.db.replay_config,
            self.db.dialect.as_ref(),
            materialize_line,
        )
    }

    /// Binary-search the sidecar's verified block directory and decode only the authenticated
    /// delta-varint posting blocks containing `key`, returning sorted `(game_id, move_word)` pairs.
    fn lookup_position_postings(
        &self,
        key: u64,
        q_cancel: Cancellation<'_>,
    ) -> Result<Vec<(u64, u16)>, Error> {
        let block_count = self.db.header.block_count;
        if block_count == 0 {
            return Ok(Vec::new());
        }

        let mut lo = 0u64;
        let mut hi = block_count;
        while lo < hi {
            let mid = lo + (hi - lo) / 2;
            let (fk, _) = self.read_verified_block_dir_entry(mid)?;
            if fk < key {
                lo = mid + 1;
            } else {
                hi = mid;
            }
        }
        let start_block = lo.saturating_sub(1);
        let (_, first_rel_off) = self.read_verified_block_dir_entry(start_block)?;
        let mut cur_off = self
            .db
            .header
            .postings_offset
            .checked_add(first_rel_off)
            .ok_or_else(|| Error::Corrupt("posting offset overflow".into()))?;

        let mut out = Vec::new();
        let mut block_vec = Vec::with_capacity(BLOCK_ENTRIES);
        let mut payload = Vec::new();
        let mut hdr = [0u8; POSTING_BLOCK_HEADER_LEN];

        for blk_idx in start_block..block_count {
            self.check_cancel(q_cancel)?;
            if cur_off
                .checked_add(POSTING_BLOCK_HEADER_LEN as u64)
                .is_none_or(|e| e > self.db.header.blocks_offset)
            {
                return Err(Error::Corrupt(
                    "posting block header overflows postings section".into(),
                ));
            }
            read_exact_at(&self.db.sidecar_file, cur_off, &mut hdr).map_err(Error::from)?;
            cur_off += POSTING_BLOCK_HEADER_LEN as u64;
            let payload_len = u32::from_le_bytes(hdr[0..4].try_into().unwrap()) as usize;
            let count = u32::from_le_bytes(hdr[4..8].try_into().unwrap()) as usize;
            let block_hash = u64::from_le_bytes(hdr[8..16].try_into().unwrap());
            let expected_seal = *self
                .db
                .seals
                .posting_block_hashes
                .get(blk_idx as usize)
                .ok_or_else(|| Error::Corrupt("posting block index out of range".into()))?;
            if block_hash != expected_seal
                || count == 0
                || count > BLOCK_ENTRIES
                || payload_len > MAX_POSTING_BLOCK_PAYLOAD
                || cur_off
                    .checked_add(payload_len as u64)
                    .is_none_or(|e| e > self.db.header.blocks_offset)
            {
                return Err(Error::Corrupt(format!(
                    "posting block {blk_idx} header or bounds corrupted after open"
                )));
            }
            payload.resize(payload_len, 0);
            read_exact_at(&self.db.sidecar_file, cur_off, &mut payload).map_err(Error::from)?;
            cur_off += payload_len as u64;
            if fnv1a_64(&payload) != expected_seal {
                return Err(Error::Corrupt(format!(
                    "posting block {blk_idx} payload mutated after open"
                )));
            }
            decode_posting_block(&payload, count, &mut block_vec).map_err(Error::from)?;
            if block_vec.is_empty() {
                break;
            }
            if block_vec[0].pos_key > key {
                break;
            }
            if block_vec[block_vec.len() - 1].pos_key >= key {
                let start_i = block_vec.partition_point(|p| p.pos_key < key);
                for p in &block_vec[start_i..] {
                    if p.pos_key != key {
                        return Ok(out);
                    }
                    out.push((p.game_id, p.move_word));
                }
            }
        }
        Ok(out)
    }

    fn exact_position_candidates(
        &self,
        atoms: &[&RecordAtom],
        q_cancel: Cancellation<'_>,
    ) -> Result<Option<Vec<u64>>, Error> {
        let max_p = self.db.header.max_position_plies;
        let mut sets: Vec<Vec<u64>> = Vec::new();
        for atom in atoms {
            if let RecordAtom::Exists(ps) = atom
                && ps.window.scope() == VariationScope::Mainline
                && let Expr::Atom(BoardAtom::Exact(pos)) = &ps.expression
            {
                let key = position_key_from_exact(pos);
                let postings = self.lookup_position_postings(key, q_cancel)?;
                let mut ids: Vec<u64> = postings.into_iter().map(|(g, _)| g).collect();
                let window_covered_full = max_p == 0;
                let window_covered_standard =
                    max_p > 0 && u32::from(ps.window.last()).saturating_mul(2) <= u32::from(max_p);
                let has_non_exact = self.db.header.non_exact_count > 0;
                if window_covered_full {
                    // Preserve ChessDB ordered short-circuit & error propagation: records with
                    // non-exact/undecodable metadata must never be pruned before an earlier
                    // sibling metadata predicate has evaluated.
                    if has_non_exact {
                        self.append_uncovered_games(&mut ids, max_p, false, false, q_cancel)?;
                        ids.sort_unstable();
                        ids.dedup();
                    }
                } else if window_covered_standard {
                    if self.db.header.custom_start_count > 0 || has_non_exact {
                        self.append_uncovered_games(&mut ids, max_p, true, false, q_cancel)?;
                        ids.sort_unstable();
                        ids.dedup();
                    }
                } else {
                    self.append_uncovered_games(&mut ids, max_p, true, true, q_cancel)?;
                    ids.sort_unstable();
                    ids.dedup();
                }
                sets.push(ids);
            }
        }
        if sets.is_empty() {
            return Ok(None);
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
        Ok(Some(acc))
    }

    fn append_uncovered_games(
        &self,
        out: &mut Vec<u64>,
        max_p: u16,
        include_custom: bool,
        include_deep: bool,
        q_cancel: Cancellation<'_>,
    ) -> Result<(), Error> {
        self.stream_record_entries(0, q_cancel, |gid, entry| {
            let is_non_exact = (entry.flags & FLAG_HAS_NON_EXACT) != 0;
            let is_custom = include_custom && (entry.flags & FLAG_CUSTOM_START) != 0;
            let is_deep = include_deep && entry.mainline_plies > max_p;
            if is_non_exact || is_custom || is_deep {
                out.push(gid);
            }
            Ok(false)
        })
    }

    fn stream_record_entries<F>(
        &self,
        start_gid: u64,
        q_cancel: Cancellation<'_>,
        mut f: F,
    ) -> Result<(), Error>
    where
        F: FnMut(u64, &DiskRecordEntry) -> Result<bool, Error>,
    {
        let total = self.db.header.record_count;
        if start_gid >= total {
            return Ok(());
        }
        let mut chunk_buf = Vec::with_capacity(RECORD_CHUNK_LEN * RECORD_STRIDE);
        let mut chunk_idx = (start_gid as usize) / RECORD_CHUNK_LEN;
        let mut local_start = (start_gid as usize) % RECORD_CHUNK_LEN;
        loop {
            let chunk_base = (chunk_idx * RECORD_CHUNK_LEN) as u64;
            if chunk_base >= total {
                break;
            }
            self.check_cancel(q_cancel)?;
            let take = self.read_verified_record_chunk(chunk_idx, &mut chunk_buf)?;
            for i in local_start..take {
                let entry = DiskRecordEntry::decode_checked(
                    &chunk_buf[i * RECORD_STRIDE..(i + 1) * RECORD_STRIDE],
                    self.db.header.source_len,
                    self.db.header.max_record_bytes,
                )
                .map_err(Error::from)?;
                if f(chunk_base + i as u64, &entry)? {
                    return Ok(());
                }
            }
            chunk_idx += 1;
            local_start = 0;
        }
        Ok(())
    }

    fn evaluate_record(
        &self,
        rec: &IndexedPgnRecord,
        plan: &ReplayPlan,
        state: &mut ReplayState<'_>,
        scratch: &mut String,
        q_cancel: Cancellation<'_>,
    ) -> Result<(Truth, Vec<Witness>), Error> {
        self.check_cancel(q_cancel)?;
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
            crate::walk_line_for_replay(
                rec.id,
                &rec.playable.game.line,
                crate::QueryBoard::new(rec.start_board),
                0,
                labels,
                &mut path,
                state,
                self.cancel,
                q_cancel,
            )?;
        } else {
            crate::walk_mainline_words_for_replay(
                rec.id,
                &rec.mainline_words,
                rec.start_board,
                labels,
                state,
                self.cancel,
                q_cancel,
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
        let mut board = rec.start_board;
        let mut state = probe.state();
        for (ply, &word) in rec.mainline_words.iter().enumerate() {
            match state.observe_board(&board) {
                ExactProbeResult::Match => return Ok(Some((ply as u32, Some(word)))),
                ExactProbeResult::Impossible => return Ok(None),
                ExactProbeResult::Continue => {}
            }
            state.advance_move(&board, word);
            board.make_move_unchecked(Move::from_word(word));
        }
        if state.observe_board(&board) == ExactProbeResult::Match {
            Ok(Some((rec.mainline_words.len() as u32, None)))
        } else {
            Ok(None)
        }
    }
}

fn collect_conjunctive_atoms<'a>(expr: &'a Expr<RecordAtom>, out: &mut Vec<&'a RecordAtom>) {
    match expr {
        Expr::Atom(atom) => out.push(atom),
        Expr::All(parts) => {
            for p in parts {
                collect_conjunctive_atoms(p, out);
            }
        }
        _ => {}
    }
}

impl Database for DiskIndexedPgnDatabase {
    type Error = Error;
    type Session<'a>
        = DiskIndexedPgnSession<'a>
    where
        Self: 'a;

    fn read<T>(
        &self,
        cancel: &Cancel,
        f: impl FnOnce(&Self::Session<'_>) -> Result<T, Self::Error>,
    ) -> Result<T, Self::Error> {
        cancel.check()?;
        self.verify_pinned_integrity(cancel).map_err(Error::from)?;
        let session = DiskIndexedPgnSession {
            db: self,
            cancel,
            rec_chunk_cache: RefCell::new(None),
            bd_chunk_cache: RefCell::new(None),
        };
        let out = f(&session)?;
        self.verify_pinned_integrity(cancel).map_err(Error::from)?;
        Ok(out)
    }
}

impl Session for DiskIndexedPgnSession<'_> {
    type Error = Error;

    fn driver(&self) -> DriverDescriptor {
        DriverDescriptor::new("forceply", "pgnvault-disk-index")
    }

    fn profiles(&self) -> &[SupportedProfile] {
        crate::SUPPORTED_PROFILES_READONLY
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

impl RecordBrowse for DiskIndexedPgnSession<'_> {
    fn supports_eligibility(&self, scope: Eligibility) -> bool {
        matches!(scope, Eligibility::Games | Eligibility::GamesAndAnalysis)
    }

    fn supports_browse_count(&self, scope: Eligibility) -> bool {
        self.supports_eligibility(scope)
    }

    fn browse(&self, scope: Eligibility, request: &PageRequest) -> Result<Page, Self::Error> {
        self.cancel.check()?;
        self.verify_snapshot_intact()?;
        if !self.supports_eligibility(scope) {
            return Err(Error::Unsupported("eligibility scope"));
        }
        let query = Query::new(Expr::True).with_eligibility(scope);
        let mut collector =
            PageCollector::new(self.snapshot(), &query, request).map_err(Error::from)?;
        let start_gid = collector
            .ordered_resume_after()
            .map_or(0, |a| a.0.saturating_add(1));
        self.stream_record_entries(start_gid, Cancellation::default(), |gid, entry| {
            if (entry.flags & FLAG_RECORD_KIND_EXACT) == 0 {
                let rec = self.load_indexed_record_from_entry(gid, entry, false)?;
                if !scope.accepts(rec.playable.attributes.kind) {
                    return Ok(false);
                }
                collector.push(rec.id, &rec).map_err(Error::from)?;
            } else {
                let is_analysis = (entry.flags & FLAG_IS_ANALYSIS) != 0;
                let kind = if is_analysis {
                    chessdb::record::records::RecordKind::Analysis
                } else {
                    chessdb::record::records::RecordKind::Game
                };
                if !scope.accepts(kind) {
                    return Ok(false);
                }
                let view = DiskEntryView(*entry);
                collector.push(GameId(gid), &view).map_err(Error::from)?;
            }
            if collector.ordered_id_complete() {
                return Ok(true);
            }
            Ok(false)
        })?;
        let page = collector.finish().map_err(Error::from)?;
        self.verify_snapshot_intact()?;
        Ok(page)
    }
}

impl RecordRead for DiskIndexedPgnSession<'_> {
    type Scratch = ();
    type Coverage = crate::record_map::PgnCoverage;

    fn read_record(
        &self,
        id: GameId,
        _scratch: &mut Self::Scratch,
    ) -> Result<ReadRecord<Self::Coverage>, Self::Error> {
        self.cancel.check()?;
        self.verify_snapshot_intact()?;
        let rec = self.load_indexed_record(id.0, true)?;
        self.verify_snapshot_intact()?;
        Ok(ReadRecord {
            record: rec.playable,
            state: RecordState::Active,
            coverage: rec.coverage,
        })
    }
}

impl QueryPages for DiskIndexedPgnSession<'_> {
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
        self.verify_snapshot_intact()?;
        let caps = PgnCapabilities;
        let plan = ReplayPlan::new(query, &caps).map_err(Error::from)?;
        let mut collector =
            PageCollector::new(self.snapshot(), query, request).map_err(Error::from)?;
        let mut state = plan.state();
        let mut scratch = String::new();

        let mut atoms = Vec::new();
        collect_conjunctive_atoms(query.expression(), &mut atoms);
        let prefilter = CompiledPrefilter::compile(query, &atoms);
        let compiled_exact = CompiledEntryExpr::compile(query.expression());
        let pos_candidates = self.exact_position_candidates(&atoms, cancel)?;

        if let Some(ids) = pos_candidates {
            for gid in ids {
                self.check_cancel(cancel)?;
                if let Some(after) = collector.ordered_resume_after()
                    && GameId(gid) <= after
                {
                    continue;
                }
                let entry = self.read_disk_record_entry(gid)?;
                if !prefilter.accepts(&entry, &mut scratch) {
                    continue;
                }
                let rec = self.load_indexed_record_from_entry(
                    gid,
                    &entry,
                    state.needs_variations() && (entry.flags & FLAG_HAS_VARIATIONS) != 0,
                )?;
                if !query.eligibility().accepts(rec.playable.attributes.kind) {
                    continue;
                }
                let (truth, _) =
                    self.evaluate_record(&rec, &plan, &mut state, &mut scratch, cancel)?;
                if truth == Truth::Yes {
                    collector.push(rec.id, &rec).map_err(Error::from)?;
                    if collector.ordered_id_complete() {
                        break;
                    }
                }
            }
        } else {
            let start_gid = collector
                .ordered_resume_after()
                .map_or(0, |a| a.0.saturating_add(1));
            self.stream_record_entries(start_gid, cancel, |gid, entry| {
                if (entry.flags & FLAG_RECORD_KIND_EXACT) != 0 {
                    let kind = if (entry.flags & FLAG_IS_ANALYSIS) != 0 {
                        chessdb::record::records::RecordKind::Analysis
                    } else {
                        chessdb::record::records::RecordKind::Game
                    };
                    if !query.eligibility().accepts(kind) {
                        return Ok(false);
                    }
                    if let Some(exact_truth) = compiled_exact.eval(entry, &mut scratch) {
                        if exact_truth != Truth::Yes {
                            return Ok(false);
                        }
                        if sort_supported_by_entry(query.sort(), entry) {
                            let view = DiskEntryView(*entry);
                            collector.push(GameId(gid), &view).map_err(Error::from)?;
                            if collector.ordered_id_complete() {
                                return Ok(true);
                            }
                            return Ok(false);
                        }
                    }
                }
                if !prefilter.accepts(entry, &mut scratch) {
                    return Ok(false);
                }
                let rec = self.load_indexed_record_from_entry(
                    gid,
                    entry,
                    state.needs_variations() && (entry.flags & FLAG_HAS_VARIATIONS) != 0,
                )?;
                if !query.eligibility().accepts(rec.playable.attributes.kind) {
                    return Ok(false);
                }
                let (truth, _) =
                    self.evaluate_record(&rec, &plan, &mut state, &mut scratch, cancel)?;
                if truth == Truth::Yes {
                    collector.push(rec.id, &rec).map_err(Error::from)?;
                    if collector.ordered_id_complete() {
                        return Ok(true);
                    }
                }
                Ok(false)
            })?;
        }
        let page = collector.finish().map_err(Error::from)?;
        self.verify_snapshot_intact()?;
        Ok(page)
    }
}

impl QueryWitnesses for DiskIndexedPgnSession<'_> {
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
        self.verify_snapshot_intact()?;
        let caps = PgnCapabilities;
        let plan = ReplayPlan::new(query, &caps).map_err(Error::from)?;
        let rec = self.load_indexed_record(id.0, true)?;
        if !query.eligibility().accepts(rec.playable.attributes.kind) {
            self.verify_snapshot_intact()?;
            return Ok(None);
        }
        let mut state = plan.state();
        let mut scratch = String::new();
        let (truth, witnesses) =
            self.evaluate_record(&rec, &plan, &mut state, &mut scratch, cancel)?;
        self.verify_snapshot_intact()?;
        if truth == Truth::Yes {
            Ok(Some(witnesses))
        } else {
            Ok(None)
        }
    }
}

impl SearchCount for DiskIndexedPgnSession<'_> {
    fn query_count(&self, query: &Query) -> Result<u64, Self::Error> {
        self.cancel.check()?;
        self.verify_snapshot_intact()?;
        let caps = PgnCapabilities;
        let plan = ReplayPlan::new(query, &caps).map_err(Error::from)?;
        let mut state = plan.state();
        let mut scratch = String::new();
        let mut count = MatchCount::default();

        let mut atoms = Vec::new();
        collect_conjunctive_atoms(query.expression(), &mut atoms);
        let prefilter = CompiledPrefilter::compile(query, &atoms);
        let compiled_exact = CompiledEntryExpr::compile(query.expression());
        let pos_candidates = self.exact_position_candidates(&atoms, Cancellation::default())?;

        if let Some(ids) = pos_candidates {
            for gid in ids {
                self.cancel.check()?;
                let entry = self.read_disk_record_entry(gid)?;
                if !prefilter.accepts(&entry, &mut scratch) {
                    continue;
                }
                let rec = self.load_indexed_record_from_entry(
                    gid,
                    &entry,
                    state.needs_variations() && (entry.flags & FLAG_HAS_VARIATIONS) != 0,
                )?;
                if !query.eligibility().accepts(rec.playable.attributes.kind) {
                    continue;
                }
                let (truth, _) = self.evaluate_record(
                    &rec,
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
            self.stream_record_entries(0, Cancellation::default(), |gid, entry| {
                if (entry.flags & FLAG_RECORD_KIND_EXACT) != 0 {
                    let kind = if (entry.flags & FLAG_IS_ANALYSIS) != 0 {
                        chessdb::record::records::RecordKind::Analysis
                    } else {
                        chessdb::record::records::RecordKind::Game
                    };
                    if !query.eligibility().accepts(kind) {
                        return Ok(false);
                    }
                    if let Some(exact_truth) = compiled_exact.eval(entry, &mut scratch) {
                        if exact_truth == Truth::Yes {
                            count.observe().map_err(Error::from)?;
                        }
                        return Ok(false);
                    }
                }
                if !prefilter.accepts(entry, &mut scratch) {
                    return Ok(false);
                }
                let rec = self.load_indexed_record_from_entry(
                    gid,
                    entry,
                    state.needs_variations() && (entry.flags & FLAG_HAS_VARIATIONS) != 0,
                )?;
                if !query.eligibility().accepts(rec.playable.attributes.kind) {
                    return Ok(false);
                }
                let (truth, _) = self.evaluate_record(
                    &rec,
                    &plan,
                    &mut state,
                    &mut scratch,
                    Cancellation::default(),
                )?;
                if truth == Truth::Yes {
                    count.observe().map_err(Error::from)?;
                }
                Ok(false)
            })?;
        }
        self.verify_snapshot_intact()?;
        Ok(count.total())
    }
}

impl DiskIndexedPgnSession<'_> {
    fn opening_candidates(&self, target: &ExactPosition) -> Result<Vec<u64>, Error> {
        let key = position_key_from_exact(target);
        let postings = self.lookup_position_postings(key, Cancellation::default())?;
        let mut ids: Vec<u64> = postings.into_iter().map(|(g, _)| g).collect();
        let max_p = self.db.header.max_position_plies;
        if max_p > 0 {
            self.append_uncovered_games(&mut ids, max_p, true, true, Cancellation::default())?;
            ids.sort_unstable();
            ids.dedup();
        } else if self.db.header.non_exact_count > 0 {
            self.append_uncovered_games(&mut ids, max_p, false, false, Cancellation::default())?;
            ids.sort_unstable();
            ids.dedup();
        }
        Ok(ids)
    }
}

impl OpeningStatisticsTrait for DiskIndexedPgnSession<'_> {
    fn opening_statistics(
        &self,
        query: &Query,
        target: &ExactPosition,
    ) -> Result<OpeningStatistics, Self::Error> {
        self.cancel.check()?;
        self.verify_snapshot_intact()?;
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
        let mut atoms = Vec::new();
        collect_conjunctive_atoms(query.expression(), &mut atoms);
        let prefilter = CompiledPrefilter::compile(query, &atoms);

        for gid in self.opening_candidates(target)? {
            self.cancel.check()?;
            let entry = self.read_disk_record_entry(gid)?;
            if !prefilter.accepts(&entry, &mut scratch) {
                continue;
            }
            let rec = self.load_indexed_record_from_entry(gid, &entry, false)?;
            if !query.eligibility().accepts(rec.playable.attributes.kind) {
                continue;
            }
            if !collector
                .matches_header(&rec, &mut scratch)
                .map_err(Error::from)?
            {
                continue;
            }
            if let Some((ply, next)) = self.first_mainline_occurrence(&rec, &probe)? {
                collector
                    .push(rec.id, ply, next, &rec)
                    .map_err(Error::from)?;
            }
        }
        let out = collector
            .finish()
            .map_err(Error::from)?
            .into_statistics(query, target);
        self.verify_snapshot_intact()?;
        Ok(out)
    }
}

impl OpeningRowsTrait for DiskIndexedPgnSession<'_> {
    fn opening_rows(
        &self,
        query: &Query,
        target: &ExactPosition,
        request: &PageRequest,
    ) -> Result<OpeningRows, Self::Error> {
        self.cancel.check()?;
        self.verify_snapshot_intact()?;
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
        let mut atoms = Vec::new();
        collect_conjunctive_atoms(query.expression(), &mut atoms);
        let prefilter = CompiledPrefilter::compile(query, &atoms);

        for gid in self.opening_candidates(target)? {
            self.cancel.check()?;
            if let Some(after) = collector.ordered_resume_after()
                && GameId(gid) <= after
            {
                continue;
            }
            let entry = self.read_disk_record_entry(gid)?;
            if !prefilter.accepts(&entry, &mut scratch) {
                continue;
            }
            let rec = self.load_indexed_record_from_entry(gid, &entry, false)?;
            if !query.eligibility().accepts(rec.playable.attributes.kind) {
                continue;
            }
            if !collector
                .matches_header(&rec, &mut scratch)
                .map_err(Error::from)?
            {
                continue;
            }
            if let Some((ply, next)) = self.first_mainline_occurrence(&rec, &probe)? {
                collector
                    .push(rec.id, ply, next, &rec)
                    .map_err(Error::from)?;
                if collector.ordered_id_complete() {
                    break;
                }
            }
        }
        let out = collector.finish().map_err(Error::from)?.into_rows();
        self.verify_snapshot_intact()?;
        Ok(out)
    }
}

impl OpeningCount for DiskIndexedPgnSession<'_> {
    fn opening_count(&self, query: &Query, target: &ExactPosition) -> Result<u64, Self::Error> {
        Ok(self.opening_statistics(query, target)?.total)
    }
}

impl PreparedOpeningExplorer for DiskIndexedPgnSession<'_> {
    type Prepared = PreparedOpeningRows;

    fn prepare_opening(
        &self,
        query: &Query,
        target: &ExactPosition,
        limits: OpeningPreparationLimits,
    ) -> Result<Self::Prepared, Self::Error> {
        self.cancel.check()?;
        self.verify_snapshot_intact()?;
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
        let mut atoms = Vec::new();
        collect_conjunctive_atoms(query.expression(), &mut atoms);
        let prefilter = CompiledPrefilter::compile(query, &atoms);

        for gid in self.opening_candidates(target)? {
            self.cancel.check()?;
            let entry = self.read_disk_record_entry(gid)?;
            if !prefilter.accepts(&entry, &mut scratch) {
                continue;
            }
            let rec = self.load_indexed_record_from_entry(gid, &entry, false)?;
            if !query.eligibility().accepts(rec.playable.attributes.kind) {
                continue;
            }
            if metadata.evaluate(&rec, &mut scratch).map_err(Error::from)? != Truth::Yes {
                continue;
            }
            if let Some((ply, next)) = self.first_mainline_occurrence(&rec, &probe)? {
                builder
                    .push(ExplorerRow {
                        id: rec.id,
                        ply,
                        next,
                    })
                    .map_err(Error::from)?;
            }
        }
        let out = builder.finish();
        self.verify_snapshot_intact()?;
        Ok(out)
    }

    fn prepared_opening_count(&self, prepared: &Self::Prepared) -> Result<u64, Self::Error> {
        self.verify_snapshot_intact()?;
        let cancel_fn = || self.cancel.check().is_err();
        let out = prepared
            .count(self.snapshot(), Cancellation(Some(&cancel_fn)))
            .map_err(Error::from)?;
        self.verify_snapshot_intact()?;
        Ok(out)
    }

    fn prepared_opening_statistics(
        &self,
        prepared: &Self::Prepared,
    ) -> Result<OpeningStatistics, Self::Error> {
        self.verify_snapshot_intact()?;
        let cancel_fn = || self.cancel.check().is_err();
        let caps = PgnCapabilities;
        let out = prepared
            .statistics(
                self.snapshot(),
                &caps,
                Cancellation(Some(&cancel_fn)),
                |id, stats| {
                    let rec = self
                        .load_indexed_record(id.0, false)
                        .map_err(|_| QueryError::Backend("missing id"))?;
                    stats.observe(&rec)
                },
            )
            .map_err(Error::from)?;
        self.verify_snapshot_intact()?;
        Ok(out)
    }

    fn prepared_opening_rows(
        &self,
        prepared: &Self::Prepared,
        query: &Query,
        target: &ExactPosition,
        request: &PageRequest,
    ) -> Result<OpeningRows, Self::Error> {
        self.verify_snapshot_intact()?;
        let cancel_fn = || self.cancel.check().is_err();
        let caps = PgnCapabilities;
        let out = prepared
            .rows(
                self.snapshot(),
                query,
                target,
                request,
                &caps,
                Cancellation(Some(&cancel_fn)),
                |id, sort| {
                    let rec = self
                        .load_indexed_record(id.0, false)
                        .map_err(|_| QueryError::Backend("missing id"))?;
                    sort.key(id, &rec)
                },
            )
            .map_err(Error::from)?;
        self.verify_snapshot_intact()?;
        Ok(out)
    }
}
