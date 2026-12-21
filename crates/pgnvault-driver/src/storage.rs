//! File-backed lock-coordinated two-phase commit, recovery, and persisted idempotency protocol.
//!
//! Protocol (`manifest.v1` + `gen-<G>.pgn`):
//! - The original backing `.pgn` file is NEVER modified (source immutability).
//! - Active committed state lives inside an adjacent workspace directory (by default
//!   `<pgn_path>.pgnvault/`) containing:
//!   - `write.lock`: cross-process OS advisory lock (`File::lock()` for commits,
//!     `File::lock_shared()` for opens).
//!   - `gen-<G>.pgn`: complete interoperable PGN snapshot for generation `G`
//!     (written via temp file + `sync_all()` + rename).
//!   - `manifest.v1`: minimal versioned, SHA-256-checksummed metadata linking
//!     original source SHA-256, current generation, active PGN filename + SHA-256,
//!     stable `GameId` slot mapping (`active_ids`, `mutated_ids`, `next_game_id`),
//!     and bounded persisted idempotency receipts (written via temp file +
//!     `sync_all()` + rename; on Windows fallback, preserves `manifest.v1.bak`
//!     until the replacement succeeds).
//! - Process interruption before `manifest.v1` publish leaves the last acknowledged
//!   generation readable (via `manifest.v1`, or `manifest.v1.bak` if interrupted during
//!   Windows backup-replace). Orphan `*.tmp.*` / superseded `gen-*.pgn` / stale
//!   `manifest.v1.bak` files are swept strictly while holding the exclusive write lock.
//! - Scope note: file writes call `sync_all()` (plus workspace directory `sync_all()` on
//!   Unix; Windows does not expose portable directory `fsync` here). Recovery is verified
//!   against process-crash and fault-injection checkpoints, not hardware power-loss tests.

use std::collections::{HashMap, HashSet};
use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use chessdb::GameId;
use chessdb::metadata::{Fact, Score};
use chessdb::query::Snapshot;
use chessdb::record::records::RecordKind;
use chessdb::record::{Error, Game, Line, Start};
use chessdb::write::{CommitReceipt, Mutation, MutationKey};

pub const MANIFEST_FORMAT_VERSION: u32 = 1;
pub const DEFAULT_RECEIPT_RETENTION: usize = 1024;
pub const DEFAULT_MAX_READER_BYTES: usize = 64 * 1024 * 1024;

static TMP_NONCE: AtomicU64 = AtomicU64::new(1);

/// Configuration for file-backed durable [`crate::PgnDatabase`] workspaces.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WorkspaceConfig {
    /// Maximum number of persisted idempotency receipts retained in `manifest.v1`.
    /// Oldest receipts beyond this limit are evicted FIFO on subsequent commits.
    pub receipt_retention: usize,
}

impl Default for WorkspaceConfig {
    fn default() -> Self {
        Self {
            receipt_retention: DEFAULT_RECEIPT_RETENTION,
        }
    }
}

/// Deterministic fault-injection checkpoints across the two-phase commit protocol.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum CommitFaultPoint {
    /// Fail immediately before writing the temporary PGN file.
    BeforePgnTempWrite,
    /// Fail mid-write of the temporary PGN file (simulates ENOSPC / disk full).
    DuringPgnTempWriteDiskFull,
    /// Fail after writing `gen-<G>.pgn.tmp` before syncing/renaming.
    AfterPgnTempWriteBeforeRename,
    /// Fail after renaming `gen-<G>.pgn` into place, before writing `manifest.v1.tmp`.
    AfterPgnRenameBeforeManifestWrite,
    /// Fail after writing `manifest.v1.tmp` before publishing `manifest.v1`.
    AfterManifestTempWriteBeforePublish,
    /// Fail after moving `manifest.v1` -> `manifest.v1.bak` and before renaming
    /// `manifest.v1.tmp` -> `manifest.v1` (models Windows backup-replace interruption).
    AfterManifestBackupBeforePublish,
    /// Fail when renaming `manifest.v1.tmp` -> `manifest.v1` during backup-replace
    /// (models Windows replacement or retry failure while preserving the backup).
    DuringManifestReplaceFailure,
    /// Triggered strictly AFTER `manifest.v1` has been published (for testing
    /// post-commit crash / cancellation behavior).
    AfterManifestPublish,
}

pub type CommitFaultCallback =
    Arc<dyn Fn(CommitFaultPoint) -> Result<(), Error> + Send + Sync + 'static>;

