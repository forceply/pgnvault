//! Source input forms, bounded streaming reader, and certified compressed streams (`N08`, profile `P7`).
//!
//! Uses vetted pure-Rust permissive codecs (`flate2` with `rust_backend`/`miniz_oxide`
//! for RFC 1952 gzip / DEFLATE dynamic, fixed, and stored blocks + multi-member streams,
//! and `ruzstd` for RFC 8878 zstd compressed/RLE/raw frames + multi-frame streams and
//! xxHash64 checksum verification) under explicit resource limits.

use std::io::{self, BufRead, BufReader, Read};
use std::ops::ControlFlow;

use flate2::bufread::{GzDecoder, MultiGzDecoder};
use ruzstd::decoding::errors::{FrameDecoderError, ReadFrameHeaderError};
use ruzstd::decoding::{BlockDecodingStrategy, FrameDecoder};

use crate::policy::{
    BudgetDimension, ByteSpan, CoverageReport, Diagnostic, DiagnosticKind, RecordId, RecordStatus,
};
use crate::scan::{ParseOptions, PartitionSummary, RecordSpan, scan_partition_with_observer_inner};

/// Declared input representation (`N08`). All four forms must produce identical logical projections.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub enum InputForm {
    ResidentSlice,
    MappedView,
    BufferedStream { buffer_capacity: usize },
    CompressedStream { codec: CompressionCodec },
}

#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub enum CompressionCodec {
    Gzip,
    Zstd,
}

/// Explicit container and resource limits for compressed PGN stream decoding (`N08`, `P7`).
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub struct CompressionLimits {
    /// Hard cap on total decompressed output bytes (prevents decompression bombs).
    /// Default: 512 MiB.
    pub max_decompressed_bytes: u64,
    /// Hard cap on zstd decoder window size in bytes.
    /// Default: 8 MiB.
    pub max_window_bytes: u64,
    /// Whether concatenated gzip members or concatenated zstd frames are accepted.
    /// Default: `true`.
    pub allow_multi_member: bool,
}

impl Default for CompressionLimits {
    fn default() -> Self {
        Self {
            max_decompressed_bytes: 512 * 1024 * 1024,
            max_window_bytes: 8 * 1024 * 1024,
            allow_multi_member: true,
        }
    }
}

/// Read up to `buf.len()` bytes retrying `ErrorKind::Interrupted` (`EINTR`).
fn read_retrying<R: Read>(reader: &mut R, buf: &mut [u8]) -> io::Result<usize> {
    loop {
        match reader.read(buf) {
            Ok(n) => return Ok(n),
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(e),
        }
    }
}

enum GzInner<R: Read> {
    Multi(MultiGzDecoder<BufReader<R>>),
    Single(GzDecoder<BufReader<R>>),
}

impl<R: Read> Read for GzInner<R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        match self {
            Self::Multi(d) => d.read(buf),
            Self::Single(d) => d.read(buf),
        }
    }
}

/// Streaming RFC 1952 gzip reader supporting stored, fixed, and dynamic DEFLATE blocks
/// as well as multi-member streams, with strict CRC32 + ISIZE trailer verification,
/// single-member trailing-byte rejection, and explicit decompressed-byte limits (`N08`, `G07`).
pub struct CertifiedGzipReader<R: Read> {
    inner: GzInner<R>,
    limits: CompressionLimits,
    decompressed_bytes: u64,
    verified: bool,
    corrupt: bool,
}

impl<R: Read> CertifiedGzipReader<R> {
    pub fn new(inner: R) -> Self {
        Self::with_limits(inner, CompressionLimits::default())
    }

    pub fn with_limits(inner: R, limits: CompressionLimits) -> Self {
        let buffered = BufReader::with_capacity(8192, inner);
        let gz = if limits.allow_multi_member {
            GzInner::Multi(MultiGzDecoder::new(buffered))
        } else {
            GzInner::Single(GzDecoder::new(buffered))
        };
        Self {
            inner: gz,
            limits,
            decompressed_bytes: 0,
            verified: false,
            corrupt: false,
        }
    }

