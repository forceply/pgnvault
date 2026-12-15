// Count-only compatibility baseline. Pinned CBVault module supplied at build time.
#![allow(dead_code)]
#[path="split.rs"] mod split;
fn main(){
 let b=std::fs::read(std::env::args_os().nth(1).unwrap()).unwrap();
 let t=std::time::Instant::now();
 let r=split::split_game_ranges(&b);
 let games=r.len();
 std::hint::black_box(&r);
 drop(r);
 println!("{{\"games\":{games},\"plies\":0,\"errors\":0,\"ns\":{}}}",t.elapsed().as_nanos());
}