/// Pure-Rust FIPS 180-4 SHA-256 digest (`#![forbid(unsafe_code)]`, portable across OSes).
pub fn sha256_bytes(data: &[u8]) -> [u8; 32] {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4,
        0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe,
        0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f,
        0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
        0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc,
        0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
        0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116,
        0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
        0xc67178f2,
    ];
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];

    let bit_len = (data.len() as u64).wrapping_mul(8);
    let mut msg = Vec::with_capacity(data.len() + 72);
    msg.extend_from_slice(data);
    msg.push(0x80);
    while (msg.len() % 64) != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bit_len.to_be_bytes());

    for chunk in msg.chunks_exact(64) {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes(chunk[i * 4..i * 4 + 4].try_into().unwrap());
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }

        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = h;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let temp1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let temp2 = s0.wrapping_add(maj);

            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(temp1);
            d = c;
            c = b;
            b = a;
            a = temp1.wrapping_add(temp2);
        }

        h[0] = h[0].wrapping_add(a);
        h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c);
        h[3] = h[3].wrapping_add(d);
        h[4] = h[4].wrapping_add(e);
        h[5] = h[5].wrapping_add(f);
        h[6] = h[6].wrapping_add(g);
        h[7] = h[7].wrapping_add(hh);
    }

    let mut out = [0u8; 32];
    for (i, word) in h.iter().enumerate() {
        out[i * 4..i * 4 + 4].copy_from_slice(&word.to_be_bytes());
    }
    out
}

pub fn hex_encode(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut s = String::with_capacity(bytes.len() * 2);
    for &b in bytes {
        s.push(HEX[(b >> 4) as usize] as char);
        s.push(HEX[(b & 0x0f) as usize] as char);
    }
    s
}

pub fn hex_decode(s: &str) -> Result<Vec<u8>, Error> {
    if !s.len().is_multiple_of(2) {
        return Err(Error::Corrupt("odd-length hex string in manifest".into()));
    }
    let mut out = Vec::with_capacity(s.len() / 2);
    let bytes = s.as_bytes();
    for pair in bytes.chunks_exact(2) {
        let hi = from_hex_digit(pair[0])?;
        let lo = from_hex_digit(pair[1])?;
        out.push((hi << 4) | lo);
    }
    Ok(out)
}

fn from_hex_digit(b: u8) -> Result<u8, Error> {
    match b {
        b'0'..=b'9' => Ok(b - b'0'),
        b'a'..=b'f' => Ok(b - b'a' + 10),
        b'A'..=b'F' => Ok(b - b'A' + 10),
        _ => Err(Error::Corrupt("invalid hex digit in manifest".into())),
    }
}

pub fn sha256_hex(data: &[u8]) -> String {
    hex_encode(&sha256_bytes(data))
}

fn hash_str(buf: &mut Vec<u8>, s: &str) {
    buf.extend_from_slice(&(s.len() as u64).to_le_bytes());
    buf.extend_from_slice(s.as_bytes());
}

fn hash_opt_str(buf: &mut Vec<u8>, s: Option<&str>) {
    match s {
        Some(v) => {
            buf.push(1);
            hash_str(buf, v);
        }
        None => buf.push(0),
    }
}

fn hash_fact_u32(buf: &mut Vec<u8>, f: Fact<u32>) {
    match f {
        Fact::Value(v) => {
            buf.push(1);
            buf.extend_from_slice(&v.to_le_bytes());
        }
        Fact::Missing => buf.push(2),
        Fact::Undecodable => buf.push(3),
        Fact::Unsupported => buf.push(4),
    }
}

fn hash_fact_score(buf: &mut Vec<u8>, f: Fact<Score>) {
    match f {
        Fact::Value(Score::WhiteWin) => buf.push(1),
        Fact::Value(Score::BlackWin) => buf.push(2),
        Fact::Value(Score::Draw) => buf.push(3),
        Fact::Value(Score::Unfinished) => buf.push(4),
        Fact::Value(Score::BothLost) => buf.push(5),
        Fact::Missing => buf.push(6),
        Fact::Undecodable => buf.push(7),
        Fact::Value(other) => {
            buf.push(9);
            hash_str(buf, &format!("{other:?}"));
        }
        Fact::Unsupported => buf.push(8),
    }
}

fn hash_line(buf: &mut Vec<u8>, line: &Line) {
    buf.extend_from_slice(&(line.initial_comments.len() as u64).to_le_bytes());
    for c in &line.initial_comments {
        hash_str(buf, c);
    }
    buf.extend_from_slice(&(line.moves.len() as u64).to_le_bytes());
    for n in &line.moves {
        buf.extend_from_slice(&n.word.to_le_bytes());
        buf.extend_from_slice(&(n.annotation.before.len() as u64).to_le_bytes());
        for c in &n.annotation.before {
            hash_str(buf, c);
        }
        buf.extend_from_slice(&(n.annotation.after.len() as u64).to_le_bytes());
        for c in &n.annotation.after {
            hash_str(buf, c);
        }
        buf.extend_from_slice(&(n.annotation.nags.len() as u64).to_le_bytes());
        for &nag in &n.annotation.nags {
            buf.extend_from_slice(&nag.to_le_bytes());
        }
        buf.extend_from_slice(&(n.alternatives.len() as u64).to_le_bytes());
        for alt in &n.alternatives {
            hash_line(buf, alt);
        }
    }
}