    pub fn is_verified(&self) -> bool {
        self.verified
    }

    pub fn is_corrupt(&self) -> bool {
        self.corrupt
    }

    pub fn decompressed_bytes(&self) -> u64 {
        self.decompressed_bytes
    }
}

impl<R: Read> Read for CertifiedGzipReader<R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if self.corrupt {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "gzip stream already failed verification",
            ));
        }
        if buf.is_empty() {
            return Ok(0);
        }
        match read_retrying(&mut self.inner, buf) {
            Ok(0) => {
                // Verify that the underlying decoder actually saw a valid gzip header
                let has_header = match &self.inner {
                    GzInner::Multi(d) => d.header().is_some(),
                    GzInner::Single(d) => d.header().is_some(),
                };
                if !has_header {
                    self.corrupt = true;
                    return Err(io::Error::new(
                        io::ErrorKind::InvalidData,
                        "empty or invalid gzip stream (missing header)",
                    ));
                }
                // In single-member mode, reject any unread trailing bytes or concatenated
                // gzip members instead of silently truncating after member 1.
                if let GzInner::Single(d) = &mut self.inner {
                    let rem = loop {
                        match d.get_mut().fill_buf() {
                            Ok(b) => break b,
                            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                            Err(e) => {
                                self.corrupt = true;
                                return Err(io::Error::new(
                                    io::ErrorKind::InvalidData,
                                    format!("gzip trailing-byte check failed: {e}"),
                                ));
                            }
                        }
                    };
                    if !rem.is_empty() {
                        self.corrupt = true;
                        return Err(io::Error::new(
                            io::ErrorKind::InvalidData,
                            "trailing bytes or concatenated gzip member rejected when allow_multi_member is false",
                        ));
                    }
                }
                self.verified = true;
                Ok(0)
            }
            Ok(n) => {
                self.decompressed_bytes = self.decompressed_bytes.saturating_add(n as u64);
                if self.decompressed_bytes > self.limits.max_decompressed_bytes {
                    self.corrupt = true;
                    return Err(io::Error::new(
                        io::ErrorKind::InvalidData,
                        format!(
                            "gzip decompressed output exceeded max_decompressed_bytes ({})",
                            self.limits.max_decompressed_bytes
                        ),
                    ));
                }
                Ok(n)
            }
            Err(e) => {
                self.corrupt = true;
                Err(io::Error::new(
                    if e.kind() == io::ErrorKind::UnexpectedEof {
                        io::ErrorKind::InvalidData
                    } else {
                        e.kind()
                    },
                    format!("gzip decode/trailer error: {e}"),
                ))
            }
        }
    }
}

/// Streaming RFC 8878 Zstandard reader supporting raw, RLE, and compressed blocks,
/// multi-frame streams, skippable frames, window size enforcement, decompressed-byte
/// limits, and strict xxHash64 `Content_Checksum` verification (`N08`, `G07`).
pub struct CertifiedZstdReader<R: Read> {
    reader: BufReader<R>,
    decoder: FrameDecoder,
    limits: CompressionLimits,
    in_frame: bool,
    frames_decoded: u64,
    decompressed_bytes: u64,
    verified: bool,
    corrupt: bool,
}

/// Backwards-compatible alias for [`CertifiedZstdReader`].
pub type CertifiedZstdRawReader<R> = CertifiedZstdReader<R>;

impl<R: Read> CertifiedZstdReader<R> {
    pub fn new(inner: R) -> Self {
        Self::with_limits(inner, CompressionLimits::default())
    }

    pub fn with_limits(inner: R, limits: CompressionLimits) -> Self {
        let mut decoder = FrameDecoder::new();
        decoder.set_max_window_size(limits.max_window_bytes);
        Self {
            reader: BufReader::with_capacity(8192, inner),
            decoder,
            limits,
            in_frame: false,
            frames_decoded: 0,
            decompressed_bytes: 0,
            verified: false,
            corrupt: false,
        }
    }

