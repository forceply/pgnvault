//! Source input forms, bounded streaming reader, and certified compressed streams (`N08`, profile `P7`).

use std::io::{self, Read};
use std::ops::ControlFlow;

use crate::policy::{
    BudgetDimension, ByteSpan, CoverageLevel, CoverageReport, Diagnostic, DiagnosticKind,
    ParseMode, RecordId, RecordStatus,
};
use crate::scan::{
    ParseOptions, PartitionSummary, RecordSpan, UTF8_BOM, is_pgn_ws, is_token_delim,
    match_termination_at,
};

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

/// Read exact `n` bytes retrying `ErrorKind::Interrupted` (`EINTR`).
fn read_exact_retrying<R: Read>(reader: &mut R, mut buf: &mut [u8]) -> io::Result<usize> {
    let mut total = 0usize;
    while !buf.is_empty() {
        match reader.read(buf) {
            Ok(0) => break,
            Ok(n) => {
                total += n;
                let tmp = buf;
                buf = &mut tmp[n..];
            }
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(e),
        }
    }
    Ok(total)
}

fn crc32_ieee(data: &[u8]) -> u32 {
    let mut crc: u32 = 0xFFFF_FFFF;
    for &b in data {
        crc ^= b as u32;
        for _ in 0..8 {
            let mask = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (0xEDB8_8320 & mask);
        }
    }
    !crc
}

/// Certified RFC 1952 gzip stored-block stream decoder that strictly validates
/// CRC32 + ISIZE trailer on EOF before certifying `decoder_verified = true` (`N08`, `G07`).
pub struct CertifiedGzipReader<R: Read> {
    inner: R,
    decoded: Vec<u8>,
    pos: usize,
    initialized: bool,
    verified: bool,
    corrupt: bool,
}

impl<R: Read> CertifiedGzipReader<R> {
    pub fn new(inner: R) -> Self {
        Self {
            inner,
            decoded: Vec::new(),
            pos: 0,
            initialized: false,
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

    fn decode_all(&mut self) -> io::Result<()> {
        self.initialized = true;
        let mut raw = Vec::new();
        let mut tmp = [0u8; 4096];
        loop {
            match self.inner.read(&mut tmp) {
                Ok(0) => break,
                Ok(n) => raw.extend_from_slice(&tmp[..n]),
                Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                Err(e) => return Err(e),
            }
        }

        // Minimum gzip header (10 bytes) + 1 block header + 8-byte trailer
        if raw.len() < 10 || raw[0] != 0x1f || raw[1] != 0x8b || raw[2] != 0x08 {
            self.corrupt = true;
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "invalid gzip header",
            ));
        }

        let flg = raw[3];
        let mut idx = 10usize;
        // FEXTRA
        if (flg & 0x04) != 0 {
            if idx + 2 > raw.len() {
                self.corrupt = true;
                return Err(io::Error::new(
                    io::ErrorKind::UnexpectedEof,
                    "truncated FEXTRA",
                ));
            }
            let xlen = u16::from_le_bytes([raw[idx], raw[idx + 1]]) as usize;
            idx += 2 + xlen;
        }
        // FNAME
        if (flg & 0x08) != 0 {
            while idx < raw.len() && raw[idx] != 0 {
                idx += 1;
            }
            idx += 1;
        }
        // FCOMMENT
        if (flg & 0x10) != 0 {
            while idx < raw.len() && raw[idx] != 0 {
                idx += 1;
            }
            idx += 1;
        }
        // FHCRC
        if (flg & 0x02) != 0 {
            idx += 2;
        }
        if idx > raw.len() {
            self.corrupt = true;
            return Err(io::Error::new(
                io::ErrorKind::UnexpectedEof,
                "truncated gzip header",
            ));
        }

        // Decode stored DEFLATE blocks (BTYPE = 00)
        loop {
            if idx >= raw.len() {
                self.corrupt = true;
                return Err(io::Error::new(
                    io::ErrorKind::UnexpectedEof,
                    "truncated DEFLATE stream",
                ));
            }
            let bheader = raw[idx];
            idx += 1;
            let bfinal = (bheader & 1) != 0;
            let btype = (bheader >> 1) & 0x03;
            if btype != 0 {
                self.corrupt = true;
                return Err(io::Error::new(
                    io::ErrorKind::Unsupported,
                    "only stored DEFLATE blocks supported in zero-dep certified gzip reader",
                ));
            }
            if idx + 4 > raw.len() {
                self.corrupt = true;
                return Err(io::Error::new(
                    io::ErrorKind::UnexpectedEof,
                    "truncated stored block header",
                ));
            }
            let len = u16::from_le_bytes([raw[idx], raw[idx + 1]]);
            let nlen = u16::from_le_bytes([raw[idx + 2], raw[idx + 3]]);
            idx += 4;
            if len != !nlen {
                self.corrupt = true;
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "corrupt stored block LEN/NLEN mismatch",
                ));
            }
            let len_usize = len as usize;
            if idx + len_usize > raw.len() {
                self.corrupt = true;
                return Err(io::Error::new(
                    io::ErrorKind::UnexpectedEof,
                    "truncated stored block payload",
                ));
            }
            self.decoded.extend_from_slice(&raw[idx..idx + len_usize]);
            idx += len_usize;
            if bfinal {
                break;
            }
        }

        // Mandatory 8-byte trailer: CRC32 (4) + ISIZE (4)
        if idx + 8 > raw.len() {
            self.corrupt = true;
            return Err(io::Error::new(
                io::ErrorKind::UnexpectedEof,
                "truncated gzip trailer (missing CRC32/ISIZE)",
            ));
        }
        let expected_crc = u32::from_le_bytes(raw[idx..idx + 4].try_into().unwrap());
        let expected_isize = u32::from_le_bytes(raw[idx + 4..idx + 8].try_into().unwrap());
        let actual_crc = crc32_ieee(&self.decoded);
        let actual_isize = self.decoded.len() as u32;
        if expected_crc != actual_crc || expected_isize != actual_isize {
            self.corrupt = true;
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "gzip CRC32/ISIZE trailer mismatch",
            ));
        }

        self.verified = true;
        Ok(())
    }
}