fn hash_game(buf: &mut Vec<u8>, g: &Game) {
    buf.extend_from_slice(&g.header.id.0.to_le_bytes());
    hash_opt_str(buf, g.header.white.name.as_deref());
    hash_opt_str(buf, g.header.black.name.as_deref());
    hash_opt_str(buf, g.header.event.name.as_deref());
    hash_opt_str(buf, g.header.site.name.as_deref());
    buf.extend_from_slice(&g.header.date.year.to_le_bytes());
    buf.push(g.header.date.month.unwrap_or(0));
    buf.push(g.header.date.day.unwrap_or(0));
    hash_fact_u32(buf, g.header.white_elo);
    hash_fact_u32(buf, g.header.black_elo);
    hash_fact_score(buf, g.header.result);
    hash_opt_str(buf, g.header.eco.as_deref());
    hash_opt_str(buf, g.header.round.as_deref());
    buf.extend_from_slice(&(g.header.tags.len() as u64).to_le_bytes());
    for (k, v) in &g.header.tags {
        hash_str(buf, k);
        hash_str(buf, v);
    }
    match &g.start {
        Start::Standard => buf.push(0),
        Start::Fen { fen, chess960 } => {
            buf.push(1);
            buf.push(u8::from(*chess960));
            hash_str(buf, fen);
        }
        Start::Board96(b) => {
            buf.push(2);
            buf.extend_from_slice(&(b.len() as u64).to_le_bytes());
            buf.extend_from_slice(b);
        }
    }
    hash_line(buf, &g.line);
}

fn hash_record_attrs(buf: &mut Vec<u8>, attrs: &chessdb::record::records::RecordAttributes) {
    let kind_byte = match attrs.kind {
        RecordKind::Game => 1,
        RecordKind::Analysis => 2,
        _ => 255,
    };
    buf.push(kind_byte);
    hash_opt_str(buf, attrs.annotator.as_deref());
    hash_opt_str(buf, attrs.source.as_deref());
    buf.push(u8::from(attrs.chess960));
    let dbg = format!(
        "{:?}|{:?}|{:?}|{:?}|{:?}|{:?}|{:?}|{:?}",
        attrs.names,
        attrs.author,
        attrs.eco,
        attrs.round,
        attrs.subround,
        attrs.time_controls,
        attrs.provenance,
        attrs.additional
    );
    hash_str(buf, &dbg);
}