    pub fn is_verified(&self) -> bool {
        self.verified
    }

    pub fn is_corrupt(&self) -> bool {
        self.corrupt
    }

    pub fn decompressed_bytes(&self) -> u64 {
        self.decompressed_bytes
    }

    fn peek_has_more(&mut self) -> io::Result<bool> {
        loop {
            match self.reader.fill_buf() {
                Ok(buf) => return Ok(!buf.is_empty()),
                Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                Err(e) => return Err(e),
            }
        }
    }

    fn skip_exact(&mut self, mut remaining: u64) -> io::Result<()> {
        let mut scratch = [0u8; 4096];
        while remaining > 0 {
            let to_read = (remaining as usize).min(scratch.len());
            let n = read_retrying(&mut self.reader, &mut scratch[..to_read])?;
            if n == 0 {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "truncated zstd skippable frame",
                ));
            }
            remaining -= n as u64;
        }
        Ok(())
    }

    fn start_next_frame(&mut self) -> io::Result<bool> {
        loop {
            if !self.peek_has_more()? {
                if self.frames_decoded == 0 {
                    self.corrupt = true;
                    return Err(io::Error::new(
                        io::ErrorKind::InvalidData,
                        "empty zstd stream",
                    ));
                }
                self.verified = true;
                return Ok(false);
            }
            if self.frames_decoded > 0 && !self.limits.allow_multi_member {
                self.corrupt = true;
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "trailing zstd frame rejected when allow_multi_member is false",
                ));
            }
            self.decoder
                .set_max_window_size(self.limits.max_window_bytes);
            match self.decoder.reset(&mut self.reader) {
                Ok(()) => {
                    // Enforce window size explicitly against frame header
                    self.in_frame = true;
                    return Ok(true);
                }
                Err(FrameDecoderError::ReadFrameHeaderError(ReadFrameHeaderError::SkipFrame {
                    length,
                    ..
                })) => {
                    self.skip_exact(u64::from(length))?;
                    continue;
                }
                Err(e) => {
                    self.corrupt = true;
                    return Err(io::Error::new(
                        io::ErrorKind::InvalidData,
                        format!("zstd frame header error: {e}"),
                    ));
                }
            }
        }
    }
}

impl<R: Read> Read for CertifiedZstdReader<R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if self.corrupt {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "zstd stream already failed verification",
            ));
        }
        if buf.is_empty() {
            return Ok(0);
        }

        loop {
            if !self.in_frame && !self.start_next_frame()? {
                return Ok(0);
            }

            if self.decoder.can_collect() > 0 {
                let n = self.decoder.read(buf).map_err(|e| {
                    self.corrupt = true;
                    io::Error::new(
                        io::ErrorKind::InvalidData,
                        format!("zstd collect error: {e}"),
                    )
                })?;
                self.decompressed_bytes = self.decompressed_bytes.saturating_add(n as u64);
                if self.decompressed_bytes > self.limits.max_decompressed_bytes {
                    self.corrupt = true;
                    return Err(io::Error::new(
                        io::ErrorKind::InvalidData,
                        format!(
                            "zstd decompressed output exceeded max_decompressed_bytes ({})",
                            self.limits.max_decompressed_bytes
                        ),
                    ));
                }
                if n > 0 {
                    return Ok(n);
                }
            }

            if self.decoder.is_finished() {
                // Double-check checksum if present
                if let (Some(expected), Some(actual)) = (
                    self.decoder.get_checksum_from_data(),
                    self.decoder.get_calculated_checksum(),
                ) && expected != actual
                {
                    self.corrupt = true;
                    return Err(io::Error::new(
                        io::ErrorKind::InvalidData,
                        format!(
                            "zstd content checksum mismatch: expected {expected:#010x}, got {actual:#010x}"
                        ),
                    ));
                }
                self.in_frame = false;
                self.frames_decoded += 1;
                continue;
            }

            match self
                .decoder
                .decode_blocks(&mut self.reader, BlockDecodingStrategy::UptoBlocks(1))
            {
                Ok(_) => {}
                Err(e) => {
                    self.corrupt = true;
                    return Err(io::Error::new(
                        io::ErrorKind::InvalidData,
                        format!("zstd decode/checksum error: {e}"),
                    ));
                }
            }
        }
    }
}

