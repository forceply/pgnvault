//! End-to-end integration tests for `pgnvault-core` profiles `P0`–`P8`
//! against `C01`–`C06`, `G01`–`G12`, `D-1`/`D`/`D+1` budgets, streaming splits/faults,
//! compressed trailer certification, and parallel determinism (`N01`–`N10`).

#![forbid(unsafe_code)]

use std::ops::ControlFlow;

use gigachess::Variant;
use pgnvault_core::lex::{CommentStyle, LexEvent, lex_record};
use pgnvault_core::parallel::{ParallelConfig, ParallelMode, parallel_replay, parallel_stats};
use pgnvault_core::policy::{
    AttachmentPoint, BudgetDimension, CancelToken, DiagnosticKind, DuplicateTagPolicy,
    GameTermination, LexMode, ParseMode, RecordId, RecordStatus, SuffixPolicy, VariantMode,
};
use pgnvault_core::replay::{AnnotationPayload, ReplayConfig, replay_pgn};
use pgnvault_core::san::{SanError, resolve_san_strict};
use pgnvault_core::scan::{
    ParseOptions, extract_record_tags, scan_partition, scan_partition_with_observer,
    select_tag_value,
};
use pgnvault_core::source::{scan_gzip_stream, scan_partition_reader, scan_zstd_raw_stream};
use pgnvault_core::stats::compute_stats;
use pgnvault_core::writer::{CanonicalWriter, CanonicalWriterConfig, PassthroughWriter};
use pgnvault_testkit::budgets::all_budget_triplets;
use pgnvault_testkit::expect::{board_from_fen, legal_move};
use pgnvault_testkit::fixtures::*;
use pgnvault_testkit::freezes::{
    STRICT_SAN_REJECT_MALFORMED, UTF8_BOM, assert_contiguous_partition,
};
use pgnvault_testkit::streaming::{
    CancelAfterReader, FaultInjectReader, FaultKind, FixedChunkReader,
    REQUIRED_STREAM_BUFFER_SIZES, ScheduledChunkReader, all_one_byte_splits,
    build_gzip_stored_frame, build_truncated_gzip_trailer, build_zstd_raw_frame_truncated_checksum,
};

// ============================================================================
// P0 & P1: Structural Partitioning, Gap Ownership, Tags, Duplicate Policy
// ============================================================================

#[test]
fn p0_c01_and_g01_lossless_partition_and_bom_gap_ownership() {
    let opts = ParseOptions::default();

    // C01 exact partition match
    let (p_c01, rep_c01) = scan_partition(C01_INPUT, &opts);
    assert_eq!(p_c01, c01_expected_partition());
    assert_eq!(rep_c01.committed_records, 2);
    assert_eq!(rep_c01.incomplete_records, 0);
    assert_eq!(rep_c01.error_records, 0);
    assert!(rep_c01.decoder_verified);
    assert_eq!(
        PassthroughWriter::reconstruct_partition(C01_INPUT, &p_c01),
        C01_INPUT
    );

    // G01: Offset-0 BOM + pre-record `%` owned by leading_gap + 3 records including tagless
    let g01 = g01_input_bytes();
    let (p_g01, rep_g01) = scan_partition(&g01, &opts);
    assert_contiguous_partition(p_g01.total_bytes, &p_g01.records, p_g01.trailing_gap);
    assert_eq!(p_g01.records.len(), 3);
    assert_eq!(&g01[..3], &UTF8_BOM);
    assert!(p_g01.records[0].preceding_gap.end > 3);
    assert_eq!(
        p_g01.records[0].status,
        RecordStatus::Terminated(GameTermination::Star)
    );
    assert_eq!(
        p_g01.records[1].status,
        RecordStatus::Terminated(GameTermination::Draw)
    );
    assert_eq!(
        p_g01.records[2].status,
        RecordStatus::Terminated(GameTermination::WhiteWins)
    );
    assert!(rep_g01.diagnostics.is_empty());
    assert_eq!(PassthroughWriter::reconstruct_partition(&g01, &p_g01), g01);
}

