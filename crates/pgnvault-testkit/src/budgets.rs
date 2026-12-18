//! Deterministic `D-1` / `D` / `D+1` budget boundary generators (`N08`, `G07`).
//!
//! Independently constructs exact-boundary PGN payloads for every dimension of
//! [`pgnvault_core::ResourceBudget`] so `D-1` and `D` MUST succeed while `D+1`
//! MUST emit `DiagnosticKind::BudgetExceeded(dimension)`.

use pgnvault_core::policy::{BudgetDimension, ResourceBudget};

/// One boundary test triplet (`D-1`, `D`, `D+1`) for a single budget dimension.
#[derive(Clone, Debug)]
pub struct BudgetBoundaryTriplet {
    pub dimension: BudgetDimension,
    pub limit_d: usize,
    pub budget: ResourceBudget,
    pub under_d_minus_1: Vec<u8>,
    pub exact_d: Vec<u8>,
    pub over_d_plus_1: Vec<u8>,
}

/// Generate a valid minimal PGN containing exactly `tag_count` tags.
pub fn gen_pgn_with_tag_count(tag_count: usize) -> Vec<u8> {
    let mut s = String::new();
    for i in 0..tag_count {
        s.push_str(&format!("[Tag{i} \"V\"]\n"));
    }
    s.push_str("\n1. e4 *\n");
    s.into_bytes()
}

/// Generate a valid minimal PGN with one tag whose name is exactly `name_bytes` ASCII bytes.
pub fn gen_pgn_with_tag_name_len(name_bytes: usize) -> Vec<u8> {
    assert!(name_bytes >= 1);
    let name: String = std::iter::repeat_n('A', name_bytes).collect();
    format!("[{name} \"V\"]\n\n1. e4 *\n").into_bytes()
}

/// Generate a valid minimal PGN with one tag whose decoded value is exactly `value_bytes` bytes.
pub fn gen_pgn_with_tag_value_len(value_bytes: usize) -> Vec<u8> {
    let val: String = std::iter::repeat_n('v', value_bytes).collect();
    format!("[Event \"{val}\"]\n\n1. e4 *\n").into_bytes()
}

/// Generate a valid minimal PGN with one brace comment whose inner payload is exactly `comment_bytes` bytes.
pub fn gen_pgn_with_comment_len(comment_bytes: usize) -> Vec<u8> {
    let body: String = std::iter::repeat_n('c', comment_bytes).collect();
    format!("[Event \"C\"]\n\n1. e4 {{{body}}} *\n").into_bytes()
}

/// Generate a valid legal PGN with nested RAVs reaching exact depth `depth`.
///
/// Depth 0 = mainline only (`1. e4 *`).
/// Depth `k >= 1` alternates legal first-ply alternatives `1. d4` / `1. c4` nested `k` levels deep.
pub fn gen_pgn_with_rav_depth(depth: usize) -> Vec<u8> {
    let mut s = String::from("[Event \"RAV\"]\n\n1. e4");
    for d in 0..depth {
        let mv = if d % 2 == 0 { "1. d4" } else { "1. c4" };
        s.push_str(&format!(" ({mv}"));
    }
    for _ in 0..depth {
        s.push(')');
    }
    s.push_str(" *\n");
    s.into_bytes()
}

/// Generate a valid legal PGN with exactly `ply_count` half-moves (oscillating knights `Nf3 Nf6 Ng1 Ng8`).
pub fn gen_pgn_with_ply_count(ply_count: usize) -> Vec<u8> {
    let cycle = ["Nf3", "Nf6", "Ng1", "Ng8"];
    let mut s = String::from("[Event \"Moves\"]\n\n");
    for ply in 0..ply_count {
        if ply % 2 == 0 {
            s.push_str(&format!("{}. ", ply / 2 + 1));
        }
        s.push_str(cycle[ply % 4]);
        s.push(' ');
    }
    s.push_str("*\n");
    s.into_bytes()
}