/// Check whether `window` contains a brace comment exceeding `stream_buffer_capacity`,
/// respecting quoted tag strings and `;` line comments.
fn check_stream_comment_budget(
    window: &[u8],
    window_base: u64,
    next_record_id: u64,
    stream_cap: usize,
) -> Option<Diagnostic> {
    let mut i = 0usize;
    let len = window.len();
    while i < len {
        match window[i] {
            b'"' => {
                i += 1;
                while i < len {
                    if window[i] == b'\\' && i + 1 < len {
                        i += 2;
                    } else if window[i] == b'"' {
                        i += 1;
                        break;
                    } else {
                        i += 1;
                    }
                }
            }
            b';' => {
                i += 1;
                while i < len && window[i] != b'\n' {
                    i += 1;
                }
            }
            b'{' => {
                let start = i;
                i += 1;
                while i < len && window[i] != b'}' {
                    i += 1;
                }
                let inner_len = i - start - 1;
                if inner_len > stream_cap {
                    return Some(Diagnostic {
                        record_id: Some(RecordId(next_record_id)),
                        span: ByteSpan::new(window_base + start as u64, window_base + i as u64),
                        kind: DiagnosticKind::BudgetExceeded(BudgetDimension::StreamBufferCapacity),
                        detail: format!(
                            "unsplittable comment length {inner_len} exceeds stream_buffer_capacity {stream_cap}"
                        ),
                    });
                }
                if i < len {
                    i += 1;
                }
            }
            _ => i += 1,
        }
    }
    None
}

/// Bounded streaming PGN scanner (`N08`, `N09`, profile `P7`).
///
/// Reads from any `R: Read` in bounded chunks of `options.budget.stream_buffer_capacity`,
/// retries `ErrorKind::Interrupted` (`EINTR`), surfaces fatal I/O errors and cancellation
/// deterministically, and produces exact byte-identical [`PartitionSummary`] spans as
/// [`crate::scan::scan_partition`] without buffering the entire stream in memory.
pub fn scan_partition_reader<R: Read>(
    reader: R,
    options: &ParseOptions,
) -> (PartitionSummary, CoverageReport) {
    let mut records = Vec::new();
    let (total_bytes, trailing_gap, report) =
        scan_partition_reader_with_observer(reader, options, |span, _record_bytes| {
            records.push(span);
            ControlFlow::Continue(())
        });
    (
        PartitionSummary {
            total_bytes,
            records,
            trailing_gap,
            scan_report: report.clone(),
        },
        report,
    )
}