#[test]
fn p0_non_leading_bom_strict_vs_tolerant() {
    let input = g01_non_leading_bom_bytes();

    // Strict mode: emits NonLeadingBom and stops before second record
    let strict_opts = ParseOptions::default();
    let (p_strict, rep_strict) = scan_partition(&input, &strict_opts);
    assert_eq!(p_strict.records.len(), 1);
    assert!(
        rep_strict
            .diagnostics
            .iter()
            .any(|d| d.kind == DiagnosticKind::NonLeadingBom)
    );

    // Tolerant mode: emits NonLeadingBom, keeps BOM in inter-record gap, stamps record 1 RecoveredWithErrors
    let tol_opts = ParseOptions {
        parse_mode: ParseMode::Tolerant,
        ..ParseOptions::default()
    };
    let (p_tol, rep_tol) = scan_partition(&input, &tol_opts);
    assert_contiguous_partition(p_tol.total_bytes, &p_tol.records, p_tol.trailing_gap);
    assert_eq!(p_tol.records.len(), 2);
    assert!(
        rep_tol
            .diagnostics
            .iter()
            .any(|d| d.kind == DiagnosticKind::NonLeadingBom)
    );
    assert_eq!(
        p_tol.records[1].status,
        RecordStatus::RecoveredWithErrors(Some(GameTermination::Star))
    );
    assert_eq!(
        PassthroughWriter::reconstruct_partition(&input, &p_tol),
        input
    );
}

#[test]
fn p1_tags_preserve_input_order_and_duplicate_policies() {
    let opts = ParseOptions::default();
    let (tags, diags, had_err) =
        extract_record_tags(G02_INPUT, 0, Some(RecordId(0)), &opts).unwrap();
    assert!(!had_err);
    assert!(diags.is_empty());
    assert_eq!(tags.len(), 2);
    assert_eq!(tags[0].name, "Event");
    assert_eq!(tags[0].value, "Escaped \"q\" and \\slash\\");
    assert_eq!(tags[1].name, "Event");
    assert_eq!(tags[1].value, "DuplicateSecond");

    assert_eq!(
        select_tag_value(&tags, "Event", DuplicateTagPolicy::LastWins).unwrap(),
        Some("DuplicateSecond")
    );
    assert_eq!(
        select_tag_value(&tags, "Event", DuplicateTagPolicy::FirstWins).unwrap(),
        Some("Escaped \"q\" and \\slash\\")
    );
    assert_eq!(
        select_tag_value(&tags, "Event", DuplicateTagPolicy::ErrorOnDuplicate),
        Err(DiagnosticKind::MalformedTag)
    );
}

// ============================================================================
// P2: Seven-Counter Statistics (`N03`, Erratum C4(b))
// ============================================================================

#[test]
fn p2_counters_match_c01_c02_c03_c04_and_g05_incomplete_vs_star() {
    let opts = ParseOptions::default();

    let (st_c01, _) = compute_stats(C01_INPUT, &opts);
    assert_eq!(st_c01, c01_expected_counters());

    let (st_c02, _) = compute_stats(C02_INPUT, &opts);
    assert_eq!(st_c02, c02_expected_counters());

    let (st_c03, _) = compute_stats(C03_INPUT, &opts);
    assert_eq!(st_c03, c03_expected().counters);

    let (st_c04, _) = compute_stats(C04_INPUT, &opts);
    assert_eq!(st_c04, c04_expected_counters());

    // G03: 4 variations (1 outer + 2 nested + 1 sibling)
    let (st_g03, _) = compute_stats(G03_INPUT, &opts);
    assert_eq!(st_g03.variations, 4);
    assert_eq!(st_g03.records, 1);
    assert_eq!(st_g03.results, 1);

    // G05 cases: complete `*` increments results and NOT incomplete_records;
    // incomplete records increment incomplete_records and NOT results.
    for case in g05_cases() {
        let (part, rep) = scan_partition(case.input, &opts);
        assert_eq!(
            part.records[0].status, case.expected_status,
            "case {}",
            case.name
        );
        if let Some(expected_diag) = case.expected_diagnostic {
            assert!(
                rep.diagnostics.iter().any(|d| d.kind == expected_diag),
                "case {} expected {:?}, got {:?}",
                case.name,
                expected_diag,
                rep.diagnostics
            );
            assert!(rep.incomplete_records >= 1, "case {}", case.name);
        } else {
            assert!(rep.diagnostics.is_empty(), "case {}", case.name);
            assert_eq!(rep.incomplete_records, 0, "case {}", case.name);
            let (st, _) = compute_stats(case.input, &opts);
            assert_eq!(st.records, 1);
            assert_eq!(st.results, 1);
        }
    }
}

