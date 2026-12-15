// MIT benchmark adapter. Only public GigaChess API.
use gigachess::{Board,san::san_to_move};
fn main(){
 let a:Vec<_>=std::env::args().collect();
 let input=std::fs::read_to_string(&a[1]).unwrap();
 let games:Vec<Vec<&str>>=input.lines().map(|l|l.split_ascii_whitespace().collect()).collect();
 let count:usize=games.iter().map(Vec::len).sum();
 let mut words=Vec::with_capacity(count*2+games.len()*2);
 let t=std::time::Instant::now();
 for game in &games {
  let mut b=Board::startpos();
  for san in game {
   let m=san_to_move(&b,san).expect("invalid SAN");
   b.make_move_unchecked(m);
   words.extend_from_slice(&m.word().to_le_bytes());
  }
  words.extend_from_slice(&0xffffu16.to_le_bytes());
 }
 let ns=t.elapsed().as_nanos();
 std::fs::write(&a[2],&words).unwrap();
 println!("{{\"games\":{},\"plies\":{count},\"ns\":{ns}}}",games.len());
}
