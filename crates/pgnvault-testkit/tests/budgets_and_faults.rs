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

#[test]
fn comment_working_memory_and_comment_byte_budgets_consistent_for_brace_and_semicolon() {
    use pgnvault_core::lex::lex_record;
    use pgnvault_core::policy::{BudgetDimension, DiagnosticKind, LexMode, RecordId, RecordStatus};
    use pgnvault_core::scan::{ParseOptions, scan_partition};
    use pgnvault_core::stats::compute_stats;
    use pgnvault_core::stream_visit::{PgnVisitor, visit_pgn_reader};
    use std::ops::ControlFlow;

    #[derive(Default)]
    struct DummyVisitor {
        games: usize,
    }
    impl PgnVisitor for DummyVisitor {
        fn begin_game(&mut self, _: RecordId) -> ControlFlow<()> {
            self.games += 1;
            ControlFlow::Continue(())
        }
        fn end_game(&mut self, _: RecordId, _: RecordStatus) -> ControlFlow<()> {
            ControlFlow::Continue(())
        }
    }

    let limit = 32usize;
    for semi in [false, true] {
        for inter_tag in [false, true] {
            for limit_working_mem in [false, true] {
                for (len, expect_ok) in [(limit - 1, true), (limit, true), (limit + 1, false)] {
                    let body = "a".repeat(len);
                    let comment = if semi {
                        format!(";{body}\n")
                    } else {
                        format!("{{{body}}}")
                    };
                    let pgn = if inter_tag {
                        format!("[Event \"A\"]\n{comment}\n[Result \"*\"]\n\n1. e4 *\n")
                    } else {
                        format!("[Event \"A\"]\n[Result \"*\"]\n\n1. e4 {comment} *\n")
                    };
                    let mut opts = ParseOptions::default();
                    if limit_working_mem {
                        opts.budget.max_working_memory_bytes = limit;
                        opts.budget.max_comment_bytes = 1024;
                    } else {
                        opts.budget.max_comment_bytes = limit;
                        opts.budget.max_working_memory_bytes = 4096;
                    }
                    let expected_dim = if limit_working_mem {
                        BudgetDimension::WorkingMemoryBytes
                    } else {
                        BudgetDimension::CommentBytes
                    };

                    // 1. scan_partition
                    let (part, srep) = scan_partition(pgn.as_bytes(), &opts);
                    if expect_ok {
                        assert_eq!(
                            part.records.len(),
                            1,
                            "scan ok semi={semi} inter_tag={inter_tag} wm={limit_working_mem} len={len}"
                        );
                        assert!(srep.decoder_verified);
                        assert_eq!(srep.error_records, 0);
                    } else {
                        assert!(
                            !srep.decoder_verified,
                            "scan must fail semi={semi} inter_tag={inter_tag} wm={limit_working_mem} len={len}"
                        );
                        assert!(srep.error_records >= 1);
                        assert!(
                            srep.diagnostics
                                .iter()
                                .any(|d| d.kind == DiagnosticKind::BudgetExceeded(expected_dim)),
                            "scan missing {expected_dim:?}: {:?}",
                            srep.diagnostics
                        );
                    }

                    // 2. compute_stats
                    let (_st, strep) = compute_stats(pgn.as_bytes(), &opts);
                    if expect_ok {
                        assert!(strep.decoder_verified);
                        assert_eq!(strep.error_records, 0);
                    } else {
                        assert!(
                            !strep.decoder_verified,
                            "stats must fail semi={semi} inter_tag={inter_tag} wm={limit_working_mem} len={len}"
                        );
                        assert!(strep.error_records >= 1);
                        assert!(
                            strep
                                .diagnostics
                                .iter()
                                .any(|d| d.kind == DiagnosticKind::BudgetExceeded(expected_dim)),
                            "stats missing {expected_dim:?}: {:?}",
                            strep.diagnostics
                        );
                    }

                    // 3. lex_record
                    let lex_res = lex_record(
                        pgn.as_bytes(),
                        0,
                        Some(RecordId(0)),
                        LexMode::Normalized,
                        &opts,
                    );
                    if expect_ok {
                        assert!(
                            lex_res.is_ok(),
                            "lex ok semi={semi} inter_tag={inter_tag} wm={limit_working_mem} len={len}"
                        );
                    } else {
                        let diags = lex_res.expect_err("lex must fail");
                        assert!(
                            diags
                                .iter()
                                .any(|d| d.kind == DiagnosticKind::BudgetExceeded(expected_dim)),
                            "lex missing {expected_dim:?}: {diags:?}"
                        );
                    }

                    // 4. visit_pgn_reader
                    let mut v = DummyVisitor::default();
                    let vrep = visit_pgn_reader(pgn.as_bytes(), &opts, &mut v).unwrap();
                    if expect_ok {
                        assert_eq!(v.games, 1);
                        assert!(vrep.decoder_verified);
                        assert_eq!(vrep.error_records, 0);
                    } else {
                        assert!(
                            !vrep.decoder_verified,
                            "stream must fail semi={semi} inter_tag={inter_tag} wm={limit_working_mem} len={len}"
                        );
                        assert!(vrep.error_records >= 1);
                        assert!(
                            vrep.diagnostics
                                .iter()
                                .any(|d| d.kind == DiagnosticKind::BudgetExceeded(expected_dim)),
                            "stream missing {expected_dim:?}: {:?}",
                            vrep.diagnostics
                        );
                    }
                }
            }
        }
    }
}

