use pgnvault_core::lex::{BorrowedLexEvent, lex_record, visit_record_normalized};
use pgnvault_core::policy::LexMode;
use pgnvault_core::{ParseMode, ParseOptions};
#[test]
#[allow(clippy::collapsible_if)]
fn malformed_delimiter_never_emits_empty_san_or_burns_move_budget() {
    let mut failures = 0;
    for bytes in [
        b"1. e4 (1. d4 *".as_slice(),
        b"1. e4 ] *",
        b"1. e4 } *",
        b"1. e4 \" *",
    ] {
        for parse_mode in [ParseMode::Strict, ParseMode::Tolerant] {
            let mut o = ParseOptions {
                parse_mode,
                ..ParseOptions::default()
            };
            o.budget.max_moves_per_record = 8;
            let r = lex_record(bytes, 0, None, LexMode::Raw, &o);
            let mut d = vec![];
            let mut empty = 0;
            let mut total = 0;
            let br = visit_record_normalized::<(), _>(bytes, 0, None, &o, &mut d, |ev, _| {
                total += 1;
                if let BorrowedLexEvent::San { text, .. } = ev {
                    if text.is_empty() {
                        empty += 1;
                    }
                }
                Ok(())
            });
            if empty > 0
                || d.iter().any(|x| {
                    matches!(
                        x.kind,
                        pgnvault_core::policy::DiagnosticKind::BudgetExceeded(_)
                    )
                })
            {
                failures += 1;
            }
            println!(
                "input={:?} mode={parse_mode:?} owned={:?}, borrowed={br:?} events={total} empty_san={empty} diagnostics={d:?}",
                String::from_utf8_lossy(bytes),
                r.as_ref().err()
            );
        }
    }
    assert_eq!(
        failures, 0,
        "malformed delimiters must advance or emit syntax errors, not empty SAN/budget errors"
    );
}

use std::io::{Cursor, Read};
use std::ops::ControlFlow;

use pgnvault_core::lex::LexEvent;
use pgnvault_core::policy::{CancelToken, DiagnosticKind, GameTermination, RecordId, RecordStatus};
use pgnvault_core::replay::{ReplayConfig, replay_pgn};
use pgnvault_core::scan::scan_partition;
use pgnvault_core::stream_visit::{PgnVisitor, visit_pgn_bytes, visit_pgn_reader};

struct ChunkReader<'a> {
    data: &'a [u8],
    pos: usize,
    chunk: usize,
}

impl Read for ChunkReader<'_> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        if self.pos >= self.data.len() {
            return Ok(0);
        }
        let n = (self.data.len() - self.pos).min(self.chunk).min(buf.len());
        buf[..n].copy_from_slice(&self.data[self.pos..self.pos + n]);
        self.pos += n;
        Ok(n)
    }
}

#[derive(Default)]
struct RecordingVisitor {
    sans: Vec<Vec<u8>>,
    statuses: Vec<RecordStatus>,
    rav_starts: usize,
    rav_ends: usize,
}

impl PgnVisitor for RecordingVisitor {
    fn wants_variations(&self) -> bool {
        true
    }
    fn san(&mut self, san: &[u8], _sym_nag: Option<u8>) -> ControlFlow<()> {
        self.sans.push(san.to_vec());
        ControlFlow::Continue(())
    }
    fn begin_variation(&mut self) -> ControlFlow<()> {
        self.rav_starts += 1;
        ControlFlow::Continue(())
    }
    fn end_variation(&mut self) -> ControlFlow<()> {
        self.rav_ends += 1;
        ControlFlow::Continue(())
    }
    fn end_game(&mut self, _id: RecordId, status: RecordStatus) -> ControlFlow<()> {
        self.statuses.push(status);
        ControlFlow::Continue(())
    }
}