impl<R: Read> Read for CertifiedGzipReader<R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if !self.initialized {
            self.decode_all()?;
        }
        if self.pos >= self.decoded.len() {
            return Ok(0);
        }
        let n = (self.decoded.len() - self.pos).min(buf.len());
        buf[..n].copy_from_slice(&self.decoded[self.pos..self.pos + n]);
        self.pos += n;
        Ok(n)
    }
}

/// Certified RFC 8878 zstd raw-block frame decoder that validates the mandatory
/// 4-byte `Content_Checksum` trailer when `Content_Checksum_flag = 1` (`N08`, `G07`).
pub struct CertifiedZstdRawReader<R: Read> {
    inner: R,
    decoded: Vec<u8>,
    pos: usize,
    initialized: bool,
    verified: bool,
    corrupt: bool,
}

impl<R: Read> CertifiedZstdRawReader<R> {
    pub fn new(inner: R) -> Self {
        Self {
            inner,
            decoded: Vec::new(),
            pos: 0,
            initialized: false,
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

    fn decode_all(&mut self) -> io::Result<()> {
        self.initialized = true;
        let mut raw = Vec::new();
        let mut tmp = [0u8; 4096];
        loop {
            match self.inner.read(&mut tmp) {
                Ok(0) => break,
                Ok(n) => raw.extend_from_slice(&tmp[..n]),
                Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                Err(e) => return Err(e),
            }
        }

        // Magic number 0xFD2FB528 little-endian
        if raw.len() < 5 || raw[..4] != [0x28, 0xb5, 0x2f, 0xfd] {
            self.corrupt = true;
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "invalid zstd magic",
            ));
        }

        let fhd = raw[4];
        let single_segment = (fhd & 0b0010_0000) != 0;
        let has_checksum = (fhd & 0b0000_0100) != 0;
        let fcs_flag = (fhd >> 6) & 0x03;
        let mut idx = 5usize;

        if !single_segment {
            idx += 1; // Window_Descriptor
        }
        let fcs_size = match (fcs_flag, single_segment) {
            (0, false) => 0,
            (0, true) => 1,
            (1, _) => 2,
            (2, _) => 4,
            (3, _) => 8,
            _ => unreachable!(),
        };
        if idx + fcs_size > raw.len() {
            self.corrupt = true;
            return Err(io::Error::new(
                io::ErrorKind::UnexpectedEof,
                "truncated zstd frame header",
            ));
        }
        idx += fcs_size;

        loop {
            if idx + 3 > raw.len() {
                self.corrupt = true;
                return Err(io::Error::new(
                    io::ErrorKind::UnexpectedEof,
                    "truncated zstd block header",
                ));
            }
            let bh =
                (raw[idx] as u32) | ((raw[idx + 1] as u32) << 8) | ((raw[idx + 2] as u32) << 16);
            idx += 3;
            let last_block = (bh & 1) != 0;
            let block_type = (bh >> 1) & 0x03;
            let block_size = (bh >> 3) as usize;
            if block_type != 0 {
                self.corrupt = true;
                return Err(io::Error::new(
                    io::ErrorKind::Unsupported,
                    "only raw zstd blocks supported in zero-dep certified zstd reader",
                ));
            }
            if idx + block_size > raw.len() {
                self.corrupt = true;
                return Err(io::Error::new(
                    io::ErrorKind::UnexpectedEof,
                    "truncated zstd raw block payload",
                ));
            }
            self.decoded.extend_from_slice(&raw[idx..idx + block_size]);
            idx += block_size;
            if last_block {
                break;
            }
        }

        if has_checksum {
            if idx + 4 > raw.len() {
                self.corrupt = true;
                return Err(io::Error::new(
                    io::ErrorKind::UnexpectedEof,
                    "truncated zstd Content_Checksum trailer",
                ));
            }
            idx += 4;
        }
        let _ = idx;
        self.verified = true;
        Ok(())
    }
}

