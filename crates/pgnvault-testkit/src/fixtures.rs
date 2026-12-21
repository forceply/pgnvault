//! Independently authored golden corpus (`C01`–`C08` seed + `G01`–`G12` expanded).
//!
//! Authored strictly from Edwards 1994 PGN specification (§3–10, §16, §18),
//! FIDE standard & Chess960 rules, `PGNVAULT-CLEANROOM-1.0.0`, and Errata C2/C3/C4.
//! Zero upstream or competitor test files copied.

use gigachess::{Board, Color, Role, Variant};
use pgnvault_core::lex::{CommentStyle, LexEvent};
use pgnvault_core::policy::{
    AttachmentPoint, ByteSpan, CoverageLevel, DiagnosticKind, GameTermination, RecordId,
    RecordStatus, SuffixPolicy,
};
use pgnvault_core::scan::{PartitionSummary, RecordSpan};
use pgnvault_core::{SanError, StatsCounters};

use crate::expect::{
    SequenceExpectation, assert_illegal_move, board_from_fen, canonical_board96, castling_move,
    legal_move, replay_moves,
};
use crate::freezes::{
    G06_AMBIGUOUS_KNIGHT_FEN, G06_LEGAL_EP_FEN, G06_PINNED_EP_FEN, G06_PINNED_KNIGHT_FEN,
    G06_UNDERPROMO_FEN, UTF8_BOM,
};

// ============================================================================
// Seed Fixtures C01–C08 (verbatim from PGNVAULT-CLEANROOM-1.0.0 CORRECTNESS.md)
// ============================================================================

pub const C01_INPUT: &[u8] = concat!(
    "[Event \"Boundary 1-0\"]\n",
    "[Site \"A\"]\n",
    "\n",
    "1. h3 {text 0-1} h6 *\n",
    "\n",
    "[Event \"Second\"]\n",
    "[Site \"B\"]\n",
    "\n",
    "1. a3 a6 1/2-1/2",
)
.as_bytes();

pub const C02_INPUT: &[u8] = concat!(
    "[Event \"A \\\"quote\\\"\"]\n",
    "[Event \"Duplicate\"]\n",
    "\n",
    "1. b3!? {  text  } b6 $4 *",
)
.as_bytes();

pub const C03_INPUT: &[u8] = b"1. d4 (1. Nf3 d5 {branch}) d5 2. e3 *";

pub const C04_INPUT: &[u8] = concat!(
    "[Event \"Escape\"]\n",
    "\n",
    "1. h3\n",
    "% text 1-0\n",
    "h6 ; ignored as SAN\n",
    "*",
)
.as_bytes();

pub const C05_INCOMPLETE_INPUT: &[u8] =
    concat!("[Event \"Incomplete\"]\n", "\n", "1. e4 {unfinished").as_bytes();

pub const C05_COMPLETE_STAR_INPUT: &[u8] =
    concat!("[Event \"StarComplete\"]\n", "\n", "1. e4 *").as_bytes();

pub const C06_INPUT: &[u8] = b"1. Nf3 d5 2. g3 *";

/// Build exact partition for `C01` under frozen `N01` gap ownership.
pub fn c01_expected_partition() -> PartitionSummary {
    let r0_end = "[Event \"Boundary 1-0\"]\n[Site \"A\"]\n\n1. h3 {text 0-1} h6 *".len() as u64;
    let r1_start = r0_end + 2; // "\n\n" inter-record gap
    let total = C01_INPUT.len() as u64;
    PartitionSummary {
        total_bytes: total,
        records: vec![
            RecordSpan {
                id: RecordId(0),
                preceding_gap: ByteSpan::new(0, 0),
                trimmed_range: ByteSpan::new(0, r0_end),
                status: RecordStatus::Terminated(GameTermination::Star),
                coverage: CoverageLevel::StructuralOnly,
            },
            RecordSpan {
                id: RecordId(1),
                preceding_gap: ByteSpan::new(r0_end, r1_start),
                trimmed_range: ByteSpan::new(r1_start, total),
                status: RecordStatus::Terminated(GameTermination::Draw),
                coverage: CoverageLevel::StructuralOnly,
            },
        ],
        trailing_gap: ByteSpan::new(total, total),
        scan_report: pgnvault_core::policy::CoverageReport {
            consumed_bytes: total,
            committed_records: 2,
            decoder_verified: true,
            ..Default::default()
        },
    }
}

