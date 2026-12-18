#![forbid(unsafe_code)]

use pgnvault_core::policy::{BudgetDimension, ResourceBudget};
use pgnvault_testkit::budgets::all_budget_triplets;

#[test]
fn default_resource_budget_matches_frozen_dossier_values() {
    let b = ResourceBudget::default();
    assert_eq!(b.max_tags_per_record, 1024);
    assert_eq!(b.max_tag_name_bytes, 256);
    assert_eq!(b.max_tag_value_bytes, 64 * 1024);
    assert_eq!(b.max_comment_bytes, 1024 * 1024);
    assert_eq!(b.max_rav_depth, 64);
    assert_eq!(b.max_moves_per_record, 16_384);
    assert_eq!(b.max_working_memory_bytes, 4 * 1024 * 1024);
    assert_eq!(b.stream_buffer_capacity, 64 * 1024);
}

#[test]
fn d_minus_1_d_and_d_plus_1_triplets_cover_all_eight_dimensions() {
    let triplets = all_budget_triplets();
    assert_eq!(triplets.len(), 8);

    let expected_dims = [
        BudgetDimension::TagsPerRecord,
        BudgetDimension::TagNameBytes,
        BudgetDimension::TagValueBytes,
        BudgetDimension::CommentBytes,
        BudgetDimension::RavDepth,
        BudgetDimension::MovesPerRecord,
        BudgetDimension::WorkingMemoryBytes,
        BudgetDimension::StreamBufferCapacity,
    ];
    for (t, dim) in triplets.iter().zip(expected_dims.iter()) {
        assert_eq!(t.dimension, *dim);
        assert!(t.limit_d >= 2);
        assert!(
            t.under_d_minus_1.len() < t.exact_d.len() && t.exact_d.len() < t.over_d_plus_1.len(),
            "boundary sizes must strictly increase D-1 < D < D+1 for {:?}",
            t.dimension
        );
        // Verify exact structural metric on each triplet
        match t.dimension {
            BudgetDimension::TagsPerRecord => {
                assert_eq!(
                    t.under_d_minus_1.iter().filter(|&&b| b == b'[').count(),
                    t.limit_d - 1
                );
                assert_eq!(t.exact_d.iter().filter(|&&b| b == b'[').count(), t.limit_d);
                assert_eq!(
                    t.over_d_plus_1.iter().filter(|&&b| b == b'[').count(),
                    t.limit_d + 1
                );
            }
            BudgetDimension::RavDepth => {
                assert_eq!(
                    t.under_d_minus_1.iter().filter(|&&b| b == b'(').count(),
                    t.limit_d - 1
                );
                assert_eq!(t.exact_d.iter().filter(|&&b| b == b'(').count(), t.limit_d);
                assert_eq!(
                    t.over_d_plus_1.iter().filter(|&&b| b == b'(').count(),
                    t.limit_d + 1
                );
            }
            BudgetDimension::MovesPerRecord => {
                let count_moves = |bytes: &[u8]| {
                    std::str::from_utf8(bytes)
                        .unwrap()
                        .split_whitespace()
                        .filter(|tok| matches!(*tok, "Nf3" | "Nf6" | "Ng1" | "Ng8"))
                        .count()
                };
                assert_eq!(count_moves(&t.under_d_minus_1), t.limit_d - 1);
                assert_eq!(count_moves(&t.exact_d), t.limit_d);
                assert_eq!(count_moves(&t.over_d_plus_1), t.limit_d + 1);
            }
            _ => {}
        }
    }
}
