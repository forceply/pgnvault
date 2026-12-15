// MIT benchmark adapter. Only public GigaChess API.
use gigachess::{Board,san::san_to_move};
fn main(){
 let a:Vec<_>=std::env::args().collect();
 let input=std::fs::read_to_string(&a[1]).unwrap();
 let games:Vec<Vec<&str>>=input.lines().map(|l|l.split_ascii_whitespace().collect()).collect();
 let count:usize=games.iter().flatten().filter(|t| **t!="(" && **t!=")").count();
 let branches=games.iter().flatten().filter(|t| **t=="(").count();
 let mut words=Vec::with_capacity(count*2+games.len()*2+branches*4);
 let t=std::time::Instant::now();
 for game in &games {
  let mut b=Board::startpos();
  let mut previous:Option<Board>=None;
  let mut stack=Vec::new();
  for san in game {
   match *san {
    "(" => {let prior=previous.take().expect("variation without preceding move");stack.push((b.clone(),Some(prior.clone())));b=prior;words.extend_from_slice(&0xfffdu16.to_le_bytes());continue;}
    ")" => {let (saved,prior)=stack.pop().expect("unbalanced variation");b=saved;previous=prior;words.extend_from_slice(&0xfffeu16.to_le_bytes());continue;}
    _ => {}
   }
   previous=Some(b.clone());
   let m=san_to_move(&b,san).expect("invalid SAN");
   b.make_move_unchecked(m);
   words.extend_from_slice(&m.word().to_le_bytes());
  }
  assert!(stack.is_empty());
  words.extend_from_slice(&0xffffu16.to_le_bytes());
 }
 let ns=t.elapsed().as_nanos();
 std::fs::write(&a[2],&words).unwrap();
 println!("{{\"games\":{},\"plies\":{count},\"branches\":{branches},\"ns\":{ns}}}",games.len());
}
