// SPDX-License-Identifier: GPL-3.0-or-later
// Original benchmark visitor for the documented 2018 slice-reader API.
use pgn_reader::{Reader,Visitor,San,Skip};
struct Counter { main:u64,all:u64,depth:u64,full:bool }
impl<'pgn> Visitor<'pgn> for Counter {
    type Result=(u64,u64);
    fn begin_game(&mut self){self.main=0;self.all=0;self.depth=0;}
    fn san(&mut self,_:San){self.all+=1;if self.depth==0{self.main+=1;}}
    fn begin_variation(&mut self)->Skip{if self.full{self.depth+=1;}Skip(!self.full)}
    fn end_variation(&mut self){if self.full{self.depth=self.depth.checked_sub(1).unwrap();}}
    fn end_game(&mut self,_:&'pgn [u8])->Self::Result{assert_eq!(self.depth,0);(self.main,self.all)}
}
fn main(){
 let a:Vec<_>=std::env::args().collect();let b=std::fs::read(&a[1]).unwrap();
 let mut v=Counter{main:0,all:0,depth:0,full:a[2]=="full"};
 let t=std::time::Instant::now();
 let(mut games,mut plies,mut all,mut fp)=(0u64,0u64,0u64,14695981039346656037u64);
 for(n,k) in Reader::new(&mut v,&b).into_iter(){games+=1;plies+=n;all+=k;fp=(fp^n).wrapping_mul(1099511628211);}
 println!("{{\"games\":{games},\"plies\":{plies},\"all_plies\":{all},\"errors\":0,\"fingerprint\":{fp},\"ns\":{}}}",t.elapsed().as_nanos());
}