#[test]
#[allow(clippy::collapsible_if)]
fn rav_termination_tokens_balanced_and_unbalanced_strict_and_tolerant() {
    let balanced_cases: &[(&[u8], GameTermination)] = &[
        (b"1. e4 (1. d4 *) e5 1-0", GameTermination::WhiteWins),
        (b"1. e4 (1. d4 1-0) e5 0-1", GameTermination::BlackWins),
        (b"1. e4 (1. d4 0-1) e5 1/2-1/2", GameTermination::Draw),
        (
            b"1. e4 (1. d4 (1. c4 1/2-1/2) *) e5 *",
            GameTermination::Star,
        ),
    ];

    for (bytes, expected_term) in balanced_cases {
        for mode in [ParseMode::Strict, ParseMode::Tolerant] {
            let mut opts = ParseOptions {
                parse_mode: mode,
                ..ParseOptions::default()
            };
            opts.budget.max_moves_per_record = 4;

            for lex_mode in [LexMode::Raw, LexMode::Normalized] {
                let lexed = lex_record(bytes, 0, None, lex_mode, &opts)
                    .expect("balanced RAV with inner termination must succeed");
                assert!(!lexed.had_error);
                assert!(lexed.diagnostics.is_empty());
                assert!(
                    lexed
                        .events
                        .iter()
                        .all(|ev| !matches!(ev, LexEvent::San { text, .. } if text.is_empty()))
                );
                assert!(lexed.events.iter().any(|ev| matches!(
                    ev,
                    LexEvent::Result { marker, .. } if *marker == *expected_term
                )));
            }

            let mut diags = Vec::new();
            let mut borrowed_sans = Vec::new();
            let mut borrowed_result = None;
            let had_err =
                visit_record_normalized::<(), _>(bytes, 0, None, &opts, &mut diags, |ev, _| {
                    match ev {
                        BorrowedLexEvent::San { text, .. } => {
                            assert!(!text.is_empty());
                            borrowed_sans.push(text.into_owned());
                        }
                        BorrowedLexEvent::Result { marker, .. } => {
                            borrowed_result = Some(marker);
                        }
                        _ => {}
                    }
                    Ok(())
                })
                .expect("borrowed balanced RAV must succeed");
            assert!(!had_err);
            assert!(diags.is_empty());
            assert_eq!(borrowed_result, Some(*expected_term));
            assert!(borrowed_sans.len() <= 4);

            // Streaming parity across chunk sizes
            for chunk in [1usize, 3, 7, 64] {
                let mut v = RecordingVisitor::default();
                let rep = visit_pgn_reader(
                    ChunkReader {
                        data: bytes,
                        pos: 0,
                        chunk,
                    },
                    &opts,
                    &mut v,
                )
                .unwrap();
                assert!(rep.decoder_verified);
                assert_eq!(rep.error_records, 0);
                assert_eq!(v.statuses, vec![RecordStatus::Terminated(*expected_term)]);
                assert!(v.sans.iter().all(|s| !s.is_empty()));
            }
        }
    }

    // Unbalanced RAV containing termination tokens:
    // Strict -> Err(UnclosedVariation), Tolerant -> Ok(had_error = true, UnclosedVariation),
    // never empty SAN and never BudgetExceeded(MovesPerRecord).
    for bytes in [
        b"1. e4 (1. d4 *".as_slice(),
        b"1. e4 (1. d4 1-0",
        b"1. e4 (1. d4 (1. c4 1/2-1/2)",
        b"1. e4 (1. d4 0-1",
    ] {
        let mut strict_opts = ParseOptions {
            parse_mode: ParseMode::Strict,
            ..ParseOptions::default()
        };
        strict_opts.budget.max_moves_per_record = 4;

        let err_owned = lex_record(bytes, 0, None, LexMode::Normalized, &strict_opts).unwrap_err();
        assert!(
            err_owned
                .iter()
                .any(|d| d.kind == DiagnosticKind::UnclosedVariation),
            "expected UnclosedVariation for {:?}",
            String::from_utf8_lossy(bytes)
        );
        assert!(
            !err_owned
                .iter()
                .any(|d| matches!(d.kind, DiagnosticKind::BudgetExceeded(_)))
        );

        let mut b_diags = Vec::new();
        let b_res = visit_record_normalized::<(), _>(
            bytes,
            0,
            None,
            &strict_opts,
            &mut b_diags,
            |ev, _| {
                if let BorrowedLexEvent::San { text, .. } = ev {
                    assert!(!text.is_empty());
                }
                Ok(())
            },
        );
        assert!(b_res.is_err());
        assert!(
            b_diags
                .iter()
                .any(|d| d.kind == DiagnosticKind::UnclosedVariation)
        );

        let mut tol_opts = ParseOptions {
            parse_mode: ParseMode::Tolerant,
            ..ParseOptions::default()
        };
        tol_opts.budget.max_moves_per_record = 4;
        let ok_owned = lex_record(bytes, 0, None, LexMode::Raw, &tol_opts).unwrap();
        assert!(ok_owned.had_error);
        assert!(
            ok_owned
                .diagnostics
                .iter()
                .any(|d| d.kind == DiagnosticKind::UnclosedVariation)
        );
        assert!(
            ok_owned
                .events
                .iter()
                .all(|ev| !matches!(ev, LexEvent::San { text, .. } if text.is_empty()))
        );

        let mut tb_diags = Vec::new();
        let tb_had_err =
            visit_record_normalized::<(), _>(bytes, 0, None, &tol_opts, &mut tb_diags, |ev, _| {
                if let BorrowedLexEvent::San { text, .. } = ev {
                    assert!(!text.is_empty());
                }
                Ok(())
            })
            .unwrap();
        assert!(tb_had_err);
        assert!(
            tb_diags
                .iter()
                .any(|d| d.kind == DiagnosticKind::UnclosedVariation)
        );

        // Streaming check on unbalanced RAV
        let mut sv = RecordingVisitor::default();
        let srep = visit_pgn_bytes(bytes, &tol_opts, &mut sv);
        assert!(
            srep.diagnostics
                .iter()
                .any(|d| d.kind == DiagnosticKind::UnclosedVariation)
        );
        assert!(sv.sans.iter().all(|s| !s.is_empty()));
    }
}