// ============================================================================
// P3: Lexical Engine (`N04`, Erratum C4(c))
// ============================================================================

#[test]
fn p3_c02_normalized_and_raw_lex_modes_and_g04_crlf_comments() {
    let opts = ParseOptions::default();

    // C02 Normalized must match frozen golden event stream exactly
    let norm = lex_record(C02_INPUT, 0, Some(RecordId(0)), LexMode::Normalized, &opts).unwrap();
    assert_eq!(norm.events, c02_expected_normalized_events());

    // C02 Raw preserves move number, raw combined `b3!?`, raw tag escapes, raw `{  text  }`
    let raw = lex_record(C02_INPUT, 0, Some(RecordId(0)), LexMode::Raw, &opts).unwrap();
    assert!(
        raw.events
            .iter()
            .any(|e| matches!(e, LexEvent::MoveNumber { text, .. } if text == "1."))
    );
    assert!(
        raw.events
            .iter()
            .any(|e| matches!(e, LexEvent::San { text, .. } if text == "b3!?"))
    );
    assert!(
        raw.events
            .iter()
            .any(|e| matches!(e, LexEvent::Tag { value, .. } if value == "A \\\"quote\\\""))
    );
    assert!(
        raw.events
            .iter()
            .any(|e| matches!(e, LexEvent::Comment { text, .. } if text == "{  text  }"))
    );

    // G04: `;` comment CRLF stripped and `{...}` CRLF normalized to LF in Normalized mode
    let g04 = g04_crlf_utf8_bytes();
    let (p_g04, _) = scan_partition(&g04, &opts);
    assert_eq!(p_g04.records.len(), 1);
    let rec = &p_g04.records[0];
    let slice = &g04[rec.trimmed_range.start as usize..rec.trimmed_range.end as usize];
    let lex_g04 = lex_record(
        slice,
        rec.trimmed_range.start,
        Some(rec.id),
        LexMode::Normalized,
        &opts,
    )
    .unwrap();
    let comments: Vec<_> = lex_g04
        .events
        .iter()
        .filter_map(|e| match e {
            LexEvent::Comment { style, text, .. } => Some((*style, text.as_str())),
            _ => None,
        })
        .collect();
    assert_eq!(
        comments,
        vec![
            (CommentStyle::Semicolon, " Café ♞ line comment"),
            (CommentStyle::Brace, "multi\nline ♖"),
        ]
    );
}

#[test]
fn p3_g09_nul_always_fails_and_invalid_utf8_strict_vs_tolerant() {
    let strict = ParseOptions::default();
    let tolerant = ParseOptions {
        parse_mode: ParseMode::Tolerant,
        ..ParseOptions::default()
    };

    // NUL always fails in both Strict and Tolerant
    for sample in [G09_NUL_IN_COMMENT, G09_NUL_IN_TAG] {
        let (_, rep_s) = scan_partition(sample, &strict);
        assert!(
            rep_s
                .diagnostics
                .iter()
                .any(|d| d.kind == DiagnosticKind::NulByte)
        );
        let (_, rep_t) = scan_partition(sample, &tolerant);
        assert!(
            rep_t
                .diagnostics
                .iter()
                .any(|d| d.kind == DiagnosticKind::NulByte)
        );
    }

    // Invalid UTF-8 in comment: Strict fails with InvalidUtf8; Tolerant replaces with U+FFFD
    let err_s = lex_record(
        G09_INVALID_UTF8_COMMENT,
        0,
        Some(RecordId(0)),
        LexMode::Normalized,
        &strict,
    )
    .unwrap_err();
    assert!(err_s.iter().any(|d| d.kind == DiagnosticKind::InvalidUtf8));

    let ok_t = lex_record(
        G09_INVALID_UTF8_COMMENT,
        0,
        Some(RecordId(0)),
        LexMode::Normalized,
        &tolerant,
    )
    .unwrap();
    assert!(ok_t.had_error);
    assert!(
        ok_t.diagnostics
            .iter()
            .any(|d| d.kind == DiagnosticKind::InvalidUtf8)
    );
    let comment_text = ok_t.events.iter().find_map(|e| match e {
        LexEvent::Comment { text, .. } => Some(text.as_str()),
        _ => None,
    });
    assert_eq!(comment_text, Some(G09_TOLERANT_EXPECTED_COMMENT));
}