pub fn c01_expected_counters() -> StatsCounters {
    StatsCounters {
        records: 2,
        tags: 4,
        san: 4,
        nags: 0,
        comments: 1,
        variations: 0,
        results: 2,
    }
}

pub fn c01_expected_semantics() -> (SequenceExpectation, SequenceExpectation) {
    let start = Board::startpos();
    let g0 = replay_moves(&start, &[("h2", "h3", None), ("h7", "h6", None)]);
    let g1 = replay_moves(&start, &[("a2", "a3", None), ("a7", "a6", None)]);
    (g0, g1)
}

pub fn c02_expected_counters() -> StatsCounters {
    StatsCounters {
        records: 1,
        tags: 2,
        san: 2,
        nags: 2,
        comments: 1,
        variations: 0,
        results: 1,
    }
}

/// Frozen `C02` normalized lexical projection (`N04`, Erratum C2 & C4(c)).
pub fn c02_expected_normalized_events() -> Vec<LexEvent> {
    let tag0_end = "[Event \"A \\\"quote\\\"\"]".len() as u64;
    let tag1_start = tag0_end + 1;
    let tag1_end = tag1_start + "[Event \"Duplicate\"]".len() as u64;
    let b3_start = tag1_end + 2 + "1. ".len() as u64;
    let b3_end = b3_start + 2;
    let sym_end = b3_end + 2;
    let comm_start = sym_end + 1;
    let comm_end = comm_start + "{  text  }".len() as u64;
    let b6_start = comm_end + 1;
    let b6_end = b6_start + 2;
    let nag4_start = b6_end + 1;
    let nag4_end = nag4_start + 2;
    let res_start = nag4_end + 1;
    let res_end = res_start + 1;

    vec![
        LexEvent::Tag {
            name: "Event".into(),
            value: "A \"quote\"".into(),
            span: ByteSpan::new(0, tag0_end),
        },
        LexEvent::Tag {
            name: "Event".into(),
            value: "Duplicate".into(),
            span: ByteSpan::new(tag1_start, tag1_end),
        },
        LexEvent::San {
            text: "b3".into(),
            span: ByteSpan::new(b3_start, b3_end),
        },
        LexEvent::Nag {
            code: 5,
            raw: "!?".into(),
            span: ByteSpan::new(b3_end, sym_end),
        },
        LexEvent::Comment {
            style: CommentStyle::Brace,
            text: "  text  ".into(), // PreserveInner
            span: ByteSpan::new(comm_start, comm_end),
        },
        LexEvent::San {
            text: "b6".into(),
            span: ByteSpan::new(b6_start, b6_end),
        },
        LexEvent::Nag {
            code: 4,
            raw: "$4".into(),
            span: ByteSpan::new(nag4_start, nag4_end),
        },
        LexEvent::Result {
            marker: GameTermination::Star,
            span: ByteSpan::new(res_start, res_end),
        },
    ]
}

/// Frozen `C03` mainline + branch semantic expectation (`N06`).
pub struct C03Expectation {
    pub counters: StatsCounters,
    pub mainline: SequenceExpectation,
    pub variation: SequenceExpectation,
    pub branch_comment_attachment: AttachmentPoint,
}

pub fn c03_expected() -> C03Expectation {
    let start = Board::startpos();
    let mainline = replay_moves(
        &start,
        &[("d2", "d4", None), ("d7", "d5", None), ("e2", "e3", None)],
    );
    // RAV forks from pre-parent-move state (startpos, before `1. d4`)
    let variation = replay_moves(&start, &[("g1", "f3", None), ("d7", "d5", None)]);
    assert_eq!(
        mainline.final_fen,
        "rnbqkbnr/ppp1pppp/8/3p4/3P4/4P3/PPP2PPP/RNBQKBNR b KQkq - 0 2"
    );
    C03Expectation {
        counters: StatsCounters {
            records: 1,
            tags: 0,
            san: 5, // d4, Nf3, d5 (branch), d5 (main), e3
            nags: 0,
            comments: 1,
            variations: 1,
            results: 1,
        },
        mainline,
        variation,
        branch_comment_attachment: AttachmentPoint::AfterMove {
            ply: 2,
            branch_id: 1,
        },
    }
}