#[test]
#[allow(clippy::collapsible_if)]
fn malformed_delimiters_owned_borrowed_streaming_and_replay() {
    let cases: &[(&[u8], DiagnosticKind)] = &[
        (b"1. e4 ] *", DiagnosticKind::UnexpectedDelimiter),
        (b"1. e4 } *", DiagnosticKind::UnexpectedDelimiter),
        (b"1. e4 \" *", DiagnosticKind::UnexpectedDelimiter),
        (b"1. e4 ] } \" *", DiagnosticKind::UnexpectedDelimiter),
        (b"1. e4 ) *", DiagnosticKind::UnexpectedVariationClose),
    ];

    for (bytes, expected_kind) in cases {
        // Strict: owned, borrowed, streaming, and replay all fail with the exact syntax diagnostic
        let mut strict_opts = ParseOptions {
            parse_mode: ParseMode::Strict,
            ..ParseOptions::default()
        };
        strict_opts.budget.max_moves_per_record = 4;

        for lex_mode in [LexMode::Raw, LexMode::Normalized] {
            let err = lex_record(bytes, 0, None, lex_mode, &strict_opts).unwrap_err();
            assert!(
                err.iter().any(|d| d.kind == *expected_kind),
                "owned strict {lex_mode:?} expected {expected_kind:?}, got {err:?}"
            );
            assert!(
                !err.iter()
                    .any(|d| matches!(d.kind, DiagnosticKind::BudgetExceeded(_)))
            );
        }

        let mut b_diags = Vec::new();
        let b_res = visit_record_normalized::<(), _>(
            bytes,
            0,
            None,
            &strict_opts,
            &mut b_diags,
            |ev, _| {
                if let BorrowedLexEvent::San { text, .. } = ev {
                    assert!(!text.is_empty());
                }
                Ok(())
            },
        );
        assert!(b_res.is_err());
        assert!(b_diags.iter().any(|d| d.kind == *expected_kind));
        assert!(
            !b_diags
                .iter()
                .any(|d| matches!(d.kind, DiagnosticKind::BudgetExceeded(_)))
        );

        let mut sv_strict = RecordingVisitor::default();
        let srep_strict = visit_pgn_bytes(bytes, &strict_opts, &mut sv_strict);
        assert_eq!(srep_strict.error_records, 1);
        assert!(!srep_strict.decoder_verified);
        assert!(sv_strict.sans.iter().all(|s| !s.is_empty()));

        // Tolerant: owned, borrowed, streaming, scan_partition, and replay all advance cleanly
        let mut tol_opts = ParseOptions {
            parse_mode: ParseMode::Tolerant,
            ..ParseOptions::default()
        };
        tol_opts.budget.max_moves_per_record = 4;

        let ok_owned = lex_record(bytes, 0, None, LexMode::Normalized, &tol_opts).unwrap();
        assert!(ok_owned.had_error);
        assert!(
            ok_owned
                .diagnostics
                .iter()
                .any(|d| d.kind == *expected_kind)
        );
        let owned_sans: Vec<&str> = ok_owned
            .events
            .iter()
            .filter_map(|e| match e {
                LexEvent::San { text, .. } => Some(text.as_str()),
                _ => None,
            })
            .collect();
        assert_eq!(owned_sans, vec!["e4"]);

        let mut tb_diags = Vec::new();
        let mut tb_sans = Vec::new();
        let tb_had_err =
            visit_record_normalized::<(), _>(bytes, 0, None, &tol_opts, &mut tb_diags, |ev, _| {
                if let BorrowedLexEvent::San { text, .. } = ev {
                    assert!(!text.is_empty());
                    tb_sans.push(text.into_owned());
                }
                Ok(())
            })
            .unwrap();
        assert!(tb_had_err);
        assert!(tb_diags.iter().any(|d| d.kind == *expected_kind));
        assert_eq!(tb_sans, vec!["e4"]);

        for chunk in [1usize, 2, 5, 64] {
            let mut sv = RecordingVisitor::default();
            let srep = visit_pgn_reader(
                ChunkReader {
                    data: bytes,
                    pos: 0,
                    chunk,
                },
                &tol_opts,
                &mut sv,
            )
            .unwrap();
            assert!(srep.decoder_verified);
            assert_eq!(sv.sans, vec![b"e4".to_vec()]);
            assert_eq!(
                sv.statuses,
                vec![RecordStatus::RecoveredWithErrors(Some(
                    GameTermination::Star
                ))]
            );
        }

        let part = scan_partition(bytes, &tol_opts);
        assert_eq!(part.0.records.len(), 1);

        let rcfg = ReplayConfig {
            parse_options: tol_opts.clone(),
            ..ReplayConfig::default()
        };
        let (games, cov) = replay_pgn(bytes, &rcfg);
        assert_eq!(games.len(), 1);
        assert_eq!(games[0].mainline.len(), 1);
        assert!(cov.diagnostics.iter().any(|d| d.kind == *expected_kind));
    }
}