// ============================================================================
// REQ-GC-01 (Option A): Strict Edwards 1994 SAN Resolution (`G06`, `G08`)
// ============================================================================

#[test]
fn req_gc_01_strict_san_matches_all_g06_vectors_and_malformed_corpus() {
    // All 10 malformed strings must fail with SanError::Malformed
    let start = gigachess::Board::startpos();
    for bad in STRICT_SAN_REJECT_MALFORMED {
        assert_eq!(
            resolve_san_strict(&start, bad, SuffixPolicy::ValidatePresent),
            Err(SanError::Malformed),
            "expected Malformed for `{bad}`"
        );
    }

    // All 18+ G06 vectors
    for v in g06_san_vectors() {
        let board = board_from_fen(v.fen, Variant::Standard);
        let res = resolve_san_strict(&board, v.token, v.suffix_policy);
        match v.expected {
            Ok((from, to, promo)) => {
                let expected_mv = legal_move(&board, from, to, promo);
                let resolved = res.unwrap_or_else(|e| panic!("vector {} failed: {e:?}", v.name));
                assert_eq!(resolved.mv, expected_mv, "vector {}", v.name);
            }
            Err(expected_err) => {
                assert_eq!(res, Err(expected_err), "vector {}", v.name);
            }
        }
    }

    // All 11 Chess960 castling cases through resolve_san_strict("O-O" / "O-O-O")
    for case in g08_chess960_cases() {
        let board = board_from_fen(case.fen, Variant::Chess960);
        let tok = if case.kingside { "O-O" } else { "O-O-O" };
        let res = resolve_san_strict(&board, tok, SuffixPolicy::ValidatePresent);
        if case.expected_legal {
            let resolved = res.unwrap_or_else(|e| panic!("Chess960 {} failed: {e:?}", case.name));
            assert_eq!(resolved.mv.from().to_string(), case.king_from);
            assert_eq!(resolved.mv.to().to_string(), case.rook_from);
        } else {
            assert_eq!(res, Err(SanError::Illegal), "Chess960 {}", case.name);
        }
    }
}

// ============================================================================
// P4 & P5: Semantic Mainline, RAV Tree, Annotations, FEN/SetUp (`N05`, `N06`)
// ============================================================================