/// Full deterministic SHA-256 fingerprint of an idempotent mutation request.
/// Captures `expected` snapshot and the complete logical payload of every mutation so
/// distinct payloads under the same `MutationKey` always conflict.
pub fn mutations_fingerprint_sha256(expected: Snapshot, mutations: &[Mutation]) -> [u8; 32] {
    let mut buf = Vec::with_capacity(512);
    buf.extend_from_slice(b"pgnvault-req-v1");
    buf.extend_from_slice(&expected.source);
    buf.extend_from_slice(&expected.generation.to_le_bytes());
    buf.extend_from_slice(&(mutations.len() as u64).to_le_bytes());
    for m in mutations {
        match m {
            Mutation::Insert(g) => {
                buf.push(1);
                hash_game(&mut buf, g);
            }
            Mutation::Replace(g) => {
                buf.push(2);
                hash_game(&mut buf, g);
            }
            Mutation::InsertRecord(r) => {
                buf.push(3);
                hash_game(&mut buf, &r.game);
                hash_record_attrs(&mut buf, &r.attributes);
            }
            Mutation::ReplaceRecord(r) => {
                buf.push(4);
                hash_game(&mut buf, &r.game);
                hash_record_attrs(&mut buf, &r.attributes);
            }
            Mutation::Delete(gid) => {
                buf.push(5);
                buf.extend_from_slice(&gid.0.to_le_bytes());
            }
            _ => {
                buf.push(255);
            }
        }
    }
    sha256_bytes(&buf)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct PersistedReceipt {
    pub key: MutationKey,
    pub request_sha256: [u8; 32],
    pub receipt: CommitReceipt,
}

#[derive(Clone, Debug)]
pub(crate) struct ManifestV1 {
    pub version: u32,
    pub source_sha256: [u8; 32],
    pub source_fingerprint: [u8; 16],
    pub generation: u64,
    pub active_pgn: String,
    pub active_pgn_sha256: [u8; 32],
    pub next_game_id: u64,
    pub orig_record_count: usize,
    pub active_ids: Vec<u64>,
    pub mutated_ids: Vec<u64>,
    pub receipts: Vec<PersistedReceipt>,
}

impl ManifestV1 {
    pub fn serialize(&self) -> String {
        let mut body = String::with_capacity(512);
        body.push_str(&format!("version={}\n", self.version));
        body.push_str(&format!(
            "source_sha256={}\n",
            hex_encode(&self.source_sha256)
        ));
        body.push_str(&format!(
            "source_fingerprint={}\n",
            hex_encode(&self.source_fingerprint)
        ));
        body.push_str(&format!("generation={}\n", self.generation));
        body.push_str(&format!("active_pgn={}\n", self.active_pgn));
        body.push_str(&format!(
            "active_pgn_sha256={}\n",
            hex_encode(&self.active_pgn_sha256)
        ));
        body.push_str(&format!("next_game_id={}\n", self.next_game_id));
        body.push_str(&format!("orig_record_count={}\n", self.orig_record_count));

        let active_csv: Vec<String> = self.active_ids.iter().map(u64::to_string).collect();
        body.push_str(&format!("active_ids={}\n", active_csv.join(",")));

        let mut mut_sorted = self.mutated_ids.clone();
        mut_sorted.sort_unstable();
        mut_sorted.dedup();
        let mut_csv: Vec<String> = mut_sorted.iter().map(u64::to_string).collect();
        body.push_str(&format!("mutated_ids={}\n", mut_csv.join(",")));

        for r in &self.receipts {
            let ins_csv: Vec<String> = r.receipt.inserted.iter().map(|g| g.0.to_string()).collect();
            body.push_str(&format!(
                "receipt={}|{}|{}|{}|{}\n",
                hex_encode(&r.key.0),
                hex_encode(&r.request_sha256),
                hex_encode(&r.receipt.snapshot.source),
                r.receipt.snapshot.generation,
                ins_csv.join(","),
            ));
        }

        let checksum = sha256_hex(body.as_bytes());
        body.push_str(&format!("manifest_sha256={checksum}\n"));
        body
    }

    pub fn parse(text: &str) -> Result<Self, Error> {
        let mut body_lines = Vec::new();
        let mut expected_checksum: Option<String> = None;

        for line in text.lines() {
            if let Some(rest) = line.strip_prefix("manifest_sha256=") {
                expected_checksum = Some(rest.trim().to_string());
            } else {
                body_lines.push(line);
            }
        }
        let expected_checksum = expected_checksum
            .ok_or_else(|| Error::Corrupt("manifest.v1 missing manifest_sha256 checksum".into()))?;
        let mut canonical_body = body_lines.join("\n");
        if !canonical_body.is_empty() {
            canonical_body.push('\n');
        }
        let actual_checksum = sha256_hex(canonical_body.as_bytes());
        if actual_checksum != expected_checksum {
            return Err(Error::Corrupt(format!(
                "manifest.v1 checksum mismatch: expected {expected_checksum}, got {actual_checksum}"
            )));
        }

        let mut kv: HashMap<&str, &str> = HashMap::new();
        let mut receipts = Vec::new();
        for line in &body_lines {
            if let Some(rest) = line.strip_prefix("receipt=") {
                let parts: Vec<&str> = rest.split('|').collect();
                if parts.len() != 5 {
                    return Err(Error::Corrupt(
                        "malformed receipt line in manifest.v1".into(),
                    ));
                }
                let key_vec = hex_decode(parts[0])?;
                let req_vec = hex_decode(parts[1])?;
                let src_vec = hex_decode(parts[2])?;
                let key: [u8; 16] = key_vec
                    .try_into()
                    .map_err(|_| Error::Corrupt("invalid receipt key length".into()))?;
                let request_sha256: [u8; 32] = req_vec
                    .try_into()
                    .map_err(|_| Error::Corrupt("invalid receipt request_sha256 length".into()))?;
                let snap_src: [u8; 16] = src_vec
                    .try_into()
                    .map_err(|_| Error::Corrupt("invalid receipt snapshot source length".into()))?;
                let snap_gen: u64 = parts[3]
                    .parse()
                    .map_err(|_| Error::Corrupt("invalid receipt generation".into()))?;
                let inserted: Vec<GameId> = if parts[4].is_empty() {
                    Vec::new()
                } else {
                    parts[4]
                        .split(',')
                        .map(|s| {
                            s.parse::<u64>()
                                .map(GameId)
                                .map_err(|_| Error::Corrupt("invalid receipt GameId".into()))
                        })
                        .collect::<Result<Vec<_>, _>>()?
                };
                receipts.push(PersistedReceipt {
                    key: MutationKey(key),
                    request_sha256,
                    receipt: CommitReceipt {
                        snapshot: Snapshot {
                            source: snap_src,
                            generation: snap_gen,
                        },
                        inserted,
                    },
                });
            } else if let Some((k, v)) = line.split_once('=') {
                kv.insert(k, v);
            }
        }

        let get_req = |k: &str| -> Result<&str, Error> {
            kv.get(k)
                .copied()
                .ok_or_else(|| Error::Corrupt(format!("manifest.v1 missing key `{k}`")))
        };

        let version: u32 = get_req("version")?
            .parse()
            .map_err(|_| Error::Corrupt("invalid manifest version".into()))?;
        if version != MANIFEST_FORMAT_VERSION {
            return Err(Error::Corrupt(format!(
                "unsupported manifest version {version}"
            )));
        }
        let source_sha256: [u8; 32] = hex_decode(get_req("source_sha256")?)?
            .try_into()
            .map_err(|_| Error::Corrupt("invalid source_sha256 length".into()))?;
        let source_fingerprint: [u8; 16] =
            hex_decode(get_req("source_fingerprint")?)?
                .try_into()
                .map_err(|_| Error::Corrupt("invalid source_fingerprint length".into()))?;
        let generation: u64 = get_req("generation")?
            .parse()
            .map_err(|_| Error::Corrupt("invalid generation".into()))?;
        let active_pgn = get_req("active_pgn")?.to_string();
        if active_pgn.contains('/') || active_pgn.contains('\\') || active_pgn.contains("..") {
            return Err(Error::Corrupt("unsafe active_pgn path in manifest".into()));
        }
        let active_pgn_sha256: [u8; 32] = hex_decode(get_req("active_pgn_sha256")?)?
            .try_into()
            .map_err(|_| Error::Corrupt("invalid active_pgn_sha256 length".into()))?;
        let next_game_id: u64 = get_req("next_game_id")?
            .parse()
            .map_err(|_| Error::Corrupt("invalid next_game_id".into()))?;
        let orig_record_count: usize = get_req("orig_record_count")?
            .parse()
            .map_err(|_| Error::Corrupt("invalid orig_record_count".into()))?;

        let parse_id_list = |s: &str| -> Result<Vec<u64>, Error> {
            if s.is_empty() {
                return Ok(Vec::new());
            }
            s.split(',')
                .map(|p| {
                    p.parse::<u64>()
                        .map_err(|_| Error::Corrupt("invalid u64 in manifest id list".into()))
                })
                .collect()
        };

        let active_ids = parse_id_list(get_req("active_ids")?)?;
        let mutated_ids = parse_id_list(get_req("mutated_ids")?)?;

        Ok(Self {
            version,
            source_sha256,
            source_fingerprint,
            generation,
            active_pgn,
            active_pgn_sha256,
            next_game_id,
            orig_record_count,
            active_ids,
            mutated_ids,
            receipts,
        })
    }
}

/// File-backed workspace handle attached to a durable [`crate::PgnDatabase`].
pub(crate) struct FileStorage {
    pub source_path: PathBuf,
    pub workspace_dir: PathBuf,
    pub source_sha256: [u8; 32],
    pub config: WorkspaceConfig,
    pub fault_hook: std::sync::RwLock<Option<CommitFaultCallback>>,
}

impl std::fmt::Debug for FileStorage {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("FileStorage")
            .field("source_path", &self.source_path)
            .field("workspace_dir", &self.workspace_dir)
            .field("config", &self.config)
            .finish()
    }
}

