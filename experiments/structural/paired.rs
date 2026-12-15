#![allow(dead_code)]
#[path="split.rs"] mod split;
#[path="scanner.rs"] mod scanner;
use std::{hint::black_box,ops::Range,time::Instant};
fn main() {
    let args:Vec<_>=std::env::args().collect();
    let input=std::fs::read(&args[1]).unwrap();
    let expected:Vec<Range<usize>>=std::fs::read_to_string(&args[2]).unwrap().lines().map(|l|{
        let (s,e)=l.split_once('\t').unwrap();
        s.parse().unwrap()..e.parse().unwrap()
    }).collect();
    let reps:usize=args[3].parse().unwrap();
    assert_eq!(split::split_game_ranges(&input),expected);
    assert_eq!(scanner::ranges::<false>(&input).unwrap(),expected);
    assert_eq!(scanner::ranges::<true>(&input).unwrap(),expected);
    assert_eq!(scanner::ranges_bulk(&input).unwrap(),expected);
    assert_eq!(scanner::ranges_simd(&input).unwrap(),expected);
    let implementations:[(&str,fn(&[u8])->Vec<Range<usize>>);5]=[
        ("cbvault",split::split_game_ranges),
        ("scalar",|b|scanner::ranges::<false>(b).unwrap()),
        ("word",|b|scanner::ranges::<true>(b).unwrap()),
        ("bulk",|b|scanner::ranges_bulk(b).unwrap()),
        ("simd",|b|scanner::ranges_simd(b).unwrap()),
    ];
    // Rotate order for each round. Include allocation and output destruction,
    // but not exact equality validation, file reading or reporting.
    for rep in 0..reps {
        for k in 0..5 {
            let (name,f)=implementations[(rep+k)%5];
            let t=Instant::now();
            let ranges=black_box(f(black_box(&input)));
            let count=ranges.len();
            black_box(&ranges);
            drop(ranges);
            let ns=t.elapsed().as_nanos();
            assert_eq!(count,expected.len());
            println!("{rep}\t{name}\t{ns}");
        }
    }
}