#[test]
fn p4_p5_replay_c01_c03_c06_g03_g06_fen_setup_and_g12_transposition() {
    let cfg = ReplayConfig::default();

    // C01
    let (recs_c01, rep_c01) = replay_pgn(C01_INPUT, &cfg);
    assert_eq!(recs_c01.len(), 2);
    assert!(rep_c01.diagnostics.is_empty());
    let (exp0, exp1) = c01_expected_semantics();
    assert_eq!(recs_c01[0].moves2_mainline, exp0.moves2_bytes);
    assert_eq!(
        recs_c01[0].final_board96_canonical,
        exp0.final_board96_canonical
    );
    assert_eq!(recs_c01[1].moves2_mainline, exp1.moves2_bytes);
    assert_eq!(
        recs_c01[1].final_board96_canonical,
        exp1.final_board96_canonical
    );

    // C03: mainline + RAV fork + branch comment attachment
    let (recs_c03, _) = replay_pgn(C03_INPUT, &cfg);
    let exp_c03 = c03_expected();
    assert_eq!(recs_c03.len(), 1);
    assert_eq!(recs_c03[0].moves2_mainline, exp_c03.mainline.moves2_bytes);
    assert_eq!(
        recs_c03[0].final_board96_canonical,
        exp_c03.mainline.final_board96_canonical
    );
    assert_eq!(recs_c03[0].variations.len(), 1);
    assert_eq!(
        recs_c03[0].variations[0].moves2_bytes,
        exp_c03.variation.moves2_bytes
    );
    assert_eq!(recs_c03[0].annotations.len(), 1);
    assert_eq!(
        recs_c03[0].annotations[0].point,
        exp_c03.branch_comment_attachment
    );
    assert_eq!(
        recs_c03[0].annotations[0].kind,
        AnnotationPayload::Comment("branch".into())
    );

    // C06
    let (recs_c06, _) = replay_pgn(C06_INPUT, &cfg);
    let exp_c06 = c06_expected();
    assert_eq!(recs_c06[0].moves2_mainline, exp_c06.moves2_bytes);
    assert_eq!(
        recs_c06[0].final_board96_canonical,
        exp_c06.final_board96_canonical
    );

    // G03: Depth-3 nested + sibling RAVs + all 3 AttachmentPoint variants
    let (recs_g03, _) = replay_pgn(G03_INPUT, &cfg);
    assert_eq!(recs_g03.len(), 1);
    assert_eq!(recs_g03[0].variations.len(), 4);
    assert!(
        recs_g03[0]
            .annotations
            .iter()
            .any(|a| matches!(a.point, AttachmentPoint::BeforeFirstMove))
    );
    assert!(
        recs_g03[0]
            .annotations
            .iter()
            .any(|a| matches!(a.point, AttachmentPoint::AfterMove { .. }))
    );
    assert!(
        recs_g03[0]
            .annotations
            .iter()
            .any(|a| matches!(a.point, AttachmentPoint::AfterBranch { .. }))
    );

    // G06: [FEN] without [SetUp "1"] -> Strict rejects; Tolerant recovers and plays Nb4
    let (recs_fen_s, rep_fen_s) = replay_pgn(G06_FEN_WITHOUT_SETUP_PGN, &cfg);
    assert!(recs_fen_s.is_empty());
    assert!(
        rep_fen_s
            .diagnostics
            .iter()
            .any(|d| d.kind == DiagnosticKind::FenWithoutSetUp)
    );

    let tol_cfg = ReplayConfig {
        parse_options: ParseOptions {
            parse_mode: ParseMode::Tolerant,
            ..ParseOptions::default()
        },
        ..ReplayConfig::default()
    };
    let (recs_fen_t, rep_fen_t) = replay_pgn(G06_FEN_WITHOUT_SETUP_PGN, &tol_cfg);
    assert_eq!(recs_fen_t.len(), 1);
    assert!(
        rep_fen_t
            .diagnostics
            .iter()
            .any(|d| d.kind == DiagnosticKind::FenWithoutSetUp)
    );
    assert_eq!(
        recs_fen_t[0].status,
        RecordStatus::RecoveredWithErrors(Some(GameTermination::Star))
    );
    assert_eq!(recs_fen_t[0].mainline.len(), 1);

    // G12: Transposition reaches identical Zobrist at ply 4
    let (recs_g12, _) = replay_pgn(G12_TRANSPOSITION_CORPUS, &cfg);
    assert_eq!(recs_g12.len(), 2);
    assert_eq!(
        recs_g12[0].mainline[3].board96_after[..73],
        recs_g12[1].mainline[3].board96_after[..73]
    );
}

// ============================================================================
// P6: PassthroughWriter & CanonicalWriter (`N07`, `G10`)
// ============================================================================

#[test]
fn p6_g10_passthrough_and_canonical_writer_match_golden() {
    let opts = ParseOptions::default();
    let (part, _) = scan_partition(G10_SOURCE_INPUT, &opts);
    assert_eq!(part.records.len(), 1);

    // Passthrough is byte-identical
    assert_eq!(
        PassthroughWriter::reconstruct_partition(G10_SOURCE_INPUT, &part),
        G10_SOURCE_INPUT
    );

    // CanonicalWriter produces exact frozen G10_CANONICAL_EXPECTED
    let writer = CanonicalWriter::new(CanonicalWriterConfig::default());
    let rec = &part.records[0];
    let slice = &G10_SOURCE_INPUT[rec.trimmed_range.start as usize..rec.trimmed_range.end as usize];
    let canonical = writer
        .format_record_bytes(
            slice,
            rec.trimmed_range.start,
            rec.id,
            &ReplayConfig::default(),
        )
        .unwrap();
    assert_eq!(canonical, G10_CANONICAL_EXPECTED);
}

