#![forbid(unsafe_code)]

use gigachess::Board;
use gigachess::san::san_to_move;
use pgnvault_core::{
    CheckedTagPolicy, ChessBaseTagWriter, NativeEmissionError, NativePgnWriter, ParseOptions,
    PassthroughWriter, ReplayConfig, compute_stats, extract_record_tags, replay_pgn,
    scan_partition,
};

#[test]
fn checked_tag_writer_rejects_control_bytes_and_rolls_back_atomically() {
    let bad_values = [
        ("lf", "Alpha\nBeta"),
        ("crlf", "Alpha\r\nBeta"),
        ("cr", "Alpha\rBeta"),
        ("nul", "Alpha\0Beta"),
        ("bel", "Alpha\x07Beta"),
        ("bs", "Alpha\x08Beta"),
        ("vt", "Alpha\x0bBeta"),
        ("ff", "Alpha\x0cBeta"),
        ("esc", "Alpha\x1bBeta"),
        ("del", "Alpha\x7fBeta"),
        ("lf_blank_game", "Alpha\n\n1. d4 *"),
        (
            "crlf_header_inject",
            "Alpha\r\n[Event \"Forged\"]\r\n\r\n1. d4 *",
        ),
    ];

    for policy in [
        CheckedTagPolicy::ChessBaseChecked,
        CheckedTagPolicy::StrictCanonical,
    ] {
        for (label, bad) in bad_values {
            let mut out = b"[Event \"Prefix\"]\n".to_vec();
            let before = out.clone();
            let mut tags = ChessBaseTagWriter::new(&mut out);
            let err = tags
                .try_push_escaped_tag(b"[White \"", bad, policy)
                .expect_err(&format!("expected error for {label} under {policy:?}"));
            assert!(matches!(err, NativeEmissionError::InvalidTag(_)), "{err}");
            assert_eq!(
                tags.buffer().as_slice(),
                before.as_slice(),
                "partial bytes leaked for {label}"
            );

            let err_p = tags
                .try_push_player_tag(b"[Black \"", Some((bad, "A")), policy)
                .expect_err(&format!("expected player error for {label}"));
            assert!(matches!(err_p, NativeEmissionError::InvalidTag(_)));
            assert_eq!(tags.buffer().as_slice(), before.as_slice());

            let err_c = tags
                .try_push_tag_checked("Site", bad, b"\n", policy)
                .expect_err(&format!("expected checked error for {label}"));
            assert!(matches!(err_c, NativeEmissionError::InvalidTag(_)));
            assert_eq!(tags.buffer().as_slice(), before.as_slice());
        }
    }

    // Tab is rejected under StrictCanonical and accepted under ChessBaseChecked
    let mut out = Vec::new();
    let mut tags = ChessBaseTagWriter::new(&mut out);
    assert!(
        tags.try_push_escaped_tag(b"[Site \"", "A\tB", CheckedTagPolicy::StrictCanonical)
            .is_err()
    );
    assert!(tags.buffer().is_empty());
    tags.try_push_escaped_tag(b"[Site \"", "A\tB", CheckedTagPolicy::ChessBaseChecked)
        .unwrap();
    assert_eq!(out, b"[Site \"A\tB\"]\n");
}

#[test]
fn checked_raw_ascii_head_nl_and_utf8_boundaries_are_enforced() {
    let mut out = b"KEEP".to_vec();
    let before = out.clone();
    let mut tags = ChessBaseTagWriter::new(&mut out);

    // Invalid heads
    for bad_head in [
        &b""[..],
        &b"[Event"[..],
        &b"Event \""[..],
        &b"[Bad Name \""[..],
        &b"[Event\n \""[..],
        &b"[Event\0 \""[..],
    ] {
        assert!(
            tags.try_push_escaped_tag(bad_head, "Ok", CheckedTagPolicy::ChessBaseChecked)
                .is_err(),
            "bad head {:?}",
            bad_head
        );
        assert_eq!(tags.buffer().as_slice(), before.as_slice());
    }

    // Raw/ASCII tag rejects unescaped quotes or backslashes (including terminal backslash)
    for bad_raw in ["A\"B", "Alpha\\", "A\\B"] {
        assert!(
            tags.try_push_raw_tag(b"[Event \"", bad_raw, CheckedTagPolicy::ChessBaseChecked)
                .is_err()
        );
        assert!(
            tags.try_push_ascii_tag(
                b"[ECO \"",
                bad_raw.as_bytes(),
                CheckedTagPolicy::ChessBaseChecked
            )
            .is_err()
        );
        assert_eq!(tags.buffer().as_slice(), before.as_slice());
    }

    // Non-ASCII rejected by try_push_ascii_tag
    assert!(
        tags.try_push_ascii_tag(
            b"[ECO \"",
            "C78é".as_bytes(),
            CheckedTagPolicy::ChessBaseChecked
        )
        .is_err()
    );
    assert_eq!(tags.buffer().as_slice(), before.as_slice());

    // Invalid UTF-8 rejected by try_push_tag_bytes_checked
    assert!(
        tags.try_push_tag_bytes_checked(
            "Event",
            &[b'A', 0xff, b'B'],
            b"\n",
            CheckedTagPolicy::ChessBaseChecked
        )
        .is_err()
    );
    assert_eq!(tags.buffer().as_slice(), before.as_slice());

    // Invalid line endings rejected
    assert!(
        tags.try_push_tag_checked("Event", "Ok", b"\r", CheckedTagPolicy::StrictCanonical)
            .is_err()
    );
    assert_eq!(tags.buffer().as_slice(), before.as_slice());
}