pub(crate) struct WriteLockGuard {
    file: File,
}

impl Drop for WriteLockGuard {
    fn drop(&mut self) {
        let _ = self.file.unlock();
    }
}

pub(crate) struct ReadLockGuard {
    file: File,
}

impl Drop for ReadLockGuard {
    fn drop(&mut self) {
        let _ = self.file.unlock();
    }
}

pub fn default_workspace_dir(source_path: &Path) -> PathBuf {
    let mut os = source_path.as_os_str().to_os_string();
    os.push(".pgnvault");
    PathBuf::from(os)
}

fn sync_dir(dir: &Path) -> Result<(), Error> {
    #[cfg(unix)]
    {
        let d = File::open(dir).map_err(|e| Error::Io(format!("open dir for sync: {e}")))?;
        d.sync_all()
            .map_err(|e| Error::Io(format!("sync workspace dir: {e}")))?;
    }
    #[cfg(not(unix))]
    {
        let _ = dir;
    }
    Ok(())
}

fn backup_path_for(dst_path: &Path) -> PathBuf {
    let mut bak_os = dst_path.as_os_str().to_os_string();
    bak_os.push(".bak");
    PathBuf::from(bak_os)
}

/// Replace `dst_path` with `tmp_path` while NEVER discarding a sole surviving `<dst>.bak`.
///
/// Safety invariant:
/// - If `dst_path` exists, we only remove a stale `<dst>.bak` *before* moving `dst_path -> bak`
///   (while `dst_path` itself is still intact on disk).
/// - If `dst_path` is absent (for example, retrying after an interruption left only `manifest.v1.bak`),
///   `<dst>.bak` is NEVER deleted before `tmp_path -> dst_path` succeeds.
/// - On replacement failure, we attempt best-effort rollback `bak -> dst_path` and never delete `bak`,
///   so the last acknowledged manifest remains readable via either `dst_path` or `<dst>.bak`.
#[cfg(windows)]
fn remove_file_clearing_readonly(path: &Path) -> std::io::Result<()> {
    match fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied => {
            if let Ok(meta) = fs::metadata(path) {
                let mut perms = meta.permissions();
                if perms.readonly() {
                    #[allow(clippy::permissions_set_readonly_false)]
                    perms.set_readonly(false);
                    let _ = fs::set_permissions(path, perms);
                    return fs::remove_file(path);
                }
            }
            Err(e)
        }
        Err(e) => Err(e),
    }
}

