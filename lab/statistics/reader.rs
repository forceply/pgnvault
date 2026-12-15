// SPDX-License-Identifier: GPL-3.0-or-later
// Independent benchmark adapter for the documented public visitor API.
use pgn_reader::{Reader,Visitor,RawTag,SanPlus,Skip,RawComment,Nag,Outcome};
use std::ops::ControlFlow;
#[derive(Default)]
struct Stats {games:u64,tags:u64,sans:u64,nags:u64,comments:u64,variations:u64,outcomes:u64}
impl Visitor for Stats {
 type Tags=(); type Movetext=(); type Output=();
 fn begin_tags(&mut self)->ControlFlow<(),()>{self.games+=1;ControlFlow::Continue(())}
 fn tag(&mut self,_:&mut (),_:&[u8],_:RawTag<'_>)->ControlFlow<()>{self.tags+=1;ControlFlow::Continue(())}
 fn begin_movetext(&mut self,_:())->ControlFlow<(),()>{ControlFlow::Continue(())}
 fn san(&mut self,_:&mut (),_:SanPlus)->ControlFlow<()>{self.sans+=1;ControlFlow::Continue(())}
 fn nag(&mut self,_:&mut (),_:Nag)->ControlFlow<()>{self.nags+=1;ControlFlow::Continue(())}
 fn partial_comment(&mut self,_:&mut (),_:RawComment<'_>)->ControlFlow<()>{ControlFlow::Continue(())}
 fn comment(&mut self,_:&mut (),_:RawComment<'_>)->ControlFlow<()>{self.comments+=1;ControlFlow::Continue(())}
 fn begin_variation(&mut self,_:&mut ())->ControlFlow<(),Skip>{self.variations+=1;ControlFlow::Continue(Skip(false))}
 fn outcome(&mut self,_:&mut (),_:Outcome)->ControlFlow<()>{self.outcomes+=1;ControlFlow::Continue(())}
 fn end_game(&mut self,_:()){}
}
fn run<R:std::io::Read>(input:R){
 let mut r=Reader::new(input);let mut s=Stats::default();let t=std::time::Instant::now();
 while r.read_game(&mut s).unwrap().is_some(){}
 let ns=t.elapsed().as_nanos();
 println!("{{\"games\":{},\"tags\":{},\"sans\":{},\"nags\":{},\"comments\":{},\"variations\":{},\"outcomes\":{},\"ns\":{ns}}}",s.games,s.tags,s.sans,s.nags,s.comments,s.variations,s.outcomes);
}
fn main(){let a:Vec<_>=std::env::args().collect();if a.get(2).map(String::as_str)==Some("file"){run(std::fs::File::open(&a[1]).unwrap());}else{let b=std::fs::read(&a[1]).unwrap();run(&b[..]);}}
