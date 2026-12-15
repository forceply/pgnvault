fn main(){
 let a:Vec<_>=std::env::args().collect();let b=std::fs::read_to_string(&a[1]).unwrap();
 let t=std::time::Instant::now();
 let games=shahmat::pgn::load_pgn(&b).unwrap();
 let(mut plies,mut fp)=(0u64,14695981039346656037u64);
 for g in &games {let n=g.moves.len() as u64;plies+=n;fp=(fp^n).wrapping_mul(1099511628211);}
 let count=games.len();drop(games);
 println!("{{\"games\":{count},\"plies\":{plies},\"errors\":0,\"fingerprint\":{fp},\"ns\":{}}}",t.elapsed().as_nanos());
}
