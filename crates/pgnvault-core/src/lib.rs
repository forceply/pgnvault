//! ForcePly-native PGN processing core (`P0`–`P8`) and native borrowed PGN writer.
//!
//! Implements structural scanning (`P0`), header extraction (`P1`), seven-counter
//! statistics (`P2`), raw/normalized lexical projection (`P3`), strict Edwards 1994 SAN
//! resolution (`REQ-GC-01` Option A), mainline & RAV semantic replay (`P4`/`P5`),
//! passthrough, canonical, and ChessBase-compatible native PGN writers (`P6`),
//! bounded & certified compressed streaming (`P7`), and deterministic parallel
//! execution (`P8`) over `gigachess =0.6.0`.

#![forbid(unsafe_code)]

pub mod chessbase_comments;
pub(crate) mod fastscan;
pub mod lex;
pub mod nag;
pub mod native_writer;
pub mod parallel;
pub mod policy;
pub mod publisher;
pub mod replay;
pub mod san;
pub mod scan;
pub mod source;
pub mod stats;
pub mod stream_visit;
pub mod writer;

pub use chessbase_comments::{
    AnnotationIndexMode, GAME_POSITION, LANGUAGE_ANY, LANGUAGE_ENGLISH, NativeAnnotationArena,
    NativeLocalizedText, NativeTrainingSolution, NativeTrainingSpec, cb_pgn_language_code,
    export_char,
};
pub use gigachess;
pub use lex::{
    BorrowedLexEvent, CommentStyle, LexEvent, LexedRecord, RecordLayout, lex_record,
    lex_record_with_dialect, record_layout, split_symbolic_nag, visit_record_normalized,
    visit_record_normalized_with_dialect,
};
pub use nag::{SYMBOLIC_NAGS, SymbolicNag, nag_to_symbolic, symbolic_to_nag};
pub use native_writer::{
    CanonicalMovetextEmitter, CheckedTagPolicy, ChessBaseTagWriter, FusedChessBaseSink,
    NativeEmissionBudget, NativeEmissionError, NativeOutputProfile, NativePgnWriter,
    TreeChessBaseSink, escape_chessbase_tag_into, push_canonical_tag_bytes,
    validate_canonical_comment, validate_canonical_pgn_comment, validate_canonical_tag_name,
};
pub use parallel::{
    ParallelConfig, ParallelExecutionPath, ParallelMode, find_speculative_game_splits,
    parallel_replay, parallel_replay_with_trace, parallel_stats, parallel_stats_with_trace,
};
pub use policy::{
    AttachmentPoint, BudgetDimension, ByteSpan, CancelToken, CastlingNotation, CommentWhitespace,
    CoverageLevel, CoverageReport, Diagnostic, DiagnosticKind, DuplicateTagPolicy, GameTermination,
    LexMode, MoveIndicatorPolicy, NagPolicy, NullMovePolicy, ParseMode, RecordId, RecordStatus,
    ResourceBudget, SemanticLevel, SuffixPolicy, VariantMode,
};
pub use publisher::{DialectError, PublisherAnnotation, PublisherDialect};
pub use replay::{
    AnnotationPayload, AttachedAnnotation, ReplayConfig, ReplayedRecord, ResolvedPly,
    VariationLine, canonical_board96, canonical_board96_refresh, normalize_legal_ep,
    replay_movetext, replay_movetext_with_dialect, replay_pgn, replay_pgn_with_dialect,
    replay_record, replay_record_with_dialect, startpos_board96,
};
pub use san::{
    FastReplayBoard, ParsedMoveIndicator, ResolvedSan, SanError, parse_move_indicator,
    resolve_san_and_play_fast_bytes_with_castling_notation,
    resolve_san_and_play_fast_bytes_with_policy, resolve_san_and_play_with_castling_notation,
    resolve_san_and_play_with_policy, resolve_san_strict, resolve_san_strict_and_play,
    resolve_san_strict_and_play_bytes, resolve_san_strict_and_play_fast_bytes,
    resolve_san_with_castling_notation, resolve_san_with_policy, validate_move_indicator,
};
pub use scan::{
    DecodedTag, OwnedTag, ParseOptions, PartitionSummary, RawTag, RecordSpan, SelectedTag,
    UTF8_BOM, extract_record_tags, scan_partition, scan_partition_with_observer, select_tag_value,
    split_game_ranges, split_games,
};
pub use source::{
    CertifiedGzipReader, CertifiedZstdRawReader, CertifiedZstdReader, CompressionCodec,
    CompressionLimits, InputForm, scan_gzip_stream, scan_gzip_stream_with_limits,
    scan_partition_reader, scan_partition_reader_with_observer, scan_zstd_raw_stream,
    scan_zstd_stream, scan_zstd_stream_with_limits,
};
pub use stats::{StatsCounters, compute_stats, count_record_stats};
pub use stream_visit::{
    PgnVisitor, visit_pgn_bytes, visit_pgn_bytes_checked, visit_pgn_bytes_with_dialect,
    visit_pgn_reader, visit_pgn_reader_with_dialect,
};
pub use writer::{CanonicalWriter, CanonicalWriterConfig, LineEnding, PassthroughWriter};