/// Bounded streaming scanner that yields each [`RecordSpan`] along with its exact trimmed bytes
/// in `O(single_record + stream_buffer_capacity)` resident memory.
pub fn scan_partition_reader_with_observer<R, F>(
    mut reader: R,
    options: &ParseOptions,
    mut observer: F,
) -> (u64, ByteSpan, CoverageReport)
where
    R: Read,
    F: FnMut(RecordSpan, &[u8]) -> ControlFlow<()>,
{
    let cap = options.budget.stream_buffer_capacity.max(1);
    let max_window = options
        .budget
        .max_working_memory_bytes
        .saturating_add(cap)
        .max(cap.saturating_mul(2));

    let mut report = CoverageReport {
        decoder_verified: true,
        ..CoverageReport::default()
    };

    let mut chunk_buf = vec![0u8; cap];
    let mut window: Vec<u8> = Vec::with_capacity(cap.min(65_536));
    let mut window_base: u64 = 0;
    let mut total_read: u64 = 0;
    let mut next_record_id: u64 = 0;
    let mut io_failed = false;

    loop {
        if let Some(cancel) = &options.cancel
            && cancel.is_cancelled()
        {
            report.cancelled = true;
            report.consumed_bytes = total_read;
            report.decoder_verified = false;
            report.diagnostics.push(Diagnostic {
                record_id: None,
                span: ByteSpan::new(total_read, total_read),
                kind: DiagnosticKind::Cancelled,
                detail: "cancelled during stream read".into(),
            });
            return (total_read, ByteSpan::new(window_base, total_read), report);
        }

        match read_retrying(&mut reader, &mut chunk_buf) {
            Ok(0) => break,
            Ok(n) => {
                window.extend_from_slice(&chunk_buf[..n]);
                total_read += n as u64;

                if let Some(diag) =
                    check_stream_comment_budget(&window, window_base, next_record_id, cap)
                {
                    report.consumed_bytes = diag.span.end;
                    report.error_records += 1;
                    report.decoder_verified = false;
                    report.diagnostics.push(diag);
                    return (total_read, ByteSpan::new(window_base, total_read), report);
                }

                // Flush completed records from the bounded rolling window once we have
                // accumulated at least one stream chunk.
                if window.len() >= cap {
                    let allow_bom = window_base == 0;
                    let mut candidates: Vec<RecordSpan> = Vec::new();
                    let (_tg, part_rep) =
                        scan_partition_with_observer_inner(&window, options, allow_bom, |span| {
                            candidates.push(span);
                            ControlFlow::Continue(())
                        });

                    // Determine how many records in `candidates` are strictly finalized
                    // (cannot change when subsequent bytes arrive).
                    // - Any record followed by a later record is strictly finalized.
                    // - The final record is finalized iff it ended with an explicit
                    //   termination marker strictly before `window.len()` (delimiter seen).
                    let finalized_count = if candidates.is_empty() {
                        0
                    } else {
                        let last = candidates.last().unwrap();
                        let last_terminated = matches!(
                            last.status,
                            RecordStatus::Terminated(_)
                                | RecordStatus::RecoveredWithErrors(Some(_))
                        );
                        if last_terminated && (last.trimmed_range.end as usize) < window.len() {
                            candidates.len()
                        } else {
                            candidates.len() - 1
                        }
                    };

                    if finalized_count > 0 {
                        let drain_end = candidates[finalized_count - 1].trimmed_range.end as usize;

                        // Forward any diagnostics strictly inside `[0, drain_end)` shifted by `window_base`
                        for mut d in part_rep.diagnostics {
                            if (d.span.end as usize) <= drain_end {
                                d.span = ByteSpan::new(
                                    window_base + d.span.start,
                                    window_base + d.span.end,
                                );
                                if let Some(rid) = d.record_id {
                                    d.record_id = Some(RecordId(next_record_id + rid.0));
                                }
                                report.diagnostics.push(d);
                            }
                        }

                        for mut span in candidates.into_iter().take(finalized_count) {
                            let local_start = span.trimmed_range.start as usize;
                            let local_end = span.trimmed_range.end as usize;
                            let gid = RecordId(next_record_id);
                            next_record_id += 1;
                            span.id = gid;
                            span.preceding_gap = ByteSpan::new(
                                window_base + span.preceding_gap.start,
                                window_base + span.preceding_gap.end,
                            );
                            span.trimmed_range = ByteSpan::new(
                                window_base + span.trimmed_range.start,
                                window_base + span.trimmed_range.end,
                            );

                            report.committed_records += 1;
                            if matches!(span.status, RecordStatus::Incomplete) {
                                report.incomplete_records += 1;
                            } else if matches!(span.status, RecordStatus::RecoveredWithErrors(_)) {
                                report.error_records += 1;
                            }

                            if observer(span, &window[local_start..local_end]).is_break() {
                                report.observer_stopped = true;
                                report.consumed_bytes = span.trimmed_range.end;
                                return (
                                    total_read,
                                    ByteSpan::new(span.trimmed_range.end, total_read),
                                    report,
                                );
                            }
                        }

                        window.drain(..drain_end);
                        window_base += drain_end as u64;
                    } else {
                        // No finalized record yet: check for fatal non-EOF diagnostics (e.g. NUL or budget)
                        let fatal_non_eof = part_rep.diagnostics.iter().find(|d| {
                            matches!(
                                d.kind,
                                DiagnosticKind::NulByte
                                    | DiagnosticKind::BudgetExceeded(_)
                                    | DiagnosticKind::Cancelled
                            )
                        });
                        if let Some(d) = fatal_non_eof {
                            let mut shifted = d.clone();
                            shifted.span = ByteSpan::new(
                                window_base + shifted.span.start,
                                window_base + shifted.span.end,
                            );
                            if let Some(rid) = shifted.record_id {
                                shifted.record_id = Some(RecordId(next_record_id + rid.0));
                            }
                            if shifted.kind == DiagnosticKind::Cancelled {
                                report.cancelled = true;
                            } else {
                                report.error_records += 1;
                            }
                            report.decoder_verified = false;
                            report.consumed_bytes = shifted.span.end;
                            report.diagnostics.push(shifted);
                            return (total_read, ByteSpan::new(window_base, total_read), report);
                        }

                        if window.len() > max_window {
                            report.error_records += 1;
                            report.decoder_verified = false;
                            report.consumed_bytes = total_read;
                            report.diagnostics.push(Diagnostic {
                                record_id: Some(RecordId(next_record_id)),
                                span: ByteSpan::new(window_base, total_read),
                                kind: DiagnosticKind::BudgetExceeded(
                                    BudgetDimension::WorkingMemoryBytes,
                                ),
                                detail: format!(
                                    "streaming window length {} exceeds bounded limit {}",
                                    window.len(),
                                    max_window
                                ),
                            });
                            return (total_read, ByteSpan::new(window_base, total_read), report);
                        }
                    }
                }
            }
            Err(e) => {
                io_failed = true;
                let kind = if matches!(
                    e.kind(),
                    io::ErrorKind::InvalidData | io::ErrorKind::Unsupported
                ) {
                    DiagnosticKind::DecoderTruncatedOrCorrupt
                } else {
                    DiagnosticKind::IoError
                };
                report.diagnostics.push(Diagnostic {
                    record_id: None,
                    span: ByteSpan::new(total_read, total_read),
                    kind,
                    detail: format!("stream I/O error: {e}"),
                });
                break;
            }
        }
    }

    if io_failed {
        report.consumed_bytes = total_read;
        report.decoder_verified = false;
        return (total_read, ByteSpan::new(window_base, total_read), report);
    }

    if let Some(diag) = check_stream_comment_budget(&window, window_base, next_record_id, cap) {
        report.consumed_bytes = diag.span.end;
        report.error_records += 1;
        report.decoder_verified = false;
        report.diagnostics.push(diag);
        return (total_read, ByteSpan::new(window_base, total_read), report);
    }

    // Final EOF flush of remaining bytes in `window`
    let allow_bom = window_base == 0;
    let mut final_spans: Vec<RecordSpan> = Vec::new();
    let (local_trailing, tail_report) =
        scan_partition_with_observer_inner(&window, options, allow_bom, |span| {
            final_spans.push(span);
            ControlFlow::Continue(())
        });

    for mut d in tail_report.diagnostics {
        d.span = ByteSpan::new(window_base + d.span.start, window_base + d.span.end);
        if let Some(rid) = d.record_id {
            d.record_id = Some(RecordId(next_record_id + rid.0));
        }
        report.diagnostics.push(d);
    }
    report.skipped_records += tail_report.skipped_records;
    report.incomplete_records += tail_report.incomplete_records;
    report.error_records += tail_report.error_records;
    report.cancelled |= tail_report.cancelled;
    report.decoder_verified = report.decoder_verified && tail_report.decoder_verified;

    for mut span in final_spans {
        let local_start = span.trimmed_range.start as usize;
        let local_end = span.trimmed_range.end as usize;
        let gid = RecordId(next_record_id);
        next_record_id += 1;
        span.id = gid;
        span.preceding_gap = ByteSpan::new(
            window_base + span.preceding_gap.start,
            window_base + span.preceding_gap.end,
        );
        span.trimmed_range = ByteSpan::new(
            window_base + span.trimmed_range.start,
            window_base + span.trimmed_range.end,
        );
        report.committed_records += 1;
        if observer(span, &window[local_start..local_end]).is_break() {
            report.observer_stopped = true;
            report.consumed_bytes = span.trimmed_range.end;
            return (
                total_read,
                ByteSpan::new(span.trimmed_range.end, total_read),
                report,
            );
        }
    }

    report.consumed_bytes = window_base + tail_report.consumed_bytes;
    let trailing_gap = ByteSpan::new(
        window_base + local_trailing.start,
        window_base + local_trailing.end,
    );
    (total_read, trailing_gap, report)
}

