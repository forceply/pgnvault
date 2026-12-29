#![forbid(unsafe_code)]

use pgnvault_core::{
    CheckedTagPolicy, ChessBaseTagWriter, NativeEmissionError, NativePgnWriter, ParseOptions,
    ReplayConfig, compute_stats, extract_record_tags, replay_pgn, scan_partition,
};

fn styled(value: &str) -> String {
    let mut out = String::new();
    for c in value.chars() {
        match c {
            '[' | ']' => {
                out.push('\\');
                out.push(c);
            }
            '\u{e024}' => out.push('K'),
            '\u{e025}' => out.push('Q'),
            '\u{e026}' => out.push('R'),
            '\u{e027}' => out.push('B'),
            '\u{e028}' => out.push('N'),
            '\u{e029}' => out.push('P'),
            _ => out.push(c),
        }
    }
    out
}

fn complete(mut bytes: Vec<u8>) -> Vec<u8> {
    bytes.extend_from_slice(b"[Result \"*\"]\n\n1. e4 *\n\n");
    bytes
}

fn decoded(bytes: &[u8]) -> Option<String> {
    let (part, report) = scan_partition(bytes, &ParseOptions::default());
    if report.error_records != 0 || part.records.len() != 1 {
        return None;
    }
    let (tags, diagnostics, had_err) =
        extract_record_tags(bytes, 0, None, &ParseOptions::default()).ok()?;
    if had_err
        || !diagnostics.is_empty()
        || tags.len() != 2
        || tags[1].name != "Result"
        || tags[1].value != "*"
    {
        return None;
    }
    Some(tags[0].value.clone())
}

fn verify(value: &str) {
    let expected = styled(value);
    let mut legacy = Vec::new();
    ChessBaseTagWriter::new(&mut legacy).push_escaped_tag(b"[Event \"", value);
    let legacy = complete(legacy);
    let mut checked = Vec::new();
    ChessBaseTagWriter::new(&mut checked)
        .try_push_legacy_escaped_tag(b"[Event \"", value)
        .unwrap();
    let checked = complete(checked);
    assert_eq!(
        decoded(&checked).as_ref(),
        Some(&expected),
        "{value:?}: {}",
        String::from_utf8_lossy(&checked)
    );
    if decoded(&legacy).as_ref() == Some(&expected) {
        assert_eq!(checked, legacy, "valid historical bytes changed: {value:?}");
    }
}

#[test]
fn exhaustive_short_values_and_long_runs_preserve_valid_bytes() {
    let alphabet = ['A', '\\', '"', '[', ']', '\t', 'é', '\u{e028}'];
    for len in 0..=5 {
        for mut n in 0..alphabet.len().pow(len) {
            let mut value = String::new();
            for _ in 0..len {
                value.push(alphabet[n % alphabet.len()]);
                n /= alphabet.len();
            }
            verify(&value);
        }
    }
    for n in 0..=256 {
        for suffix in ["", "A", "\\", "\"", "[", "]", "é", "\u{e024}"] {
            verify(&format!("x{}{suffix}", "\\".repeat(n)));
        }
    }
    let mut state = 0xabcdef1234567890u64;
    for _ in 0..4096 {
        let mut value = String::new();
        for _ in 0..(state as usize % 128) {
            state = state.wrapping_mul(6364136223846793005).wrapping_add(1);
            value.push(alphabet[(state >> 32) as usize % alphabet.len()]);
        }
        state = state.wrapping_add(1);
        verify(&value);
    }
}

#[test]
fn golden_values_and_player_join_boundaries() {
    let mut bytes = Vec::new();
    ChessBaseTagWriter::new(&mut bytes)
        .try_push_legacy_escaped_tag(b"[Event \"", r"Staunton\Owen")
        .unwrap();
    assert_eq!(bytes, b"[Event \"Staunton\\Owen\"]\n");
    for (last, first) in [
        ("Name\\", "A"),
        ("Name\\", ""),
        ("Name\\\\", "A"),
        ("Name\\[", "B"),
        ("Name", "First\\"),
        ("Name", "X\\\""),
        ("", ""),
        ("", "A"),
        ("השם\\", "\u{e024}"),
    ] {
        let mut old = Vec::new();
        ChessBaseTagWriter::new(&mut old).push_player_tag(b"[White \"", Some((last, first)));
        let old = complete(old);
        let mut new = Vec::new();
        ChessBaseTagWriter::new(&mut new)
            .try_push_legacy_player_tag(b"[White \"", Some((last, first)))
            .unwrap();
        let new = complete(new);
        let expected = if first.is_empty() {
            if last.is_empty() {
                "?".into()
            } else {
                styled(last)
            }
        } else {
            let dot = if (1..=2).contains(&first.len())
                && !first.trim().is_empty()
                && first
                    .trim()
                    .bytes()
                    .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit())
            {
                "."
            } else {
                ""
            };
            format!("{}, {}{dot}", styled(last), styled(first))
        };
        assert_eq!(decoded(&new).as_ref(), Some(&expected));
        if decoded(&old).as_ref() == Some(&expected) {
            assert_eq!(old, new);
        }
        let (games, report) = replay_pgn(&new, &ReplayConfig::default());
        assert_eq!(report.error_records, 0);
        assert_eq!(games[0].mainline.len(), 1);
    }
}

