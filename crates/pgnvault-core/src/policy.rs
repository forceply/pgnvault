//! Frozen normative policies, budgets, diagnostics, coverage, and cancellation (`N01`–`N10`).

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

/// Dense 0-based record identifier (`N01`).
#[derive(Copy, Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct RecordId(pub u64);

/// Half-open decoded byte span `[start, end)` anchored to original source bytes (`N01`).
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub struct ByteSpan {
    pub start: u64,
    pub end: u64,
}

impl ByteSpan {
    pub const fn new(start: u64, end: u64) -> Self {
        Self { start, end }
    }

    pub const fn len(self) -> u64 {
        self.end.saturating_sub(self.start)
    }

    pub const fn is_empty(self) -> bool {
        self.start >= self.end
    }
}

/// Game termination marker per Edwards 1994 §8.2.6 (`N01`).
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub enum GameTermination {
    WhiteWins,
    BlackWins,
    Draw,
    Star,
}

/// Record structural status (`N01`, `N09`).
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub enum RecordStatus {
    /// Complete record terminated by a valid game termination marker (`1-0`, `0-1`, `1/2-1/2`, `*`).
    Terminated(GameTermination),
    /// Record ended at EOF or next tag header without a valid termination marker.
    Incomplete,
    /// Record had recoverable errors under `ParseMode::Tolerant`.
    RecoveredWithErrors(Option<GameTermination>),
}

/// Parsing error handling policy (`N09`).
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash, Default)]
pub enum ParseMode {
    #[default]
    Strict,
    Tolerant,
}

/// Duplicate tag resolution policy for scalar predicates (`N02`).
/// Core tag streams always preserve every occurrence in input order.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash, Default)]
pub enum DuplicateTagPolicy {
    #[default]
    LastWins,
    FirstWins,
    ErrorOnDuplicate,
}

/// Lexical projection mode (`N04`).
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash, Default)]
pub enum LexMode {
    #[default]
    Raw,
    Normalized,
}

/// Comment whitespace policy in normalized lexical output (`N04`).
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash, Default)]
pub enum CommentWhitespace {
    #[default]
    PreserveInner,
}

/// Semantic depth levels (`N05`).
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash, Default)]
pub enum SemanticLevel {
    LexicalOnly,
    LegalResolve,
    LegalResolveWithSuffix,
    #[default]
    ResolvedReplay,
    FullValidation,
}

/// Check/mate suffix validation policy (`N05`, `REQ-GC-01`).
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash, Default)]
pub enum SuffixPolicy {
    Ignore,
    #[default]
    ValidatePresent,
    RequireExact,
}

/// Castling notation acceptance policy for SAN import/replay.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash, Default)]
pub enum CastlingNotation {
    /// Strict Edwards 1994 SAN: accept only uppercase letter-O `O-O` and `O-O-O`.
    #[default]
    Strict,
    /// Tolerant import: accept `0-0`, `0-0-0`, `o-o`, and `o-o-o` in addition to
    /// `O-O` and `O-O-O`. Canonical writers always emit uppercase `O-O` / `O-O-O`.
    Tolerant,
}

/// Null-move (pass) handling policy for analysis PGN import/replay/serialization.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash, Default)]
pub enum NullMovePolicy {
    /// Strict Edwards 1994 SAN: reject `--` and `Z0` as malformed SAN.
    #[default]
    Reject,
    /// Analysis extension: accept legal `--` and `Z0` passes as `gigachess::Move::NULL`,
    /// rejecting passes while in check (`SanError::Illegal`) and suffixed forms (`--+`).
    AllowAnalysis,
}

/// Combined SAN compatibility policy (defaults to strict Edwards 1994).
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash, Default)]
pub struct SanPolicy {
    pub castling: CastlingNotation,
    pub null_moves: NullMovePolicy,
}

impl SanPolicy {
    /// Strict Edwards 1994 SAN policy (the default).
    pub const fn strict() -> Self {
        Self {
            castling: CastlingNotation::Strict,
            null_moves: NullMovePolicy::Reject,
        }
    }