#[cfg(not(windows))]
fn remove_file_clearing_readonly(path: &Path) -> std::io::Result<()> {
    fs::remove_file(path)
}

fn replace_via_backup<F>(tmp_path: &Path, dst_path: &Path, check_fault: F) -> Result<(), Error>
where
    F: Fn(CommitFaultPoint) -> Result<(), Error>,
{
    let bak = backup_path_for(dst_path);

    if dst_path.exists() {
        if bak.exists() {
            remove_file_clearing_readonly(&bak)
                .map_err(|e| Error::Io(format!("remove stale backup `{}`: {e}", bak.display())))?;
        }
        fs::rename(dst_path, &bak)
            .map_err(|e| Error::Io(format!("backup existing `{}`: {e}", dst_path.display())))?;
    }

    check_fault(CommitFaultPoint::AfterManifestBackupBeforePublish)?;

    if let Err(err) = check_fault(CommitFaultPoint::DuringManifestReplaceFailure) {
        if !dst_path.exists() && bak.exists() {
            let _ = fs::rename(&bak, dst_path);
        }
        return Err(err);
    }

    if let Err(e) = fs::rename(tmp_path, dst_path) {
        if !dst_path.exists() && bak.exists() {
            let _ = fs::rename(&bak, dst_path);
        }
        return Err(Error::Io(format!(
            "replace `{}` failed: {e}",
            dst_path.display()
        )));
    }

    if bak.exists() {
        let _ = remove_file_clearing_readonly(&bak);
    }
    Ok(())
}

fn replace_file(tmp_path: &Path, dst_path: &Path) -> Result<(), Error> {
    match fs::rename(tmp_path, dst_path) {
        Ok(()) => Ok(()),
        #[cfg(windows)]
        Err(_) => replace_via_backup(tmp_path, dst_path, |_| Ok(())),
        #[cfg(not(windows))]
        Err(e) => Err(Error::Io(format!(
            "rename `{}` failed: {e}",
            dst_path.display()
        ))),
    }
}

impl FileStorage {
    pub fn manifest_path(&self) -> PathBuf {
        self.workspace_dir.join("manifest.v1")
    }

    pub fn manifest_backup_path(&self) -> PathBuf {
        self.workspace_dir.join("manifest.v1.bak")
    }

    pub fn lock_path(&self) -> PathBuf {
        self.workspace_dir.join("write.lock")
    }

    pub fn ensure_workspace(&self) -> Result<(), Error> {
        fs::create_dir_all(&self.workspace_dir)
            .map_err(|e| Error::Io(format!("create workspace dir: {e}")))
    }

    pub fn acquire_write_lock(&self) -> Result<WriteLockGuard, Error> {
        self.ensure_workspace()?;
        let file = OpenOptions::new()
            .create(true)
            .read(true)
            .write(true)
            .truncate(false)
            .open(self.lock_path())
            .map_err(|e| Error::Io(format!("open write.lock: {e}")))?;
        file.lock()
            .map_err(|e| Error::Io(format!("lock write.lock: {e}")))?;
        Ok(WriteLockGuard { file })
    }

