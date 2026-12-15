// SPDX-License-Identifier: GPL-3.0-or-later
// Standalone oracle adapter using documented Shakmaty interfaces.
use shakmaty::{Chess,Position,Role,san::SanPlus,uci::UciMove};
fn main(){
 let a:Vec<_>=std::env::args().collect();
 let input=std::fs::read_to_string(&a[1]).unwrap();
 let games:Vec<Vec<&str>>=input.lines().map(|l|l.split_ascii_whitespace().collect()).collect();
 let count:usize=games.iter().flatten().filter(|t| **t!="(" && **t!=")").count();
 let branches=games.iter().flatten().filter(|t| **t=="(").count();
 let mut words=Vec::with_capacity(count*2+games.len()*2+branches*4);
 let t=std::time::Instant::now();
 for game in &games {
  let mut b=Chess::default();
  let mut previous:Option<Chess>=None;
  let mut stack=Vec::new();
  for san in game {
   match *san {
    "(" => {let prior=previous.take().expect("variation without preceding move");stack.push((b.clone(),Some(prior.clone())));b=prior;words.extend_from_slice(&0xfffdu16.to_le_bytes());continue;}
    ")" => {let (saved,prior)=stack.pop().expect("unbalanced variation");b=saved;previous=prior;words.extend_from_slice(&0xfffeu16.to_le_bytes());continue;}
    _ => {}
   }
   previous=Some(b.clone());
   let m=SanPlus::from_ascii(san.as_bytes()).unwrap().san.to_move(&b).unwrap();
   let UciMove::Normal{from,to,promotion}=UciMove::from_chess960(m) else {panic!("nonstandard move")};
   let p=match promotion {None=>0,Some(Role::Knight)=>1,Some(Role::Bishop)=>2,Some(Role::Rook)=>3,Some(Role::Queen)=>4,_=>panic!("bad promotion")};
   let w=(from as u16)|((to as u16)<<6)|(p<<12);
   b.play_unchecked(m);
   words.extend_from_slice(&w.to_le_bytes());
  }
  assert!(stack.is_empty());
  words.extend_from_slice(&0xffffu16.to_le_bytes());
 }
 let ns=t.elapsed().as_nanos();
 std::fs::write(&a[2],&words).unwrap();
 println!("{{\"games\":{},\"plies\":{count},\"branches\":{branches},\"ns\":{ns}}}",games.len());
}