pub fn c04_expected_counters() -> StatsCounters {
    StatsCounters {
        records: 1,
        tags: 1,
        san: 2,
        nags: 0,
        comments: 1,
        variations: 0,
        results: 1,
    }
}

pub fn c06_expected() -> SequenceExpectation {
    let exp = replay_moves(
        &Board::startpos(),
        &[("g1", "f3", None), ("d7", "d5", None), ("g2", "g3", None)],
    );
    assert_eq!(
        exp.final_fen,
        "rnbqkbnr/ppp1pppp/8/3p4/8/5NP1/PPPPPP1P/RNBQKB1R b KQkq - 0 2"
    );
    exp
}

// ============================================================================
// Expanded Independently Authored Golden Corpus (G01–G12)
// ============================================================================

/// G01 (extends C01): Offset-0 BOM + pre-record `%` + result-like tag/comment + CRLF gap + tagless game.
pub fn g01_input_bytes() -> Vec<u8> {
    let mut v = Vec::new();
    v.extend_from_slice(&UTF8_BOM);
    v.extend_from_slice(b"% pre-record escape 1-0\r\n");
    v.extend_from_slice(
        b"[Event \"Boundary 1-0\"]\r\n[Site \"A\"]\r\n\r\n1. h3 {text 0-1} h6 *\r\n\r\n",
    );
    v.extend_from_slice(b"[Event \"Second\"]\r\n[Site \"B\"]\r\n\r\n1. a3 a6 1/2-1/2\n\n");
    v.extend_from_slice(b"1. c3 c6 1-0\n");
    v
}

/// G01 non-offset-0 BOM edge fixture (`Erratum C4(a)`): BOM in inter-record gap must trigger `NonLeadingBom`.
pub fn g01_non_leading_bom_bytes() -> Vec<u8> {
    let mut v = Vec::new();
    v.extend_from_slice(b"[Event \"First\"]\n\n1. e4 *\n\n");
    v.extend_from_slice(&UTF8_BOM);
    v.extend_from_slice(b"[Event \"AfterBom\"]\n\n1. d4 *\n");
    v
}

/// G02 (extends C02): Duplicate tags, `\"`/`\\` escapes, all 6 symbolic NAGs + `$0`/`$4`/`$255`, `{  text  }`.
pub const G02_INPUT: &[u8] = concat!(
    "[Event \"Escaped \\\"q\\\" and \\\\slash\\\\\"]\n",
    "[Event \"DuplicateSecond\"]\n",
    "\n",
    "1. e4! e5? 2. Nf3!! Nc6?? 3. Bb5!? a6?! {  text  } 4. Ba4 $0 Nf6 $4 5. O-O $255 *",
)
.as_bytes();

/// G03 (extends C03): Depth-3 nested + sibling RAVs + all 3 `AttachmentPoint` slots + parent restoration.
pub const G03_INPUT: &[u8] = concat!(
    "{before-first-move} ",
    "1. d4 (1. Nf3 {sib1-after-Nf3} (1. c4 (1. g3 {depth3})) d5 {sib1-after-d5}) ",
    "(1. e4 {sib2-after-e4} e5) {after-branch} ",
    "1... d5 2. e3 *",
)
.as_bytes();

/// G04 (extends C04): Column-1 `%` at byte 0 / post-BOM / mid-game + UTF-8 `;` comments + CRLF.
pub fn g04_crlf_utf8_bytes() -> Vec<u8> {
    let mut v = Vec::new();
    v.extend_from_slice(&UTF8_BOM);
    v.extend_from_slice(b"% post-BOM escape 0-1\r\n");
    v.extend_from_slice(b"[Event \"EscUtf8\"]\r\n\r\n");
    v.extend_from_slice("1. h3 ; Café ♞ line comment\r\n".as_bytes());
    v.extend_from_slice(b"% mid-game escape 1/2-1/2\r\n");
    v.extend_from_slice("h6 {multi\r\nline ♖}\r\n*\r\n".as_bytes());
    v
}