#[test]
#[allow(clippy::collapsible_if)]
fn cancellation_honored_in_lex_record_visit_record_normalized_and_streaming() {
    let bytes = b"1. e4 e5 2. Nf3 Nc6 *";

    // Pre-cancelled token
    let cancel = CancelToken::new();
    cancel.cancel();
    let opts = ParseOptions {
        cancel: Some(cancel.clone()),
        ..ParseOptions::default()
    };

    let err_owned = lex_record(bytes, 0, None, LexMode::Normalized, &opts).unwrap_err();
    assert_eq!(err_owned.len(), 1);
    assert_eq!(err_owned[0].kind, DiagnosticKind::Cancelled);

    let mut b_diags = Vec::new();
    let b_res = visit_record_normalized::<(), _>(bytes, 0, None, &opts, &mut b_diags, |_, _| {
        panic!("callback must not run when already cancelled");
    });
    assert!(matches!(b_res, Err(Err(()))));
    assert_eq!(b_diags.len(), 1);
    assert_eq!(b_diags[0].kind, DiagnosticKind::Cancelled);

    let mut sv = RecordingVisitor::default();
    let srep = visit_pgn_reader(Cursor::new(bytes), &opts, &mut sv).unwrap();
    assert!(srep.cancelled);
    assert!(sv.sans.is_empty());

    // Mid-record cancellation from callback
    let mid_cancel = CancelToken::new();
    let mid_opts = ParseOptions {
        cancel: Some(mid_cancel.clone()),
        ..ParseOptions::default()
    };
    let mut mid_diags = Vec::new();
    let mut seen = 0usize;
    let mid_res =
        visit_record_normalized::<(), _>(bytes, 0, None, &mid_opts, &mut mid_diags, |ev, _| {
            if matches!(ev, BorrowedLexEvent::San { .. }) {
                seen += 1;
                if seen == 2 {
                    mid_cancel.cancel();
                }
            }
            Ok(())
        });
    assert!(matches!(mid_res, Err(Err(()))));
    assert_eq!(seen, 2);
    assert!(
        mid_diags
            .iter()
            .any(|d| d.kind == DiagnosticKind::Cancelled)
    );
}