// ============================================================================
// P7: Budgets (D-1 / D / D+1), Streaming Splits, Faults, Cancellation, Gzip/Zstd
// ============================================================================

#[test]
fn p7_all_eight_budget_dimensions_pass_d_minus_1_and_d_and_fail_d_plus_1() {
    for triplet in all_budget_triplets() {
        let opts = ParseOptions {
            budget: triplet.budget,
            ..ParseOptions::default()
        };

        let check = |bytes: &[u8]| -> Vec<DiagnosticKind> {
            match triplet.dimension {
                BudgetDimension::StreamBufferCapacity => {
                    let (_, rep) = scan_partition_reader(bytes, &opts);
                    rep.diagnostics.into_iter().map(|d| d.kind).collect()
                }
                BudgetDimension::TagNameBytes
                | BudgetDimension::TagValueBytes
                | BudgetDimension::MovesPerRecord => {
                    match lex_record(bytes, 0, Some(RecordId(0)), LexMode::Normalized, &opts) {
                        Ok(l) => l.diagnostics.into_iter().map(|d| d.kind).collect(),
                        Err(ds) => ds.into_iter().map(|d| d.kind).collect(),
                    }
                }
                _ => {
                    let (_, rep) = scan_partition(bytes, &opts);
                    rep.diagnostics.into_iter().map(|d| d.kind).collect()
                }
            }
        };

        let d_m1 = check(&triplet.under_d_minus_1);
        assert!(
            d_m1.is_empty(),
            "D-1 failed for {:?}: {d_m1:?}",
            triplet.dimension
        );
        let d_eq = check(&triplet.exact_d);
        assert!(
            d_eq.is_empty(),
            "D failed for {:?}: {d_eq:?}",
            triplet.dimension
        );
        let d_p1 = check(&triplet.over_d_plus_1);
        assert!(
            d_p1.contains(&DiagnosticKind::BudgetExceeded(triplet.dimension)),
            "D+1 for {:?} expected BudgetExceeded({:?}), got {d_p1:?}",
            triplet.dimension,
            triplet.dimension
        );
    }
}