#[test]
fn semicolon_crlf_budget_boundary_chunk_splits_are_exact() {
    use pgnvault_core::policy::{BudgetDimension, DiagnosticKind, RecordId, RecordStatus};
    use pgnvault_core::scan::ParseOptions;
    use pgnvault_core::stream_visit::{PgnVisitor, visit_pgn_reader};
    use std::io::{self, Read};
    use std::ops::ControlFlow;

    struct SplitReader<'a> {
        data: &'a [u8],
        pos: usize,
        split_at: Option<usize>,
        max_chunk: usize,
    }
    impl Read for SplitReader<'_> {
        fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
            if self.pos >= self.data.len() {
                return Ok(0);
            }
            let next_limit = if let Some(s) = self.split_at {
                if self.pos < s { s } else { self.data.len() }
            } else {
                (self.pos + self.max_chunk).min(self.data.len())
            };
            let avail = next_limit - self.pos;
            let n = avail.min(buf.len());
            buf[..n].copy_from_slice(&self.data[self.pos..self.pos + n]);
            self.pos += n;
            Ok(n)
        }
    }

    #[derive(Default)]
    struct CounterVisitor {
        games: usize,
        comments: usize,
    }
    impl PgnVisitor for CounterVisitor {
        fn begin_game(&mut self, _: RecordId) -> ControlFlow<()> {
            self.games += 1;
            ControlFlow::Continue(())
        }
        fn comment(&mut self, _: pgnvault_core::lex::CommentStyle, _: &[u8]) -> ControlFlow<()> {
            self.comments += 1;
            ControlFlow::Continue(())
        }
        fn end_game(&mut self, _: RecordId, _: RecordStatus) -> ControlFlow<()> {
            ControlFlow::Continue(())
        }
    }

    let limit = 16usize;
    for limit_working_mem in [false, true] {
        let expected_dim = if limit_working_mem {
            BudgetDimension::WorkingMemoryBytes
        } else {
            BudgetDimension::CommentBytes
        };
        let mut opts = ParseOptions::default();
        if limit_working_mem {
            opts.budget.max_comment_bytes = 64;
            opts.budget.max_working_memory_bytes = limit;
        } else {
            opts.budget.max_comment_bytes = limit;
            opts.budget.max_working_memory_bytes = 64;
        }
        opts.budget.stream_buffer_capacity = 128;

        for eol in ["\r\n", "\n"] {
            for inter_tag in [false, true] {
                for (len, expect_ok) in [(limit - 1, true), (limit, true), (limit + 1, false)] {
                    let body = "a".repeat(len);
                    let pgn = if inter_tag {
                        format!(
                            "[Event \"T\"]{eol};{body}{eol}[Result \"1-0\"]{eol}{eol}1. e4 e5 1-0{eol}"
                        )
                    } else {
                        format!(
                            "[Event \"T\"]{eol}[Result \"1-0\"]{eol}{eol}1. e4 ;{body}{eol}e5 1-0{eol}"
                        )
                    };
                    let bytes = pgn.as_bytes();

                    // Exhaustively test every 2-chunk split offset (including exact CR | LF split!)
                    for split_at in 1..bytes.len() {
                        let rdr = SplitReader {
                            data: bytes,
                            pos: 0,
                            split_at: Some(split_at),
                            max_chunk: bytes.len(),
                        };
                        let mut v = CounterVisitor::default();
                        let rep = visit_pgn_reader(rdr, &opts, &mut v).unwrap();
                        if expect_ok {
                            assert!(
                                rep.decoder_verified
                                    && rep.error_records == 0
                                    && v.games == 1
                                    && v.comments == 1,
                                "valid semicolon comment falsely rejected: wm={limit_working_mem} eol={eol:?} inter_tag={inter_tag} len={len} split_at={split_at} rep={rep:?}"
                            );
                        } else {
                            assert!(
                                !rep.decoder_verified
                                    && rep.error_records >= 1
                                    && rep
                                        .diagnostics
                                        .iter()
                                        .any(|d| d.kind
                                            == DiagnosticKind::BudgetExceeded(expected_dim)),
                                "over-budget semicolon comment must fail with {expected_dim:?}: wm={limit_working_mem} eol={eol:?} inter_tag={inter_tag} len={len} split_at={split_at} rep={rep:?}"
                            );
                        }
                    }

                    // Also test tiny fixed chunk sizes (1, 2, 3, 5, 7, 16)
                    for chunk in [1usize, 2, 3, 5, 7, 16] {
                        let rdr = SplitReader {
                            data: bytes,
                            pos: 0,
                            split_at: None,
                            max_chunk: chunk,
                        };
                        let mut v = CounterVisitor::default();
                        let rep = visit_pgn_reader(rdr, &opts, &mut v).unwrap();
                        if expect_ok {
                            assert!(
                                rep.decoder_verified
                                    && rep.error_records == 0
                                    && v.games == 1
                                    && v.comments == 1,
                                "valid semicolon comment failed at chunk={chunk}: wm={limit_working_mem} eol={eol:?} inter_tag={inter_tag} len={len}"
                            );
                        } else {
                            assert!(
                                !rep.decoder_verified
                                    && rep
                                        .diagnostics
                                        .iter()
                                        .any(|d| d.kind
                                            == DiagnosticKind::BudgetExceeded(expected_dim)),
                                "over-budget semicolon comment missed {expected_dim:?} at chunk={chunk}"
                            );
                        }
                    }
                }
            }
        }
    }
}