    /// Tolerant castling (`0-0`/`0-0-0`/`o-o`/`o-o-o`) plus analysis null moves (`--`/`Z0`).
    pub const fn tolerant_analysis() -> Self {
        Self {
            castling: CastlingNotation::Tolerant,
            null_moves: NullMovePolicy::AllowAnalysis,
        }
    }
}

/// Ruleset selection for semantic replay (`N05`, `C08`/`G08`).
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash, Default)]
pub enum VariantMode {
    #[default]
    Standard,
    Chess960,
    AutoFromTag,
}

/// Deterministic annotation attachment slots (`N06`).
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub enum AttachmentPoint {
    BeforeFirstMove,
    AfterMove { ply: u32, branch_id: u32 },
    AfterBranch { branch_id: u32 },
}

/// Validated/consumed coverage depth for a record (`N02`, `N09`).
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub enum CoverageLevel {
    StructuralOnly,
    HeadersOnly,
    CountsOnly,
    Lexical,
    MainlineLegal,
    FullTreeLegal,
}

/// Configurable resource budget tested at `D-1` / `D` / `D+1` (`N08`).
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub struct ResourceBudget {
    pub max_tags_per_record: usize,
    pub max_tag_name_bytes: usize,
    pub max_tag_value_bytes: usize,
    pub max_comment_bytes: usize,
    pub max_rav_depth: usize,
    pub max_moves_per_record: usize,
    pub max_working_memory_bytes: usize,
    pub stream_buffer_capacity: usize,
}

impl Default for ResourceBudget {
    fn default() -> Self {
        Self {
            max_tags_per_record: 1024,
            max_tag_name_bytes: 256,
            max_tag_value_bytes: 64 * 1024,
            max_comment_bytes: 1024 * 1024,
            max_rav_depth: 64,
            max_moves_per_record: 16_384,
            max_working_memory_bytes: 4 * 1024 * 1024,
            stream_buffer_capacity: 64 * 1024,
        }
    }
}

/// Budget dimension identifier for typed limit diagnostics (`N08`/`N09`).
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub enum BudgetDimension {
    TagsPerRecord,
    TagNameBytes,
    TagValueBytes,
    CommentBytes,
    RavDepth,
    MovesPerRecord,
    WorkingMemoryBytes,
    StreamBufferCapacity,
}

/// Typed diagnostic category (`N09`).
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub enum DiagnosticKind {
    NulByte,
    InvalidUtf8,
    NonLeadingBom,
    MalformedTag,
    UnclosedTag,
    UnclosedComment,
    UnclosedVariation,
    UnexpectedVariationClose,
    IncompleteRecord,
    FenWithoutSetUp,
    InvalidFen,
    SanMalformed,
    SanIllegal,
    SanAmbiguous,
    SanInvalidSuffix,
    BudgetExceeded(BudgetDimension),
    IoError,
    DecoderTruncatedOrCorrupt,
    Cancelled,
    ObserverStopped,
}

/// Structured diagnostic anchored to decoded source byte offset/range (`N09`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Diagnostic {
    pub record_id: Option<RecordId>,
    pub span: ByteSpan,
    pub kind: DiagnosticKind,
    pub detail: String,
}

/// Explicit coverage and partial-commitment report (`N01`, `N02`, `N03`, `N08`, `N09`).
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct CoverageReport {
    pub consumed_bytes: u64,
    pub committed_records: u64,
    pub skipped_records: u64,
    pub incomplete_records: u64,
    pub error_records: u64,
    pub decoder_verified: bool,
    pub cancelled: bool,
    pub observer_stopped: bool,
    pub diagnostics: Vec<Diagnostic>,
}

/// Cooperative cancellation token shared across streaming and parallel execution (`N09`, `N10`).
#[derive(Clone, Debug, Default)]
pub struct CancelToken {
    cancelled: Arc<AtomicBool>,
}

impl CancelToken {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn cancel(&self) {
        self.cancelled.store(true, Ordering::Release);
    }

    pub fn is_cancelled(&self) -> bool {
        self.cancelled.load(Ordering::Acquire)
    }
}