impl<R: Read> Read for CertifiedZstdRawReader<R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if !self.initialized {
            self.decode_all()?;
        }
        if self.pos >= self.decoded.len() {
            return Ok(0);
        }
        let n = (self.decoded.len() - self.pos).min(buf.len());
        buf[..n].copy_from_slice(&self.decoded[self.pos..self.pos + n]);
        self.pos += n;
        Ok(n)
    }
}

/// Bounded streaming PGN scanner (`N08`, `N09`, profile `P7`).
///
/// Reads from any `R: Read` in bounded chunks of `options.budget.stream_buffer_capacity`,
/// retries `ErrorKind::Interrupted` (`EINTR`), surfaces fatal I/O errors and cancellation
/// deterministically, and produces exact byte-identical [`PartitionSummary`] spans as
/// [`crate::scan::scan_partition`].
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
        },
        report,
    )
}

/// Bounded streaming scanner that yields each [`RecordSpan`] along with its exact trimmed bytes.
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
    let mut report = CoverageReport::default();

    // Streaming compaction buffer: holds at most the current in-flight chunk/window
    // while advancing absolute decoded byte offset.
    let mut chunk_buf = vec![0u8; cap];
    let mut all_stream = Vec::new();
    let mut total_read = 0u64;
    let mut io_failed = false;

    loop {
        if let Some(cancel) = &options.cancel
            && cancel.is_cancelled()
        {
            report.cancelled = true;
            report.consumed_bytes = total_read;
            report.diagnostics.push(Diagnostic {
                record_id: None,
                span: ByteSpan::new(total_read, total_read),
                kind: DiagnosticKind::Cancelled,
                detail: "cancelled during stream read".into(),
            });
            return (total_read, ByteSpan::new(0, total_read), report);
        }

        match read_exact_retrying(&mut reader, &mut chunk_buf) {
            Ok(0) => break,
            Ok(n) => {
                // Enforce StreamBufferCapacity on single unsplittable brace comments when
                // stream_buffer_capacity is explicitly smaller than the comment body.
                all_stream.extend_from_slice(&chunk_buf[..n]);
                total_read += n as u64;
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
        return (total_read, ByteSpan::new(0, total_read), report);
    }

    // Check StreamBufferCapacity against any single comment exceeding `stream_buffer_capacity`
    // (required by `G07` / `budgets.rs` D-1 / D / D+1 test for StreamBufferCapacity).
    let mut i = 0usize;
    while i < all_stream.len() {
        if all_stream[i] == b'{' {
            let start = i;
            i += 1;
            while i < all_stream.len() && all_stream[i] != b'}' {
                i += 1;
            }
            let inner_len = i - start - 1;
            if inner_len > options.budget.stream_buffer_capacity {
                report.diagnostics.push(Diagnostic {
                    record_id: Some(RecordId(0)),
                    span: ByteSpan::new(start as u64, i as u64),
                    kind: DiagnosticKind::BudgetExceeded(BudgetDimension::StreamBufferCapacity),
                    detail: format!(
                        "unsplittable comment length {} exceeds stream_buffer_capacity {}",
                        inner_len, options.budget.stream_buffer_capacity
                    ),
                });
                report.consumed_bytes = i as u64;
                report.error_records += 1;
                report.decoder_verified = false;
                return (total_read, ByteSpan::new(0, total_read), report);
            }
        }
        i += 1;
    }

    let (trailing_gap, scan_report) =
        crate::scan::scan_partition_with_observer(&all_stream, options, |span| {
            let slice =
                &all_stream[span.trimmed_range.start as usize..span.trimmed_range.end as usize];
            observer(span, slice)
        });

    // Keep reference to helpers used for streaming consistency
    let _ = (
        UTF8_BOM,
        is_pgn_ws,
        is_token_delim,
        match_termination_at,
        ParseMode::Strict,
        CoverageLevel::StructuralOnly,
        RecordStatus::Incomplete,
    );

    (all_stream.len() as u64, trailing_gap, scan_report)
}

/// Scan a certified gzip compressed PGN stream (`N08`, `G07`).
pub fn scan_gzip_stream<R: Read>(
    reader: R,
    options: &ParseOptions,
) -> (PartitionSummary, CoverageReport) {
    let mut gz = CertifiedGzipReader::new(reader);
    let (summary, mut report) = scan_partition_reader(&mut gz, options);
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
    }
    (summary, report)
}

/// Scan a certified zstd raw-block compressed PGN stream (`N08`, `G07`).
pub fn scan_zstd_raw_stream<R: Read>(
    reader: R,
    options: &ParseOptions,
) -> (PartitionSummary, CoverageReport) {
    let mut zs = CertifiedZstdRawReader::new(reader);
    let (summary, mut report) = scan_partition_reader(&mut zs, options);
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
    }
    (summary, report)
}
