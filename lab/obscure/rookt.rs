#[path="../upstream/src/parser.rs"] mod parser;
use std::io::BufReader;
fn main(){
 let a:Vec<_>=std::env::args().collect();let f=std::fs::File::open(&a[1]).unwrap();
 let t=std::time::Instant::now();let mut p=parser::PgnParser::new(BufReader::new(f));
 let(mut games,mut plies,mut fp)=(0u64,0u64,14695981039346656037u64);
 while let Some(g)=p.next_info().unwrap(){let n=g.half_move_count as u64;games+=1;plies+=n;fp=(fp^n).wrapping_mul(1099511628211);}
 println!("{{\"games\":{games},\"plies\":{plies},\"errors\":0,\"fingerprint\":{fp},\"ns\":{}}}",t.elapsed().as_nanos());
}
