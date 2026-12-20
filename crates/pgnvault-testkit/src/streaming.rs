//! Exhaustive 1-byte split, bounded chunk-size (64 B / 4,096 B / 64 KiB),
//! I/O fault injection, truncated compressed trailer, and 3-point cancellation harnesses (`N08`/`N09`).

use std::io::{self, Read};

use pgnvault_core::CancelToken;

/// Standard buffer capacities mandated by `N08` and `G07` (including the historical 4,096 B refill boundary).
pub const REQUIRED_STREAM_BUFFER_SIZES: [usize; 3] = [64, 4096, 65_536];

/// Yield every single 2-part split `(head, tail)` at byte index `0..=data.len()`.
pub fn all_one_byte_splits(data: &[u8]) -> impl Iterator<Item = (usize, &[u8], &[u8])> {
    (0..=data.len()).map(move |idx| (idx, &data[..idx], &data[idx..]))
}

/// Reader that delivers at most `chunk_size` bytes per `Read::read` call.
#[derive(Clone, Debug)]
pub struct FixedChunkReader<'a> {
    data: &'a [u8],
    pos: usize,
    chunk_size: usize,
}

impl<'a> FixedChunkReader<'a> {
    pub fn new(data: &'a [u8], chunk_size: usize) -> Self {
        assert!(chunk_size > 0, "chunk_size must be positive");
        Self {
            data,
            pos: 0,
            chunk_size,
        }
    }

    pub fn bytes_read(&self) -> usize {
        self.pos
    }
}

impl Read for FixedChunkReader<'_> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if self.pos >= self.data.len() {
            return Ok(0);
        }
        let n = (self.data.len() - self.pos)
            .min(self.chunk_size)
            .min(buf.len());
        buf[..n].copy_from_slice(&self.data[self.pos..self.pos + n]);
        self.pos += n;
        Ok(n)
    }
}

/// Reader that delivers an exact arbitrary sequence of chunk lengths (e.g., 1-byte split `[k, len-k]`).
#[derive(Clone, Debug)]
pub struct ScheduledChunkReader<'a> {
    data: &'a [u8],
    pos: usize,
    schedule: Vec<usize>,
    step: usize,
}

impl<'a> ScheduledChunkReader<'a> {
    pub fn from_split(data: &'a [u8], split_at: usize) -> Self {
        assert!(split_at <= data.len());
        let mut schedule = Vec::new();
        if split_at > 0 {
            schedule.push(split_at);
        }
        if split_at < data.len() {
            schedule.push(data.len() - split_at);
        }
        Self {
            data,
            pos: 0,
            schedule,
            step: 0,
        }
    }

    pub fn from_schedule(data: &'a [u8], schedule: Vec<usize>) -> Self {
        Self {
            data,
            pos: 0,
            schedule,
            step: 0,
        }
    }
}

impl Read for ScheduledChunkReader<'_> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if self.pos >= self.data.len() {
            return Ok(0);
        }
        let limit = self
            .schedule
            .get(self.step)
            .copied()
            .unwrap_or(self.data.len() - self.pos)
            .max(1);
        let n = (self.data.len() - self.pos).min(limit).min(buf.len());
        buf[..n].copy_from_slice(&self.data[self.pos..self.pos + n]);
        self.pos += n;
        if let Some(slot) = self.schedule.get_mut(self.step) {
            if n >= *slot {
                self.step += 1;
            } else {
                *slot -= n;
            }
        }
        Ok(n)
    }
}

/// Fault injection behavior at a chosen byte offset (`G07`, `N08`/`N09`).
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum FaultKind {
    /// Emit `io::ErrorKind::Interrupted` once (transient; readers MUST retry without losing bytes).
    TransientInterruptedOnce,
    /// Emit fatal `io::ErrorKind::UnexpectedEof` at `trigger_offset`.
    FatalUnexpectedEof,
    /// Emit fatal `io::ErrorKind::BrokenPipe` at `trigger_offset`.
    FatalBrokenPipe,
}

/// Reader that injects an `io::Error` at `trigger_offset`.
#[derive(Clone, Debug)]
pub struct FaultInjectReader<'a> {
    data: &'a [u8],
    pos: usize,
    trigger_offset: usize,
    kind: FaultKind,
    fired: bool,
}

impl<'a> FaultInjectReader<'a> {
    pub fn new(data: &'a [u8], trigger_offset: usize, kind: FaultKind) -> Self {
        Self {
            data,
            pos: 0,
            trigger_offset: trigger_offset.min(data.len()),
            kind,
            fired: false,
        }
    }

    pub fn fired(&self) -> bool {
        self.fired
    }
}

impl Read for FaultInjectReader<'_> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if self.pos == self.trigger_offset && !self.fired {
            self.fired = true;
            return match self.kind {
                FaultKind::TransientInterruptedOnce => {
                    Err(io::Error::new(io::ErrorKind::Interrupted, "injected EINTR"))
                }
                FaultKind::FatalUnexpectedEof => Err(io::Error::new(
                    io::ErrorKind::UnexpectedEof,
                    "injected unexpected EOF",
                )),
                FaultKind::FatalBrokenPipe => Err(io::Error::new(
                    io::ErrorKind::BrokenPipe,
                    "injected broken pipe",
                )),
            };
        }
        if self.pos >= self.data.len() {
            return Ok(0);
        }
        let ceiling = if !self.fired && self.pos < self.trigger_offset {
            self.trigger_offset
        } else {
            self.data.len()
        };
        let n = (ceiling - self.pos).min(buf.len());
        buf[..n].copy_from_slice(&self.data[self.pos..self.pos + n]);
        self.pos += n;
        Ok(n)
    }
}