#[test]
fn checked_tag_writer_roundtrips_terminal_and_interior_backslashes_quotes_brackets_unicode_and_apparent_tokens()
 {
    let mut out = Vec::new();
    {
        let mut tags = ChessBaseTagWriter::new(&mut out);
        tags.try_push_escaped_tag(
            b"[Event \"",
            "TerminalBackslash\\",
            CheckedTagPolicy::StrictCanonical,
        )
        .unwrap();
        tags.try_push_escaped_tag(
            b"[Site \"",
            "Interior\\Slash \"Quoted\" 1-0 [Event \"Fake\"] 1. d4 *",
            CheckedTagPolicy::StrictCanonical,
        )
        .unwrap();
        tags.try_push_player_tag(
            b"[White \"",
            Some(("Streltsov\\", "Alexey")),
            CheckedTagPolicy::StrictCanonical,
        )
        .unwrap();
        tags.try_push_player_tag(
            b"[Black \"",
            Some(("Олег", "A")),
            CheckedTagPolicy::ChessBaseChecked,
        )
        .unwrap();
        tags.try_push_tag_checked(
            "Annotator",
            "שחמט \u{e028}f3 [R1]",
            b"\n",
            CheckedTagPolicy::ChessBaseChecked,
        )
        .unwrap();
        tags.try_push_raw_tag(b"[Result \"", "1-0", CheckedTagPolicy::StrictCanonical)
            .unwrap();
        tags.finish_tags();
    }

    let mut writer = NativePgnWriter::new();
    let mut b = Board::startpos();
    let mut sink = writer.begin_fused_movetext(&mut out);
    for san in ["e4", "e5", "Nf3", "Nc6"] {
        let mv = san_to_move(&b, san).unwrap();
        sink.on_move_before(&b, mv);
        b.play(mv).unwrap();
        sink.on_move_after(&b);
    }
    sink.finish().unwrap();
    NativePgnWriter::finish_result_bytes(&mut out, "1-0");

    // Must parse as exactly 1 record with 0 errors in structural, stats, tag extraction, and legal replay
    let (stats, rep) = compute_stats(&out, &ParseOptions::default());
    assert_eq!(stats.records, 1);
    assert_eq!(rep.error_records, 0);

    let (part, scan_rep) = scan_partition(&out, &ParseOptions::default());
    assert_eq!(scan_rep.error_records, 0);
    assert_eq!(part.records.len(), 1);
    assert_eq!(PassthroughWriter::reconstruct_partition(&out, &part), out);

    let rec_slice = &out
        [part.records[0].trimmed_range.start as usize..part.records[0].trimmed_range.end as usize];
    let (extracted, tag_diags, had_err) = extract_record_tags(
        rec_slice,
        0,
        Some(part.records[0].id),
        &ParseOptions::default(),
    )
    .unwrap();
    assert!(!had_err && tag_diags.is_empty());
    assert_eq!(extracted[0].value, "TerminalBackslash\\");
    assert_eq!(
        extracted[1].value,
        "Interior\\Slash \"Quoted\" 1-0 [Event \"Fake\"] 1. d4 *"
    );
    assert_eq!(extracted[2].value, "Streltsov\\, Alexey");
    assert_eq!(extracted[3].value, "Олег, A.");
    assert_eq!(extracted[4].value, "שחמט Nf3 \\[R1\\]");

    let (games, replay_rep) = replay_pgn(&out, &ReplayConfig::default());
    assert_eq!(replay_rep.error_records, 0);
    assert_eq!(games.len(), 1);
    assert_eq!(games[0].mainline.len(), 4);
}

#[test]
fn untouched_passthrough_preserves_malformed_source_bytes_verbatim() {
    let raw = b"[Event \"Has\nNewline\"]\n[Result \"*\"]\n\n1. e4 *\n";
    let (part, _rep) = scan_partition(raw, &ParseOptions::default());
    assert_eq!(PassthroughWriter::reconstruct_partition(raw, &part), raw);
}

#[test]
fn checked_tag_writer_worker_parity_matches_single_thread() {
    let render_chunk = |start: u32, end: u32| -> Vec<u8> {
        let mut writer = NativePgnWriter::new();
        let mut out = Vec::new();
        for id in start..end {
            let mut tags = ChessBaseTagWriter::new(&mut out);
            let event = format!("Event {id} \\ \"Q\" [R{id}]\\");
            tags.try_push_escaped_tag(b"[Event \"", &event, CheckedTagPolicy::ChessBaseChecked)
                .unwrap();
            tags.try_push_player_tag(
                b"[White \"",
                Some(("Player\\", "A")),
                CheckedTagPolicy::ChessBaseChecked,
            )
            .unwrap();
            tags.try_push_raw_tag(b"[Result \"", "*", CheckedTagPolicy::ChessBaseChecked)
                .unwrap();
            tags.finish_tags();
            let mut b = Board::startpos();
            let mut sink = writer.begin_fused_movetext(&mut out);
            for san in ["e4", "e5"] {
                let mv = san_to_move(&b, san).unwrap();
                sink.on_move_before(&b, mv);
                b.play(mv).unwrap();
                sink.on_move_after(&b);
            }
            sink.finish().unwrap();
            NativePgnWriter::finish_result_bytes(&mut out, "*");
        }
        out
    };

    let expected = render_chunk(0, 64);
    let handles: Vec<_> = (0..4)
        .map(|w| std::thread::spawn(move || render_chunk(w * 16, (w + 1) * 16)))
        .collect();
    let mut combined = Vec::new();
    for h in handles {
        combined.extend_from_slice(&h.join().unwrap());
    }
    assert_eq!(combined, expected);
}
