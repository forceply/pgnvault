//! Machine-checkable normative freeze constants (Errata C2, C3, C4 & REQ-GC-01).

use pgnvault_core::{ParseMode, SuffixPolicy};

/// UTF-8 Byte Order Mark bytes owned by `leading_gap` only at decoded offset 0 (`C4(a)`).
pub const UTF8_BOM: [u8; 3] = [0xEF, 0xBB, 0xBF];

/// Erratum C3 pinned-knight disambiguation FEN (`Bb5` pins `Nd3` to `Kf1`).
pub const G06_PINNED_KNIGHT_FEN: &str = "4k3/8/8/1b6/8/3N4/2N5/5K2 w - - 0 1";

/// Unpinned control FEN for `G06` where `Nb4` and `Ne1` ARE ambiguous (`Nc2` and `Nd3` both legal).
pub const G06_AMBIGUOUS_KNIGHT_FEN: &str = "4k3/8/8/8/8/3N4/2N5/5K2 w - - 0 1";

/// Horizontal-pin EP FEN: `Ka5`, `Pe5`, `pd5`, `rh5` — `exd6` exposes `Ka5` to `rh5` (`legal_en_passant() == None`).
pub const G06_PINNED_EP_FEN: &str = "4k3/8/8/K2pP2r/8/8/8/8 w - d6 0 1";

/// Legal EP FEN: `exd6` is legal (`legal_en_passant() == Some(d6)`).
pub const G06_LEGAL_EP_FEN: &str = "4k3/8/8/3pP3/8/8/8/4K3 w - d6 0 1";

/// Underpromotion FEN: White pawn on `b7` promotes to N/B/R/Q (with `b8=Q+` check on `Ke8`).
pub const G06_UNDERPROMO_FEN: &str = "4k3/1P6/8/8/8/8/8/4K3 w - - 0 1";

/// Expected Edwards 1994 symbolic NAG pairs owned by `pgnvault-core` (`Erratum C2`).
pub const EXPECTED_SYMBOLIC_NAGS: [(&str, u8); 6] = [
    ("!", 1),
    ("?", 2),
    ("!!", 3),
    ("??", 4),
    ("!?", 5),
    ("?!", 6),
];

/// Relaxed/non-standard SAN strings that strict `pgnvault-core::san` MUST reject as `SanError::Malformed` (`REQ-GC-01`).
pub const STRICT_SAN_REJECT_MALFORMED: [&str; 10] = [
    "", "0-0", "0-0-0", "OO", "OOO", "Pe4", "e8Q", "Nxf3X", "--", "Z0",
];

/// Verified notice SHA-256 digests from `SYNTHESIS-DOSSIER.md` (`AMEND-DEPS-001`).
pub const ULTRACHESS_MIT_SHA256: &str =
    "7aedfdade81c50cfbcefc1a08dd3e8c218d791d05871d13fa0c18b3e695f8a8f";

/// Frozen default policies verified across `pgnvault-testkit`.
pub const DEFAULT_PARSE_MODE: ParseMode = ParseMode::Strict;
pub const DEFAULT_SUFFIX_POLICY: SuffixPolicy = SuffixPolicy::ValidatePresent;

/// Helper: validates the `N01` contiguous lossless partition invariant on any set of spans.
pub fn assert_contiguous_partition(
    total_bytes: u64,
    records: &[pgnvault_core::scan::RecordSpan],
    trailing_gap: pgnvault_core::ByteSpan,
) {
    let mut cursor = 0u64;
    for (idx, rec) in records.iter().enumerate() {
        assert_eq!(rec.id.0, idx as u64, "record IDs must be dense 0-based");
        assert_eq!(
            rec.preceding_gap.start, cursor,
            "preceding_gap for record {idx} must start at cursor {cursor}"
        );
        assert!(
            rec.preceding_gap.start <= rec.preceding_gap.end,
            "preceding_gap inverted"
        );
        cursor = rec.preceding_gap.end;
        assert_eq!(
            rec.trimmed_range.start, cursor,
            "trimmed_range for record {idx} must abut preceding_gap"
        );
        assert!(
            rec.trimmed_range.start < rec.trimmed_range.end,
            "trimmed_range for record {idx} must be non-empty"
        );
        cursor = rec.trimmed_range.end;
    }
    assert_eq!(
        trailing_gap.start, cursor,
        "trailing_gap must abut last record"
    );
    assert_eq!(trailing_gap.end, total_bytes, "trailing_gap must reach EOF");
}