/// G05 (extends C05): Malformed/unclosed structures & missing termination marker vs complete `*`.
pub struct G05Case {
    pub name: &'static str,
    pub input: &'static [u8],
    pub expected_diagnostic: Option<DiagnosticKind>,
    pub expected_status: RecordStatus,
}

pub fn g05_cases() -> Vec<G05Case> {
    vec![
        G05Case {
            name: "unclosed_brace_comment",
            input: C05_INCOMPLETE_INPUT,
            expected_diagnostic: Some(DiagnosticKind::UnclosedComment),
            expected_status: RecordStatus::Incomplete,
        },
        G05Case {
            name: "unclosed_tag",
            input: b"[Event \"Broken\n1. e4 *",
            expected_diagnostic: Some(DiagnosticKind::UnclosedTag),
            expected_status: RecordStatus::Incomplete,
        },
        G05Case {
            name: "unclosed_rav",
            input: b"[Event \"OpenRav\"]\n\n1. e4 (1. d4 d5 *",
            expected_diagnostic: Some(DiagnosticKind::UnclosedVariation),
            expected_status: RecordStatus::Incomplete,
        },
        G05Case {
            name: "missing_result_at_eof",
            input: b"[Event \"NoMarker\"]\n\n1. e4 e5",
            expected_diagnostic: Some(DiagnosticKind::IncompleteRecord),
            expected_status: RecordStatus::Incomplete,
        },
        G05Case {
            name: "missing_result_before_next_tag",
            input: b"[Event \"First\"]\n\n1. e4 e5\n\n[Event \"Second\"]\n\n1. d4 *",
            expected_diagnostic: Some(DiagnosticKind::IncompleteRecord),
            expected_status: RecordStatus::Incomplete,
        },
        G05Case {
            name: "syntactically_complete_star",
            input: C05_COMPLETE_STAR_INPUT,
            expected_diagnostic: None,
            expected_status: RecordStatus::Terminated(GameTermination::Star),
        },
    ]
}

/// G06 (extends C06): Legal SAN, Erratum C3 pinned-knight, pinned EP, underpromotions, suffixes,
/// ambiguity, illegality, strict malformed rejections, and `[FEN]`-without-`[SetUp "1"]`.
pub struct G06SanVector {
    pub name: &'static str,
    pub fen: &'static str,
    pub token: &'static str,
    pub suffix_policy: SuffixPolicy,
    pub expected: Result<(&'static str, &'static str, Option<Role>), SanError>,
}

