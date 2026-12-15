// SPDX-License-Identifier: GPL-3.0-or-later
// Benchmark-only adapter using documented public APIs; never import into PgnVault.
use pgn_reader::{Reader,Visitor,RawTag,SanPlus};
use shakmaty::{Chess,Position};
use std::{ops::ControlFlow,io::Cursor};
struct Counter { legal: bool }
struct State { moves:u64, pos:Option<Chess>, errors:u64 }
impl Visitor for Counter {
    type Tags=();
    type Movetext=State;
    type Output=(u64,u64);
    fn begin_tags(&mut self)->ControlFlow<Self::Output,()> {ControlFlow::Continue(())}
    fn tag(&mut self,_:&mut (),name:&[u8],_value:RawTag<'_>)->ControlFlow<Self::Output> {
        if self.legal && name==b"FEN" {panic!("non-standard start outside this workload")}
        ControlFlow::Continue(())
    }
    fn begin_movetext(&mut self,_:())->ControlFlow<Self::Output,State> {
        ControlFlow::Continue(State{moves:0,pos:self.legal.then(Chess::default),errors:0})
    }
    fn san(&mut self,s:&mut State,san:SanPlus)->ControlFlow<Self::Output> {
        s.moves+=1;
        if let Some(p)=s.pos.as_mut() {
            match san.san.to_move(p) {
                Ok(m)=>p.play_unchecked(m),
                Err(_)=>{s.errors+=1;s.pos=None;}
            }
        }
        ControlFlow::Continue(())
    }
    fn end_game(&mut self,s:State)->Self::Output {(s.moves,s.errors)}
}
fn main(){
    let a:Vec<_>=std::env::args().collect();
    let b=std::fs::read(&a[1]).unwrap();
    let mut r=Reader::new(Cursor::new(&b));
    let (mut games,mut plies,mut errors,mut fingerprint)=(0u64,0u64,0u64,14695981039346656037u64);
    let t=std::time::Instant::now();
    if a[2]=="skip" {
        while r.skip_game().unwrap(){games+=1;}
    }else{
        let mut v=Counter{legal:a[2]=="legal"};
        while let Some((n,e))=r.read_game(&mut v).unwrap(){
            games+=1;plies+=n;errors+=e;fingerprint=(fingerprint^n).wrapping_mul(1099511628211);
        }
    }
    println!("{{\"games\":{games},\"plies\":{plies},\"errors\":{errors},\"fingerprint\":{fingerprint},\"ns\":{}}}",t.elapsed().as_nanos());
}
