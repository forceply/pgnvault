// MIT benchmark adapter, not a production dependency.
// Counts the owning game tree using the public API, including every variation.
use esca::pgn::{Reader,Node};
fn walk(nodes:&[Node])->u64{
    nodes.iter().map(|n|1+n.variations.iter().map(|v|walk(v)).sum::<u64>()).sum()
}
fn main(){
    let a:Vec<_>=std::env::args().collect();
    let b=std::fs::read(&a[1]).unwrap();
    let mut g=0u64;let mut p=0u64;let mut all=0u64;let mut e=0u64;let mut fp=14695981039346656037u64;
    let t=std::time::Instant::now();
    for result in Reader::new(b.as_slice()){
        match result{
            Ok(game)=>{let n=game.mainline().len() as u64;g+=1;p+=n;all+=walk(game.mainline());fp=(fp^n).wrapping_mul(1099511628211);}
            Err(_)=>e+=1,
        }
    }
    println!("{{\"games\":{g},\"plies\":{p},\"all_plies\":{all},\"errors\":{e},\"fingerprint\":{fp},\"ns\":{}}}",t.elapsed().as_nanos());
}