pub fn g06_san_vectors() -> Vec<G06SanVector> {
    vec![
        // Erratum C3: Bb5 pins Nd3 to Kf1 -> Nb4 and Ne1 resolve uniquely to Nc2!
        G06SanVector {
            name: "erratum_c3_pinned_knight_Nb4",
            fen: G06_PINNED_KNIGHT_FEN,
            token: "Nb4",
            suffix_policy: SuffixPolicy::ValidatePresent,
            expected: Ok(("c2", "b4", None)),
        },
        G06SanVector {
            name: "erratum_c3_pinned_knight_Ne1",
            fen: G06_PINNED_KNIGHT_FEN,
            token: "Ne1",
            suffix_policy: SuffixPolicy::ValidatePresent,
            expected: Ok(("c2", "e1", None)),
        },
        G06SanVector {
            name: "erratum_c3_pinned_knight_Nd3_illegal",
            fen: G06_PINNED_KNIGHT_FEN,
            token: "Ndb4",
            suffix_policy: SuffixPolicy::ValidatePresent,
            expected: Err(SanError::Illegal),
        },
        // Unpinned control: both Nc2 and Nd3 can legally reach b4 -> Ambiguous!
        G06SanVector {
            name: "unpinned_knight_ambiguous_Nb4",
            fen: G06_AMBIGUOUS_KNIGHT_FEN,
            token: "Nb4",
            suffix_policy: SuffixPolicy::ValidatePresent,
            expected: Err(SanError::Ambiguous),
        },
        G06SanVector {
            name: "unpinned_knight_disambiguated_Ncb4",
            fen: G06_AMBIGUOUS_KNIGHT_FEN,
            token: "Ncb4",
            suffix_policy: SuffixPolicy::ValidatePresent,
            expected: Ok(("c2", "b4", None)),
        },
        // Pinned EP: removing both pawns exposes Ka5 to rh5 -> Illegal!
        G06SanVector {
            name: "pinned_ep_illegal",
            fen: G06_PINNED_EP_FEN,
            token: "exd6",
            suffix_policy: SuffixPolicy::ValidatePresent,
            expected: Err(SanError::Illegal),
        },
        // Legal EP
        G06SanVector {
            name: "legal_ep_capture",
            fen: G06_LEGAL_EP_FEN,
            token: "exd6",
            suffix_policy: SuffixPolicy::ValidatePresent,
            expected: Ok(("e5", "d6", None)),
        },
        // Four underpromotions + check suffix
        G06SanVector {
            name: "underpromo_knight",
            fen: G06_UNDERPROMO_FEN,
            token: "b8=N",
            suffix_policy: SuffixPolicy::ValidatePresent,
            expected: Ok(("b7", "b8", Some(Role::Knight))),
        },
        G06SanVector {
            name: "underpromo_bishop",
            fen: G06_UNDERPROMO_FEN,
            token: "b8=B",
            suffix_policy: SuffixPolicy::ValidatePresent,
            expected: Ok(("b7", "b8", Some(Role::Bishop))),
        },
        G06SanVector {
            name: "underpromo_rook_check",
            fen: G06_UNDERPROMO_FEN,
            token: "b8=R+",
            suffix_policy: SuffixPolicy::ValidatePresent,
            expected: Ok(("b7", "b8", Some(Role::Rook))),
        },
        G06SanVector {
            name: "underpromo_queen_check",
            fen: G06_UNDERPROMO_FEN,
            token: "b8=Q+",
            suffix_policy: SuffixPolicy::ValidatePresent,
            expected: Ok(("b7", "b8", Some(Role::Queen))),
        },
        // Wrong check/mate suffix under ValidatePresent
        G06SanVector {
            name: "wrong_mate_suffix_on_check",
            fen: G06_UNDERPROMO_FEN,
            token: "b8=Q#",
            suffix_policy: SuffixPolicy::ValidatePresent,
            expected: Err(SanError::InvalidSuffix {
                found: Some('#'),
                expected: Some('+'),
            }),
        },
        G06SanVector {
            name: "spurious_check_suffix_on_quiet",
            fen: G06_UNDERPROMO_FEN,
            token: "b8=N+",
            suffix_policy: SuffixPolicy::ValidatePresent,
            expected: Err(SanError::InvalidSuffix {
                found: Some('+'),
                expected: None,
            }),
        },
        G06SanVector {
            name: "missing_check_suffix_under_require_exact",
            fen: G06_UNDERPROMO_FEN,
            token: "b8=Q",
            suffix_policy: SuffixPolicy::RequireExact,
            expected: Err(SanError::InvalidSuffix {
                found: None,
                expected: Some('+'),
            }),
        },
        // Strict capture-flag (`x`) checks (REQ-GC-01 Option A)
        G06SanVector {
            name: "spurious_capture_flag_on_quiet_move",
            fen: "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1",
            token: "Nxf3",
            suffix_policy: SuffixPolicy::ValidatePresent,
            expected: Err(SanError::Illegal),
        },
        G06SanVector {
            name: "missing_capture_flag_on_capture",
            fen: "rnbqkbnr/ppp1pppp/8/3p4/4P3/8/PPPP1PPP/RNBQKBNR w KQkq d6 0 2",
            token: "ed5",
            suffix_policy: SuffixPolicy::ValidatePresent,
            expected: Err(SanError::Malformed),
        },
        G06SanVector {
            name: "piece_missing_capture_flag",
            fen: "4k3/8/8/3p4/8/2N5/8/4K3 w - - 0 1",
            token: "Nd5",
            suffix_policy: SuffixPolicy::ValidatePresent,
            expected: Err(SanError::Illegal),
        },
        G06SanVector {
            name: "relaxed_castling_zeros_malformed",
            fen: "r3k2r/8/8/8/8/8/8/R3K2R w KQkq - 0 1",
            token: "0-0",
            suffix_policy: SuffixPolicy::ValidatePresent,
            expected: Err(SanError::Malformed),
        },
    ]
}

