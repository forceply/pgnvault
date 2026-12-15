// Original benchmark adapter for ForcePly's existing pinned range splitter.
#![allow(dead_code)]
#[path="split.rs"] mod split;
fn main(){
 let t=std::time::Instant::now();
 let b=std::fs::read(std::env::args_os().nth(1).unwrap()).unwrap();
 let r=split::split_game_ranges(&b);
 let mut fp=14695981039346656037u64;let mut bytes=0usize;
 for x in &r{bytes+=x.len();fp=(fp^x.len() as u64).wrapping_mul(1099511628211);}
 println!("{{\"games\":{},\"bytes\":{},\"fingerprint\":{},\"ns\":{}}}",r.len(),bytes,fp,t.elapsed().as_nanos());
}