/// Build small, fast, independently selected `D-1` / `D` / `D+1` triplets covering
/// every dimension of [`ResourceBudget`] for unit/PR-smoke execution (`G07`).
pub fn all_budget_triplets() -> Vec<BudgetBoundaryTriplet> {
    let base = ResourceBudget::default();

    let d_tags = 4;
    let d_tag_name = 16;
    let d_tag_val = 32;
    let d_comment = 64;
    let d_rav = 4;
    let d_moves = 8;
    let d_work_mem = 256;
    let d_stream_cap = 64;

    vec![
        BudgetBoundaryTriplet {
            dimension: BudgetDimension::TagsPerRecord,
            limit_d: d_tags,
            budget: ResourceBudget {
                max_tags_per_record: d_tags,
                ..base
            },
            under_d_minus_1: gen_pgn_with_tag_count(d_tags - 1),
            exact_d: gen_pgn_with_tag_count(d_tags),
            over_d_plus_1: gen_pgn_with_tag_count(d_tags + 1),
        },
        BudgetBoundaryTriplet {
            dimension: BudgetDimension::TagNameBytes,
            limit_d: d_tag_name,
            budget: ResourceBudget {
                max_tag_name_bytes: d_tag_name,
                ..base
            },
            under_d_minus_1: gen_pgn_with_tag_name_len(d_tag_name - 1),
            exact_d: gen_pgn_with_tag_name_len(d_tag_name),
            over_d_plus_1: gen_pgn_with_tag_name_len(d_tag_name + 1),
        },
        BudgetBoundaryTriplet {
            dimension: BudgetDimension::TagValueBytes,
            limit_d: d_tag_val,
            budget: ResourceBudget {
                max_tag_value_bytes: d_tag_val,
                ..base
            },
            under_d_minus_1: gen_pgn_with_tag_value_len(d_tag_val - 1),
            exact_d: gen_pgn_with_tag_value_len(d_tag_val),
            over_d_plus_1: gen_pgn_with_tag_value_len(d_tag_val + 1),
        },
        BudgetBoundaryTriplet {
            dimension: BudgetDimension::CommentBytes,
            limit_d: d_comment,
            budget: ResourceBudget {
                max_comment_bytes: d_comment,
                ..base
            },
            under_d_minus_1: gen_pgn_with_comment_len(d_comment - 1),
            exact_d: gen_pgn_with_comment_len(d_comment),
            over_d_plus_1: gen_pgn_with_comment_len(d_comment + 1),
        },
        BudgetBoundaryTriplet {
            dimension: BudgetDimension::RavDepth,
            limit_d: d_rav,
            budget: ResourceBudget {
                max_rav_depth: d_rav,
                ..base
            },
            under_d_minus_1: gen_pgn_with_rav_depth(d_rav - 1),
            exact_d: gen_pgn_with_rav_depth(d_rav),
            over_d_plus_1: gen_pgn_with_rav_depth(d_rav + 1),
        },
        BudgetBoundaryTriplet {
            dimension: BudgetDimension::MovesPerRecord,
            limit_d: d_moves,
            budget: ResourceBudget {
                max_moves_per_record: d_moves,
                ..base
            },
            under_d_minus_1: gen_pgn_with_ply_count(d_moves - 1),
            exact_d: gen_pgn_with_ply_count(d_moves),
            over_d_plus_1: gen_pgn_with_ply_count(d_moves + 1),
        },
        BudgetBoundaryTriplet {
            dimension: BudgetDimension::WorkingMemoryBytes,
            limit_d: d_work_mem,
            budget: ResourceBudget {
                max_working_memory_bytes: d_work_mem,
                ..base
            },
            under_d_minus_1: gen_pgn_with_comment_len(d_work_mem - 1),
            exact_d: gen_pgn_with_comment_len(d_work_mem),
            over_d_plus_1: gen_pgn_with_comment_len(d_work_mem + 1),
        },
        BudgetBoundaryTriplet {
            dimension: BudgetDimension::StreamBufferCapacity,
            limit_d: d_stream_cap,
            budget: ResourceBudget {
                stream_buffer_capacity: d_stream_cap,
                ..base
            },
            // Token/comment payload sized around the 64 B stream compaction window
            under_d_minus_1: gen_pgn_with_comment_len(d_stream_cap - 1),
            exact_d: gen_pgn_with_comment_len(d_stream_cap),
            over_d_plus_1: gen_pgn_with_comment_len(d_stream_cap + 1),
        },
    ]
}
