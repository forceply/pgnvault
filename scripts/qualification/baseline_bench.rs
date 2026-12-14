// Standalone baseline harness; split.rs is supplied from the pinned CBVault release.
#![allow(dead_code)]
#[path = "split.rs"]
mod split;
use std::{hint::black_box, time::Instant};

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let io = Instant::now();
    let data = std::fs::read(&a[1]).unwrap();
    let read_ns = io.elapsed().as_nanos();
    let expected = std::fs::read_to_string(&a[2]).unwrap();
    let expected: Vec<_> = expected.lines().map(|line| {
        let (s,e) = line.split_once('\t').unwrap();
        s.parse::<usize>().unwrap()..e.parse::<usize>().unwrap()
    }).collect();
    let mode = &a[3];
    let repeats: usize = a[4].parse().unwrap();
    assert!(matches!(mode.as_str(), "ranges" | "owned"));
    // Validate exact outputs outside measured regions; no timing of digest or assertions.
    assert_eq!(split::split_game_ranges(&data), expected);
    if mode == "owned" {
        let games = split::split_games(&data);
        assert_eq!(games.len(), expected.len());
        for (g,r) in games.iter().zip(&expected) {
            assert_eq!(*g, String::from_utf8_lossy(&data[r.clone()]).replace("\r\n","\n"));
        }
    }
    println!("read_ns\t{read_ns}");
    for i in 0..repeats {
        let t = Instant::now();
        let ns;
        if mode == "ranges" {
            let r = black_box(split::split_game_ranges(black_box(&data)));
            ns=t.elapsed().as_nanos();
            assert_eq!(r.len(),expected.len());
            black_box(&r);
        } else {
            let r = black_box(split::split_games(black_box(&data)));
            ns=t.elapsed().as_nanos();
            assert_eq!(r.len(),expected.len());
            black_box(&r);
        }
        println!("sample_ns\t{i}\t{ns}");
    }
}