/// G06 `[FEN]` without `[SetUp "1"]` fixture (`Erratum C4(d)`).
pub const G06_FEN_WITHOUT_SETUP_PGN: &[u8] = concat!(
    "[Event \"MissingSetUp\"]\n",
    "[FEN \"4k3/8/8/1b6/8/3N4/2N5/5K2 w - - 0 1\"]\n",
    "\n",
    "1. Nb4 *\n",
)
.as_bytes();

/// G08 (extends C08): Chess960 castling corpus (both colors, Shredder-FEN & X-FEN):
/// stationary king, stationary rook, crossing/swap, attacked transit, blocked transit, RAV restoration.
pub struct Chess960CastleCase {
    pub name: &'static str,
    pub fen: &'static str,
    pub color: Color,
    pub kingside: bool,
    pub expected_legal: bool,
    pub king_from: &'static str,
    pub rook_from: &'static str,
    pub expected_king_to: &'static str,
    pub expected_rook_to: &'static str,
}

pub fn g08_chess960_cases() -> Vec<Chess960CastleCase> {
    vec![
        // Stationary king (White O-O: Kg1 stays g1, Rh1 -> f1) — Shredder-FEN `H`
        Chess960CastleCase {
            name: "w_stationary_king_oo_shredder",
            fen: "4k3/8/8/8/8/8/8/6KR w H - 0 1",
            color: Color::White,
            kingside: true,
            expected_legal: true,
            king_from: "g1",
            rook_from: "h1",
            expected_king_to: "g1",
            expected_rook_to: "f1",
        },
        // Stationary king (Black O-O: kg8 stays g8, rh8 -> f8) — X-FEN `k`
        Chess960CastleCase {
            name: "b_stationary_king_oo_xfen",
            fen: "6kr/8/8/8/8/8/8/4K3 b k - 0 1",
            color: Color::Black,
            kingside: true,
            expected_legal: true,
            king_from: "g8",
            rook_from: "h8",
            expected_king_to: "g8",
            expected_rook_to: "f8",
        },
        // Stationary king queenside (White O-O-O: Kc1 stays c1, Ra1 -> d1)
        Chess960CastleCase {
            name: "w_stationary_king_ooo",
            fen: "4k3/8/8/8/8/8/8/R1K5 w A - 0 1",
            color: Color::White,
            kingside: false,
            expected_legal: true,
            king_from: "c1",
            rook_from: "a1",
            expected_king_to: "c1",
            expected_rook_to: "d1",
        },
        // Stationary rook (White O-O: Ke1 -> g1, Rf1 stays f1)
        Chess960CastleCase {
            name: "w_stationary_rook_oo",
            fen: "4k3/8/8/8/8/8/8/4KR2 w F - 0 1",
            color: Color::White,
            kingside: true,
            expected_legal: true,
            king_from: "e1",
            rook_from: "f1",
            expected_king_to: "g1",
            expected_rook_to: "f1",
        },
        // Stationary rook (Black O-O-O: ke8 -> c8, rd8 stays d8)
        Chess960CastleCase {
            name: "b_stationary_rook_ooo",
            fen: "3rk3/8/8/8/8/8/8/4K3 b d - 0 1",
            color: Color::Black,
            kingside: false,
            expected_legal: true,
            king_from: "e8",
            rook_from: "d8",
            expected_king_to: "c8",
            expected_rook_to: "d8",
        },
        // Crossing/swap (White O-O: Kf1 -> g1, Rg1 -> f1)
        Chess960CastleCase {
            name: "w_crossing_swap_oo",
            fen: "4k3/8/8/8/8/8/8/5KR1 w G - 0 1",
            color: Color::White,
            kingside: true,
            expected_legal: true,
            king_from: "f1",
            rook_from: "g1",
            expected_king_to: "g1",
            expected_rook_to: "f1",
        },
        // Crossing/swap (Black O-O-O: kd8 -> c8, rc8 -> d8)
        Chess960CastleCase {
            name: "b_crossing_swap_ooo",
            fen: "2rk4/8/8/8/8/8/8/4K3 b c - 0 1",
            color: Color::Black,
            kingside: false,
            expected_legal: true,
            king_from: "d8",
            rook_from: "c8",
            expected_king_to: "c8",
            expected_rook_to: "d8",
        },
        // Attacked transit square (White Kb1, Rg1; Black re8 attacks e1 on b1..=g1 path -> ILLEGAL)
        Chess960CastleCase {
            name: "w_attacked_transit_illegal",
            fen: "3kr3/8/8/8/8/8/8/1K4R1 w G - 0 1",
            color: Color::White,
            kingside: true,
            expected_legal: false,
            king_from: "b1",
            rook_from: "g1",
            expected_king_to: "g1",
            expected_rook_to: "f1",
        },
        // Attacked transit square (Black kb8, rg8; White Re1 attacks e8 -> ILLEGAL)
        Chess960CastleCase {
            name: "b_attacked_transit_illegal",
            fen: "1k4r1/8/8/8/8/8/8/3KR3 b g - 0 1",
            color: Color::Black,
            kingside: true,
            expected_legal: false,
            king_from: "b8",
            rook_from: "g8",
            expected_king_to: "g8",
            expected_rook_to: "f8",
        },
        // Blocked transit square (White Kb1, Nd1 blocks path to Rh1 -> ILLEGAL)
        Chess960CastleCase {
            name: "w_blocked_transit_illegal",
            fen: "4k3/8/8/8/8/8/8/1K1N3R w H - 0 1",
            color: Color::White,
            kingside: true,
            expected_legal: false,
            king_from: "b1",
            rook_from: "h1",
            expected_king_to: "g1",
            expected_rook_to: "f1",
        },
        // Blocked transit square (Black kb8, nd8 blocks path to rh8 -> ILLEGAL)
        Chess960CastleCase {
            name: "b_blocked_transit_illegal",
            fen: "1k1n3r/8/8/8/8/8/8/4K3 b h - 0 1",
            color: Color::Black,
            kingside: true,
            expected_legal: false,
            king_from: "b8",
            rook_from: "h8",
            expected_king_to: "g8",
            expected_rook_to: "f8",
        },
    ]
}

