#[path="scanner.rs"] mod scanner;
use std::ops::Range;
fn check(b: &[u8], expected: &[Range<usize>]) {
    assert_eq!(scanner::ranges::<false>(b).unwrap(), expected);
    assert_eq!(scanner::ranges::<true>(b).unwrap(), expected);
    assert_eq!(scanner::ranges_bulk(b).unwrap(), expected);
    assert_eq!(scanner::ranges_simd(b).unwrap(), expected);
}
#[test]
fn results_and_trivia() {
    for a in ["*", "1-0", "0-1", "1/2-1/2"] {
        for sep in [" ", "\n", "\r\n", "\n\n", " { gap }\n", "\n% gap {\n"] {
            let g1=format!("[Event \"{a} {{ \\\"quote\\\"\"]\n1. e4 {a}");
            let g2="1. d4 (1. e4 {hidden *} e5) d5 *";
            let input=format!("{g1}{sep}{g2}");
            check(input.as_bytes(), &[0..g1.len(),g1.len()+sep.len()..input.len()]);
        }
    }
}
#[test]
fn exact_tokens() {
    for s in ["a1-0", "1-0x", "x1/2-1/2", "0-10"] {
        let input=format!("1. {s} *");
        check(input.as_bytes(), &[0..input.len()]);
    }
}
#[test]
fn escapes_and_errors() {
    for (b,kind) in [
        ("[Event \"bad", "unclosed string"), ("[Event \"A\"", "unclosed tag"),
        ("1. e4 {bad", "unclosed comment"), ("1. e4 (1. d4 *", "unclosed variation"),
        ("1. e4 ) *", "unmatched variation close"), ("1. e4", "missing game termination"),
        ("1. e4 [Event \"A\"] *", "tag after movetext"),
    ] {
        for err in [scanner::ranges::<false>(b.as_bytes()).unwrap_err(),scanner::ranges::<true>(b.as_bytes()).unwrap_err(),scanner::ranges_bulk(b.as_bytes()).unwrap_err(),scanner::ranges_simd(b.as_bytes()).unwrap_err()] {
            assert_eq!(err.kind,kind);
        }
    }
}
#[test]
fn long_strings_and_comments() {
    for n in 0..128 {
        let g=format!("[Event \"{}\\\"x\"]\n1. e4 {{{}}} e5 *","A".repeat(n),"c".repeat(n));
        check(g.as_bytes(), &[0..g.len()]);
    }
}

#[test]
fn differential_generated_boundaries() {
    let tokens: &[&[u8]] = &[b"1",b"0",b"1-0",b"0-1",b"1/2-1/2",b"*",b"e4",b".",b"$",b" ",b"\n",b"%",b";",b"{",b"}",b"(",b")",b"[",b"]",b"\r",b"x1-0",b"1-0x",b"\""];
    let mut state=0x123456789abcdef0u64;
    for _ in 0..20_000 {
        let mut input=Vec::new();
        for _ in 0..12 {
            state^=state<<13;state^=state>>7;state^=state<<17;
            input.extend_from_slice(tokens[state as usize % tokens.len()]);
        }
        assert_eq!(scanner::ranges_bulk(&input),scanner::ranges_simd(&input),"{:?}",String::from_utf8_lossy(&input));
        assert_eq!(scanner::ranges::<true>(&input),scanner::ranges_bulk(&input),"{:?}",String::from_utf8_lossy(&input));
    }
}
