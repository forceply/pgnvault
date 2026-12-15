// SPDX-License-Identifier: GPL-3.0-or-later
// Benchmark-only adapter using documented public APIs; never import into PgnVault.
use pgn_reader::{Reader,Visitor,RawTag,SanPlus,Skip,RawComment,Nag};
use shakmaty::{Chess,Position};
use std::{ops::ControlFlow,io::Cursor};
struct Counter { legal: bool, full: bool }
struct State {
    moves:u64, all:u64, pos:Option<Chess>, previous:Option<Chess>, errors:u64,
    depth:u64, stack:Vec<(Option<Chess>,Option<Chess>)>, variations:u64,
    comments:u64, comment_bytes:u64, nags:u64,
}
impl Visitor for Counter {
    type Tags=();
    type Movetext=State;
    type Output=State;
    fn begin_tags(&mut self)->ControlFlow<Self::Output,()> {ControlFlow::Continue(())}
    fn tag(&mut self,_:&mut (),name:&[u8],_value:RawTag<'_>)->ControlFlow<Self::Output> {
        if self.legal && name==b"FEN" {panic!("non-standard start outside this workload")}
        ControlFlow::Continue(())
    }
    fn begin_movetext(&mut self,_:())->ControlFlow<Self::Output,State> {
        ControlFlow::Continue(State{moves:0,all:0,pos:self.legal.then(Chess::default),previous:None,errors:0,depth:0,stack:Vec::new(),variations:0,comments:0,comment_bytes:0,nags:0})
    }
    fn san(&mut self,s:&mut State,san:SanPlus)->ControlFlow<Self::Output> {
        s.all+=1; if s.depth==0 {s.moves+=1;}
        if let Some(p)=s.pos.as_mut() {
            if self.full {s.previous=Some(p.clone());}
            match san.san.to_move(p) {
                Ok(m)=>p.play_unchecked(m),
                Err(_)=>{s.errors+=1;s.pos=None;}
            }
        }
        ControlFlow::Continue(())
    }
    fn begin_variation(&mut self,s:&mut State)->ControlFlow<Self::Output,Skip>{
        if !self.full{return ControlFlow::Continue(Skip(true))}
        s.depth+=1;s.variations+=1;
        if self.legal{
            let before=s.previous.clone();
            if before.is_none(){s.errors+=1;}
            s.stack.push((s.pos.take(),s.previous.take()));
            s.pos=before;
        }
        ControlFlow::Continue(Skip(false))
    }
    fn end_variation(&mut self,s:&mut State)->ControlFlow<Self::Output>{
        if self.full{
            if s.depth==0{s.errors+=1;}else{s.depth-=1;}
            if self.legal {
                if let Some((pos,previous))=s.stack.pop(){s.pos=pos;s.previous=previous;}else{s.errors+=1;}
            }
        }
        ControlFlow::Continue(())
    }
    fn nag(&mut self,s:&mut State,_:Nag)->ControlFlow<Self::Output>{
        if self.full{s.nags+=1;}ControlFlow::Continue(())
    }
    fn partial_comment(&mut self,s:&mut State,c:RawComment<'_>)->ControlFlow<Self::Output>{
        if self.full{s.comment_bytes+=c.as_bytes().len() as u64;}ControlFlow::Continue(())
    }
    fn comment(&mut self,s:&mut State,c:RawComment<'_>)->ControlFlow<Self::Output>{
        if self.full{s.comments+=1;s.comment_bytes+=c.as_bytes().len() as u64;}ControlFlow::Continue(())
    }
    fn end_game(&mut self,mut s:State)->Self::Output {if s.depth!=0{s.errors+=1;}s}
}
struct Chunked<R>{inner:R,max:usize}
impl<R:std::io::Read> std::io::Read for Chunked<R>{
    fn read(&mut self,b:&mut[u8])->std::io::Result<usize>{
        let n=b.len().min(self.max);
        self.inner.read(&mut b[..n])
    }
}
fn main(){
    let a:Vec<_>=std::env::args().collect();
    match a.get(3).map(String::as_str).unwrap_or("resident") {
        "resident"=>{let b=std::fs::read(&a[1]).unwrap();run(Cursor::new(&b),&a[2]);}
        "stream"=>run(std::fs::File::open(&a[1]).unwrap(),&a[2]),
        "stdin"=>run(std::io::stdin().lock(),&a[2]),
        "chunk64"=>{let b=std::fs::read(&a[1]).unwrap();run(Chunked{inner:Cursor::new(&b),max:64},&a[2]);}
        _=>panic!("unknown input mode"),
    }
}
fn run<R:std::io::Read>(input:R, mode:&str){
    let mut r=Reader::new(input);
    let (mut games,mut plies,mut errors,mut fingerprint)=(0u64,0u64,0u64,14695981039346656037u64);
    let (mut all_plies,mut variations,mut comments,mut comment_bytes,mut nags)=(0u64,0u64,0u64,0u64,0u64);
    let t=std::time::Instant::now();
    if mode=="skip" {
        while r.skip_game().unwrap(){games+=1;}
    }else{
        let mut v=Counter{legal:matches!(mode,"legal"|"full-legal"),full:mode.starts_with("full")};
        while let Some(s)=r.read_game(&mut v).unwrap(){
            games+=1;plies+=s.moves;errors+=s.errors;fingerprint=(fingerprint^s.moves).wrapping_mul(1099511628211);
            all_plies+=s.all;variations+=s.variations;comments+=s.comments;comment_bytes+=s.comment_bytes;nags+=s.nags;
        }
    }
    println!("{{\"games\":{games},\"plies\":{plies},\"errors\":{errors},\"all_plies\":{all_plies},\"variations\":{variations},\"comments\":{comments},\"comment_bytes\":{comment_bytes},\"nags\":{nags},\"fingerprint\":{fingerprint},\"ns\":{}}}",t.elapsed().as_nanos());
}