/// Verify a `Chess960CastleCase` directly against `gigachess =0.6.0` rules.
pub fn verify_chess960_case(case: &Chess960CastleCase) {
    let mut board = board_from_fen(case.fen, Variant::Chess960);
    assert!(board.is_chess960());
    let mv = castling_move(&board, case.color, case.kingside);
    assert_eq!(mv.from().to_string(), case.king_from);
    assert_eq!(mv.to().to_string(), case.rook_from);
    if case.expected_legal {
        let verified = legal_move(&board, case.king_from, case.rook_from, None);
        assert_eq!(verified, mv);
        let pre_b96 = canonical_board96(&board);
        board.play(mv).expect("legal Chess960 castle must play");
        assert_eq!(
            board.king_square(case.color).to_string(),
            case.expected_king_to
        );
        let rook_sq = gigachess::Square::from_alg(case.expected_rook_to).unwrap();
        let piece = board
            .piece_at(rook_sq)
            .expect("castled rook must occupy destination square");
        assert_eq!(piece.color, case.color);
        assert_eq!(piece.role, Role::Rook);
        // RAV restoration check: restoring from pre_b96 restores exact rights & rook square
        let restored = Board::from_board96(&pre_b96).expect("restore pre-castle Board96");
        assert_eq!(canonical_board96(&restored), pre_b96);
        assert!(restored.is_legal(mv));
    } else {
        assert_illegal_move(&board, case.king_from, case.rook_from, None);
    }
}