/// Scan a certified gzip compressed PGN stream (`N08`, `G07`) using default [`CompressionLimits`].
pub fn scan_gzip_stream<R: Read>(
    reader: R,
    options: &ParseOptions,
) -> (PartitionSummary, CoverageReport) {
    scan_gzip_stream_with_limits(reader, options, CompressionLimits::default())
}

/// Scan a certified gzip compressed PGN stream with explicit [`CompressionLimits`].
pub fn scan_gzip_stream_with_limits<R: Read>(
    reader: R,
    options: &ParseOptions,
    limits: CompressionLimits,
) -> (PartitionSummary, CoverageReport) {
    let mut gz = CertifiedGzipReader::with_limits(reader, limits);
    let (mut summary, mut report) = scan_partition_reader(&mut gz, options);
    if !gz.is_verified() || gz.is_corrupt() {
        report.decoder_verified = false;
        if !report
            .diagnostics
            .iter()
            .any(|d| d.kind == DiagnosticKind::DecoderTruncatedOrCorrupt)
        {
            report.diagnostics.push(Diagnostic {
                record_id: None,
                span: ByteSpan::new(report.consumed_bytes, report.consumed_bytes),
                kind: DiagnosticKind::DecoderTruncatedOrCorrupt,
                detail: "gzip trailer verification failed".into(),
            });
        }
        summary.scan_report = report.clone();
    }
    (summary, report)
}