/// Reader that cancels a [`CancelToken`] once `cancel_after_bytes` decoded bytes have been read.
#[derive(Clone, Debug)]
pub struct CancelAfterReader<'a> {
    data: &'a [u8],
    pos: usize,
    cancel_after_bytes: usize,
    token: CancelToken,
}

impl<'a> CancelAfterReader<'a> {
    pub fn new(data: &'a [u8], cancel_after_bytes: usize, token: CancelToken) -> Self {
        Self {
            data,
            pos: 0,
            cancel_after_bytes,
            token,
        }
    }
}

impl Read for CancelAfterReader<'_> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if self.pos >= self.cancel_after_bytes {
            self.token.cancel();
        }
        if self.pos >= self.data.len() {
            return Ok(0);
        }
        let max_before_cancel = if self.pos < self.cancel_after_bytes {
            self.cancel_after_bytes - self.pos
        } else {
            self.data.len() - self.pos
        };
        let n = max_before_cancel
            .min(buf.len())
            .max(1)
            .min(self.data.len() - self.pos);
        buf[..n].copy_from_slice(&self.data[self.pos..self.pos + n]);
        self.pos += n;
        if self.pos >= self.cancel_after_bytes {
            self.token.cancel();
        }
        Ok(n)
    }
}

/// Three normative cancellation points required by `N09` and `G07`.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum CancellationPoint {
    BeforeFirstGame,
    AfterFirstMove,
    MidVariation,
}

/// Minimal valid RFC 1952 gzip frame wrapping stored (uncompressed) DEFLATE blocks,
/// plus a truncated-trailer variant that delivers the full PGN bytes before failing at trailer EOF.
pub fn build_gzip_stored_frame(payload: &[u8]) -> Vec<u8> {
    assert!(payload.len() <= u16::MAX as usize);
    let mut out = Vec::with_capacity(payload.len() + 23);
    // Gzip header: ID1, ID2, CM=8 (DEFLATE), FLG=0, MTIME=0, XFL=0, OS=255
    out.extend_from_slice(&[0x1f, 0x8b, 0x08, 0x00, 0, 0, 0, 0, 0x00, 0xff]);
    // Single final stored DEFLATE block: BFINAL=1, BTYPE=00 -> 0x01
    out.push(0x01);
    let len = payload.len() as u16;
    let nlen = !len;
    out.extend_from_slice(&len.to_le_bytes());
    out.extend_from_slice(&nlen.to_le_bytes());
    out.extend_from_slice(payload);
    // CRC32 (IEEE 802.3) + ISIZE
    let crc = crc32_ieee(payload);
    out.extend_from_slice(&crc.to_le_bytes());
    out.extend_from_slice(&(payload.len() as u32).to_le_bytes());
    out
}

/// Truncate the final 4 bytes (ISIZE) from a valid gzip frame so all decoded PGN bytes
/// arrive intact, yet trailer verification MUST fail (`decoder_verified = false`, `G07`).
pub fn build_truncated_gzip_trailer(payload: &[u8]) -> Vec<u8> {
    let mut frame = build_gzip_stored_frame(payload);
    frame.truncate(frame.len() - 4);
    frame
}

/// Minimal valid RFC 8878 zstd raw-block frame with `Content_Checksum_flag = 1`,
/// plus a truncated-checksum variant (missing the 4-byte xxHash64 low32 trailer).
pub fn build_zstd_raw_frame_truncated_checksum(payload: &[u8]) -> Vec<u8> {
    assert!(payload.len() < (1 << 21));
    let mut out = Vec::with_capacity(payload.len() + 10);
    // Zstd magic number 0xFD2FB528 little-endian
    out.extend_from_slice(&[0x28, 0xb5, 0x2f, 0xfd]);
    // Frame_Header_Descriptor: Single_Segment_flag=1 (bit 5), Content_Checksum_flag=1 (bit 2), FCS_Field_Size=0 (1-byte if <=255)
    assert!(payload.len() <= 255);
    out.push(0b0010_0100);
    // Frame_Content_Size (1 byte)
    out.push(payload.len() as u8);
    // Last_Block=1 (bit 0), Block_Type=00 (Raw_Block), Block_Size = payload.len() << 3
    let header_u32 = 1u32 | ((payload.len() as u32) << 3);
    out.extend_from_slice(&header_u32.to_le_bytes()[..3]);
    out.extend_from_slice(payload);
    // Deliberately omit the mandatory 4-byte Content_Checksum trailer!
    out
}

/// Read all bytes from any `Read` source retrying `ErrorKind::Interrupted` cleanly.
pub fn read_all_retrying_eintr<R: Read>(mut reader: R) -> io::Result<Vec<u8>> {
    let mut out = Vec::new();
    let mut buf = [0u8; 64];
    loop {
        match reader.read(&mut buf) {
            Ok(0) => return Ok(out),
            Ok(n) => out.extend_from_slice(&buf[..n]),
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(e),
        }
    }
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