/// G09: NUL byte (`0x00`) rejection (always error) and split/truncated UTF-8 sequences.
pub const G09_NUL_IN_COMMENT: &[u8] = b"[Event \"Nul\"]\n\n1. e4 {bad\x00byte} *\n";
pub const G09_NUL_IN_TAG: &[u8] = b"[Event \"Bad\x00Tag\"]\n\n1. e4 *\n";
/// Invalid 3-byte UTF-8 sequence truncated after 2 bytes (`0xE2 0x99`, missing `0x9E` for `♞`).
pub const G09_INVALID_UTF8_COMMENT: &[u8] = b"[Event \"Utf8\"]\n\n1. e4 {piece \xE2\x99 ok} *\n";
pub const G09_TOLERANT_EXPECTED_COMMENT: &str = "piece \u{FFFD} ok";

/// G10: Passthrough vs Canonical writer fixture (non-STR order, CRLF, symbolic NAG, extra spaces).
pub const G10_SOURCE_INPUT: &[u8] = concat!(
    "[Result \"*\"]\r\n",
    "[Black \"B\"]\r\n",
    "[White \"W\"]\r\n",
    "[Round \"1\"]\r\n",
    "[Date \"2026.12.18\"]\r\n",
    "[Site \"Jerusalem\"]\r\n",
    "[Event \"Canonical\"]\r\n",
    "\r\n",
    "1.   e4!?   e5   2. Nf3 *\r\n",
)
.as_bytes();

/// Frozen `G10` `CanonicalWriter` golden output (Edwards 1994 §9 STR order, LF, numeric `$5`).
pub const G10_CANONICAL_EXPECTED: &[u8] = concat!(
    "[Event \"Canonical\"]\n",
    "[Site \"Jerusalem\"]\n",
    "[Date \"2026.12.18\"]\n",
    "[Round \"1\"]\n",
    "[White \"W\"]\n",
    "[Black \"B\"]\n",
    "[Result \"*\"]\n",
    "\n",
    "1. e4 $5 e5 2. Nf3 *\n",
)
.as_bytes();

/// G11: Irregular-size parallel corpus generator (100 KiB comment containing fake `[Event]` + tiny games + multiline tag).
pub fn g11_irregular_parallel_corpus() -> Vec<u8> {
    let mut out = Vec::with_capacity(110_000);
    // Tiny game 0
    out.extend_from_slice(b"[Event \"Tiny0\"]\n\n1. e4 e5 *\n\n");
    // Game 1 with 100 KiB comment containing fake record boundary `[Event "Fake"]`
    out.extend_from_slice(b"[Event \"HugeComment\"]\n\n1. d4 {");
    let fake_chunk = b"\n[Event \"FakeInsideComment\"]\n\n1. e4 1-0\n";
    let mut written = 0usize;
    while written < 100 * 1024 {
        out.extend_from_slice(fake_chunk);
        written += fake_chunk.len();
    }
    out.extend_from_slice(b"} d5 1-0\n\n");
    // Game 2 with escaped multiline-looking tag value and tiny movetext
    out.extend_from_slice(b"[Event \"Tiny2 \\\"[Event]\\\"\"]\n\n1. c4 c5 0-1\n\n");
    // Tiny game 3
    out.extend_from_slice(b"[Event \"Tiny3\"]\n\n1. Nf3 Nf6 1/2-1/2\n");
    out
}

/// G12: Driver/query seed corpus with exact transposition (`1. d4 Nf6 2. c4 e6` == `1. c4 e6 2. d4 Nf6`),
/// material/pawn/variation/annotation features for `Q0`–`Q3` parity.
pub const G12_TRANSPOSITION_CORPUS: &[u8] = concat!(
    "[Event \"TranspositionA\"]\n",
    "[Date \"2026.01.01\"]\n",
    "[White \"Alpha\"]\n",
    "[Black \"Beta\"]\n",
    "[Result \"1-0\"]\n",
    "\n",
    "1. d4 Nf6 2. c4 e6 {Indian transpose} (2... g6) 3. Nc3 1-0\n",
    "\n",
    "[Event \"TranspositionB\"]\n",
    "[Date \"2026.01.02\"]\n",
    "[White \"Gamma\"]\n",
    "[Black \"Delta\"]\n",
    "[Result \"0-1\"]\n",
    "\n",
    "1. c4 e6 2. d4 Nf6 $1 3. Nf3 0-1\n",
)
.as_bytes();