#[test]
fn p7_streaming_splits_chunk_sizes_faults_cancellation_and_compressed_trailers() {
    let opts = ParseOptions::default();

    // Exhaustive 1-byte splits on C01 and C04 produce identical PartitionSummary to slice scan
    let (expected_c01, _) = scan_partition(C01_INPUT, &opts);
    for (split_at, _, _) in all_one_byte_splits(C01_INPUT) {
        let reader = ScheduledChunkReader::from_split(C01_INPUT, split_at);
        let (part, rep) = scan_partition_reader(reader, &opts);
        assert_eq!(part, expected_c01, "split at {split_at}");
        assert!(rep.decoder_verified);
    }

    // Required buffer sizes (64 B, 4096 B, 64 KiB) agree on C01
    for &buf_size in &REQUIRED_STREAM_BUFFER_SIZES {
        let stream_opts = ParseOptions {
            budget: pgnvault_core::ResourceBudget {
                stream_buffer_capacity: buf_size,
                ..Default::default()
            },
            ..Default::default()
        };
        let reader = FixedChunkReader::new(C01_INPUT, buf_size);
        let (part, rep) = scan_partition_reader(reader, &stream_opts);
        assert_eq!(part, expected_c01, "buf_size={buf_size}");
        assert!(rep.decoder_verified);
    }

    // Transient EINTR recovers; fatal UnexpectedEof fails cleanly
    let r_eintr = FaultInjectReader::new(C01_INPUT, 17, FaultKind::TransientInterruptedOnce);
    let (part_eintr, rep_eintr) = scan_partition_reader(r_eintr, &opts);
    assert_eq!(part_eintr, expected_c01);
    assert!(rep_eintr.decoder_verified);

    let r_eof = FaultInjectReader::new(C01_INPUT, 17, FaultKind::FatalUnexpectedEof);
    let (_, rep_eof) = scan_partition_reader(r_eof, &opts);
    assert!(!rep_eof.decoder_verified);
    assert!(
        rep_eof
            .diagnostics
            .iter()
            .any(|d| d.kind == DiagnosticKind::IoError)
    );

    // Cooperative CancelToken and observer ControlFlow::Break
    let token = CancelToken::new();
    let cancel_opts = ParseOptions {
        cancel: Some(token.clone()),
        budget: pgnvault_core::ResourceBudget {
            stream_buffer_capacity: 8,
            ..Default::default()
        },
        ..Default::default()
    };
    let cancel_reader = CancelAfterReader::new(C01_INPUT, 12, token);
    let (_, rep_cancel) = scan_partition_reader(cancel_reader, &cancel_opts);
    assert!(rep_cancel.cancelled);

    let mut seen = 0usize;
    let (_, rep_stop) = scan_partition_with_observer(C01_INPUT, &opts, |_| {
        seen += 1;
        ControlFlow::Break(())
    });
    assert_eq!(seen, 1);
    assert!(rep_stop.observer_stopped);
    assert_eq!(rep_stop.committed_records, 1);

    // Certified gzip: valid frame passes; truncated trailer fails certification
    let valid_gz = build_gzip_stored_frame(C06_INPUT);
    let (p_gz, rep_gz) = scan_gzip_stream(valid_gz.as_slice(), &opts);
    assert_eq!(p_gz.records.len(), 1);
    assert!(rep_gz.decoder_verified);

    let trunc_gz = build_truncated_gzip_trailer(C06_INPUT);
    let (_, rep_trunc_gz) = scan_gzip_stream(trunc_gz.as_slice(), &opts);
    assert!(!rep_trunc_gz.decoder_verified);
    assert!(
        rep_trunc_gz
            .diagnostics
            .iter()
            .any(|d| d.kind == DiagnosticKind::DecoderTruncatedOrCorrupt)
    );

    // Certified zstd raw frame: truncated checksum trailer fails certification
    let trunc_zstd = build_zstd_raw_frame_truncated_checksum(C06_INPUT);
    let (_, rep_trunc_zstd) = scan_zstd_raw_stream(trunc_zstd.as_slice(), &opts);
    assert!(!rep_trunc_zstd.decoder_verified);
    assert!(
        rep_trunc_zstd
            .diagnostics
            .iter()
            .any(|d| d.kind == DiagnosticKind::DecoderTruncatedOrCorrupt)
    );
}

// ============================================================================
// P8: Parallel Determinism across 1, 4, max workers (`N10`, `G11`)
// ============================================================================

#[test]
fn p8_g11_parallel_stats_and_replay_bit_identical_across_worker_counts() {
    let g11 = g11_irregular_parallel_corpus();
    let opts = ParseOptions::default();
    let replay_cfg = ReplayConfig {
        variant_mode: VariantMode::AutoFromTag,
        parse_options: opts.clone(),
        ..ReplayConfig::default()
    };

    let (base_part, _) = scan_partition(&g11, &opts);
    assert_eq!(base_part.records.len(), 4);

    let (seq_stats, _) = compute_stats(&g11, &opts);
    let (seq_replay, _) = replay_pgn(&g11, &replay_cfg);
    assert_eq!(seq_stats.records, 4);
    assert_eq!(seq_replay.len(), 4);

    let max_workers = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(4);

    for workers in [1usize, 4, max_workers] {
        // OneShot mode
        let cfg_one = ParallelConfig {
            mode: ParallelMode::OneShot,
            workers,
        };
        let (st_one, _) = parallel_stats(&g11, cfg_one, &opts, None);
        assert_eq!(st_one, seq_stats, "OneShot stats workers={workers}");

        let (rp_one, _) = parallel_replay(&g11, cfg_one, &replay_cfg, None);
        assert_eq!(rp_one, seq_replay, "OneShot replay workers={workers}");

        // Preindexed mode
        let cfg_pre = ParallelConfig {
            mode: ParallelMode::Preindexed,
            workers,
        };
        let (st_pre, _) = parallel_stats(&g11, cfg_pre, &opts, Some(&base_part));
        assert_eq!(st_pre, seq_stats, "Preindexed stats workers={workers}");

        let (rp_pre, _) = parallel_replay(&g11, cfg_pre, &replay_cfg, Some(&base_part));
        assert_eq!(rp_pre, seq_replay, "Preindexed replay workers={workers}");
    }
}