    /// Acquire a shared OS lock on `write.lock` when the workspace directory already exists,
    /// ensuring opens never race with an in-flight writer publishing or sweeping generations.
    pub fn acquire_read_lock_if_workspace_exists(&self) -> Result<Option<ReadLockGuard>, Error> {
        if !self.workspace_dir.exists() {
            return Ok(None);
        }
        let lp = self.lock_path();
        let file = match OpenOptions::new()
            .create(true)
            .read(true)
            .write(true)
            .truncate(false)
            .open(&lp)
        {
            Ok(f) => f,
            Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied => {
                if !lp.exists() {
                    return Ok(None);
                }
                OpenOptions::new()
                    .read(true)
                    .open(&lp)
                    .map_err(|err| Error::Io(format!("open read-only write.lock: {err}")))?
            }
            Err(e) => return Err(Error::Io(format!("open write.lock for read: {e}"))),
        };
        file.lock_shared()
            .map_err(|e| Error::Io(format!("shared lock write.lock: {e}")))?;
        Ok(Some(ReadLockGuard { file }))
    }

    /// Sweep orphan temporary files and superseded generations strictly while holding
    /// the exclusive [`WriteLockGuard`]. Never called during read/open paths.
    pub fn sweep_orphans(&self, _lock: &WriteLockGuard, keep_active_pgn: Option<&str>) {
        let Ok(entries) = fs::read_dir(&self.workspace_dir) else {
            return;
        };
        let has_primary_manifest = self.manifest_path().exists();
        for entry in entries.flatten() {
            let name = entry.file_name();
            let s = name.to_string_lossy();
            let is_tmp = s.contains(".tmp.");
            let is_stale_gen = s.starts_with("gen-")
                && (s.ends_with(".pgn") || s.ends_with(".pgn.bak"))
                && keep_active_pgn.is_none_or(|k| k != s.as_ref());
            let is_stale_bak = has_primary_manifest && s == "manifest.v1.bak";
            if is_tmp || is_stale_gen || is_stale_bak {
                let _ = remove_file_clearing_readonly(&entry.path());
            }
        }
    }

    /// Load and cryptographically verify the active manifest and its PGN generation.
    ///
    /// - Never deletes files (safe under both shared read lock and exclusive write lock).
    /// - If `manifest.v1` is absent but `manifest.v1.bak` exists (Windows replace crash window),
    ///   recovers from `manifest.v1.bak` and fails closed with `Error::Corrupt` if `.bak` is
    ///   corrupted rather than silently reverting to generation 1.
    pub fn load_manifest_if_present(&self) -> Result<Option<(ManifestV1, Vec<u8>)>, Error> {
        let mp = self.manifest_path();
        let bp = self.manifest_backup_path();
        let chosen = if mp.exists() {
            mp
        } else if bp.exists() {
            bp
        } else {
            return Ok(None);
        };
        let bytes =
            fs::read(&chosen).map_err(|e| Error::Io(format!("read {}: {e}", chosen.display())))?;
        let text = std::str::from_utf8(&bytes).map_err(|e| {
            Error::Corrupt(format!("{} contains invalid UTF-8: {e}", chosen.display()))
        })?;
        let manifest = ManifestV1::parse(text)?;
        if manifest.source_sha256 != self.source_sha256 {
            return Err(Error::Corrupt(
                "original PGN file digest no longer matches manifest source_sha256".into(),
            ));
        }
        let active_path = self.workspace_dir.join(&manifest.active_pgn);
        let active_bytes = fs::read(&active_path).map_err(|e| {
            Error::Corrupt(format!(
                "missing or unreadable active PGN `{}`: {e}",
                manifest.active_pgn
            ))
        })?;
        let actual_active_sha = sha256_bytes(&active_bytes);
        if actual_active_sha != manifest.active_pgn_sha256 {
            return Err(Error::Corrupt(format!(
                "active PGN `{}` SHA-256 mismatch",
                manifest.active_pgn
            )));
        }
        Ok(Some((manifest, active_bytes)))
    }

    fn has_fault_hook(&self) -> bool {
        self.fault_hook.read().is_ok_and(|guard| guard.is_some())
    }

    fn check_fault(&self, point: CommitFaultPoint) -> Result<(), Error> {
        if let Ok(guard) = self.fault_hook.read()
            && let Some(hook) = guard.as_ref()
        {
            hook(point)?;
        }
        Ok(())
    }

    fn publish_manifest(&self, tmp_path: &Path, dst_path: &Path) -> Result<(), Error> {
        if self.has_fault_hook() {
            return replace_via_backup(tmp_path, dst_path, |pt| self.check_fault(pt));
        }
        match fs::rename(tmp_path, dst_path) {
            Ok(()) => Ok(()),
            #[cfg(windows)]
            Err(_) => replace_via_backup(tmp_path, dst_path, |pt| self.check_fault(pt)),
            #[cfg(not(windows))]
            Err(e) => Err(Error::Io(format!("publish manifest rename failed: {e}"))),
        }
    }