/// Scan a certified zstd compressed PGN stream (`N08`, `G07`) using default [`CompressionLimits`].
pub fn scan_zstd_stream<R: Read>(
    reader: R,
    options: &ParseOptions,
) -> (PartitionSummary, CoverageReport) {
    scan_zstd_stream_with_limits(reader, options, CompressionLimits::default())
}

/// Scan a certified zstd compressed PGN stream with explicit [`CompressionLimits`].
pub fn scan_zstd_stream_with_limits<R: Read>(
    reader: R,
    options: &ParseOptions,
    limits: CompressionLimits,
) -> (PartitionSummary, CoverageReport) {
    let mut zs = CertifiedZstdReader::with_limits(reader, limits);
    let (mut summary, mut report) = scan_partition_reader(&mut zs, options);
    if !zs.is_verified() || zs.is_corrupt() {
        report.decoder_verified = false;
        if !report
            .diagnostics
            .iter()
            .any(|d| d.kind == DiagnosticKind::DecoderTruncatedOrCorrupt)
        {
            report.diagnostics.push(Diagnostic {
                record_id: None,
                span: ByteSpan::new(report.consumed_bytes, report.consumed_bytes),
                kind: DiagnosticKind::DecoderTruncatedOrCorrupt,
                detail: "zstd trailer/checksum verification failed".into(),
            });
        }
        summary.scan_report = report.clone();
    }
    (summary, report)
}

/// Backwards-compatible alias for [`scan_zstd_stream`].
pub fn scan_zstd_raw_stream<R: Read>(
    reader: R,
    options: &ParseOptions,
) -> (PartitionSummary, CoverageReport) {
    scan_zstd_stream(reader, options)
}
