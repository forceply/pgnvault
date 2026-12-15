use ultrachess_core::pgn::{parse_pgn_many,replay,MoveNode};
fn walk(m:&[MoveNode])->u64 {m.iter().map(|n|1+n.variations.iter().map(|v|walk(v)).sum::<u64>()).sum()}
fn main(){
 let a:Vec<_>=std::env::args().collect();let b=std::fs::read_to_string(&a[1]).unwrap();
 let t=std::time::Instant::now();
 let games=parse_pgn_many(&b).unwrap();
 let(mut plies,mut all,mut fp)=(0u64,0u64,14695981039346656037u64);
 for g in &games {
  let n=g.mainline.len() as u64;
  if a[2]=="legal"{assert_eq!(replay(g).unwrap().len() as u64,n);}
  plies+=n;all+=walk(&g.mainline);fp=(fp^n).wrapping_mul(1099511628211);
 }
 let count=games.len();drop(games);
 println!("{{\"games\":{count},\"plies\":{plies},\"all_plies\":{all},\"errors\":0,\"fingerprint\":{fp},\"ns\":{}}}",t.elapsed().as_nanos());
}