    pub fn set_fault_hook(&self, hook: Option<CommitFaultCallback>) {
        if let Ok(mut guard) = self.fault_hook.write() {
            *guard = hook;
        }
    }

    /// Execute the durable two-phase commit boundary under an already-held [`WriteLockGuard`].
    pub fn persist_generation(
        &self,
        _lock: &WriteLockGuard,
        pgn_bytes: &[u8],
        manifest: &ManifestV1,
    ) -> Result<(), Error> {
        self.ensure_workspace()?;
        let pid = std::process::id();
        let nonce = TMP_NONCE.fetch_add(1, Ordering::Relaxed);

        let pgn_dst = self.workspace_dir.join(&manifest.active_pgn);
        let pgn_tmp = self
            .workspace_dir
            .join(format!("{}.tmp.{pid}.{nonce}", manifest.active_pgn));

        self.check_fault(CommitFaultPoint::BeforePgnTempWrite)?;

        {
            let mut f =
                File::create(&pgn_tmp).map_err(|e| Error::Io(format!("create temp PGN: {e}")))?;
            if !pgn_bytes.is_empty() {
                let half = pgn_bytes.len() / 2;
                f.write_all(&pgn_bytes[..half])
                    .map_err(|e| Error::Io(format!("write temp PGN head: {e}")))?;
                if let Err(err) = self.check_fault(CommitFaultPoint::DuringPgnTempWriteDiskFull) {
                    drop(f);
                    let _ = fs::remove_file(&pgn_tmp);
                    return Err(err);
                }
                f.write_all(&pgn_bytes[half..])
                    .map_err(|e| Error::Io(format!("write temp PGN tail: {e}")))?;
            } else if let Err(err) = self.check_fault(CommitFaultPoint::DuringPgnTempWriteDiskFull)
            {
                drop(f);
                let _ = fs::remove_file(&pgn_tmp);
                return Err(err);
            }
            f.flush()
                .map_err(|e| Error::Io(format!("flush temp PGN: {e}")))?;
            if let Err(err) = self.check_fault(CommitFaultPoint::AfterPgnTempWriteBeforeRename) {
                drop(f);
                // Intentionally leave temp file behind to simulate hard crash before cleanup
                return Err(err);
            }
            f.sync_all()
                .map_err(|e| Error::Io(format!("fsync temp PGN: {e}")))?;
        }

        replace_file(&pgn_tmp, &pgn_dst)?;
        sync_dir(&self.workspace_dir)?;

        self.check_fault(CommitFaultPoint::AfterPgnRenameBeforeManifestWrite)?;

        let manifest_text = manifest.serialize();
        let manifest_tmp = self
            .workspace_dir
            .join(format!("manifest.v1.tmp.{pid}.{nonce}"));
        {
            let mut f = File::create(&manifest_tmp)
                .map_err(|e| Error::Io(format!("create temp manifest: {e}")))?;
            f.write_all(manifest_text.as_bytes())
                .map_err(|e| Error::Io(format!("write temp manifest: {e}")))?;
            f.flush()
                .map_err(|e| Error::Io(format!("flush temp manifest: {e}")))?;
            f.sync_all()
                .map_err(|e| Error::Io(format!("fsync temp manifest: {e}")))?;
        }

        self.check_fault(CommitFaultPoint::AfterManifestTempWriteBeforePublish)?;

        // === COMMIT BOUNDARY ===
        self.publish_manifest(&manifest_tmp, &self.manifest_path())?;
        sync_dir(&self.workspace_dir)?;

        // Best-effort cleanup of superseded gen-*.pgn files
        self.sweep_orphans(_lock, Some(&manifest.active_pgn));

        // Post-commit hook (for testing post-commit cancellation/faults)
        let _ = self.check_fault(CommitFaultPoint::AfterManifestPublish);
        Ok(())
    }

    pub fn build_receipt_map(
        receipts: &[PersistedReceipt],
    ) -> HashMap<MutationKey, PersistedReceipt> {
        receipts.iter().cloned().map(|r| (r.key, r)).collect()
    }

    pub fn retain_receipts(receipts: &mut Vec<PersistedReceipt>, limit: usize) {
        if limit == 0 {
            receipts.clear();
            return;
        }
        if receipts.len() > limit {
            let excess = receipts.len() - limit;
            receipts.drain(0..excess);
        }
    }

    pub fn mutated_set(ids: &[u64]) -> HashSet<u64> {
        ids.iter().copied().collect()
    }
}