#[test]
fn byte_api_control_errors_are_atomic_for_whole_game() {
    let mut writer = NativePgnWriter::new();
    let prefix = b"[Result \"*\"]\n\n*\n\n";
    let mut out = prefix.to_vec();
    for b in (0..=31).chain([127]).filter(|b| *b != 9) {
        let v = [b'A', b, b'B'];
        let res = writer.write_atomic_to(&mut out, |_, scratch| {
            let mut w = ChessBaseTagWriter::new(scratch);
            w.try_push_legacy_escaped_tag(b"[Event \"", r"Staunton\Owen")?;
            w.try_push_legacy_tag_bytes_checked("Site", &v, b"\r\n")?;
            Ok::<_, NativeEmissionError>(())
        });
        assert!(matches!(res, Err(NativeEmissionError::InvalidTag(_))));
        assert_eq!(out, prefix);
    }
    let res = writer.write_atomic_to(&mut out, |_, scratch| {
        let mut w = ChessBaseTagWriter::new(scratch);
        w.try_push_legacy_tag_bytes_checked("Event", b"bad\xff", b"\n")
    });
    assert!(matches!(res, Err(NativeEmissionError::InvalidTag(_))));
    assert_eq!(out, prefix);
    writer
        .write_atomic_to(&mut out, |_, scratch| {
            let mut w = ChessBaseTagWriter::new(scratch);
            w.try_push_legacy_tag_bytes_checked("Event", b"A\\B\tC", b"\r\n")?;
            w.try_push_raw_tag(b"[Result \"", "*", CheckedTagPolicy::ChessBaseChecked)?;
            w.finish_tags();
            scratch.extend_from_slice(b"*\n\n");
            Ok::<_, NativeEmissionError>(())
        })
        .unwrap();
    let (stats, report) = compute_stats(&out, &ParseOptions::default());
    assert_eq!(stats.records, 2);
    assert_eq!(report.error_records, 0);
}

#[test]
fn canonical_reparse_retains_decoded_style_and_legacy_api_boundaries() {
    use pgnvault_core::{CanonicalWriter, CanonicalWriterConfig, PassthroughWriter};
    for value in [
        r"Staunton\Owen",
        r"Terminal\",
        r#"A\"B"#,
        r"A\\B",
        r"Match \[R1]",
        "שחמט \u{e028}f3",
        "[Event \"Fake\"] 1. d4 0-1",
    ] {
        let mut bytes = Vec::new();
        ChessBaseTagWriter::new(&mut bytes)
            .try_push_legacy_tag_checked("Event", value, b"\r\n")
            .unwrap();
        let bytes = complete(bytes);
        let (part, report) = scan_partition(&bytes, &ParseOptions::default());
        assert_eq!(report.error_records, 0);
        assert_eq!(part.records.len(), 1);
        assert_eq!(
            PassthroughWriter::reconstruct_partition(&bytes, &part),
            bytes
        );
        let canonical = CanonicalWriter::new(CanonicalWriterConfig::default())
            .format_record_bytes(&bytes, 0, part.records[0].id, &ReplayConfig::default())
            .unwrap();
        assert_eq!(decoded(&canonical), Some(styled(value)));
        let (a, ar) = replay_pgn(&bytes, &ReplayConfig::default());
        let (b, br) = replay_pgn(&canonical, &ReplayConfig::default());
        assert_eq!(ar.error_records, 0);
        assert_eq!(br.error_records, 0);
        assert_eq!(a[0].mainline, b[0].mainline);
    }
    let mut bytes = b"KEEP".to_vec();
    let mut w = ChessBaseTagWriter::new(&mut bytes);
    for h in [&b"bad"[..], b"[Bad Name \"", b"[Event\n \"", b"[Event\0 \""] {
        assert!(w.try_push_legacy_escaped_tag(h, "ok").is_err());
        assert_eq!(w.buffer(), b"KEEP");
    }
    for (name, nl) in [
        ("Bad Name", &b"\n"[..]),
        ("Event", b"\r"),
        ("Event", b"\n\n"),
    ] {
        assert!(w.try_push_legacy_tag_checked(name, "ok", nl).is_err());
        assert_eq!(w.buffer(), b"KEEP");
    }
    for player in [("Good", "bad\nname"), ("bad\0name", "A")] {
        assert!(
            w.try_push_legacy_player_tag(b"[White \"", Some(player))
                .is_err()
        );
        assert_eq!(w.buffer(), b"KEEP");
    }
}
