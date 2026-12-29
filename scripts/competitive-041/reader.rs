// Independently authored GPL-3.0-or-later comparator CLI; PUBLIC library API only.
// Compiled in a separate ephemeral crate, never linked to shipped ForcePly packages.
#![forbid(unsafe_code)]
include!("common.rs");
use pgn_reader::{Visitor,Reader,RawTag,RawComment,SanPlus,Nag,Skip};
use pgn_reader::shakmaty::{Chess,Move,Position,Role,CastlingMode,fen::Fen,san::Suffix};
use std::{ops::ControlFlow,io::{Read,Cursor},fs::File,time::Instant};
fn word(m:Move)->u16{match m{Move::Normal{from,to,promotion,..}=>{let p=match promotion{None=>0,Some(Role::Knight)=>1,Some(Role::Bishop)=>2,Some(Role::Rook)=>3,Some(Role::Queen)=>4,_=>panic!("promotion")};from as u16|((to as u16)<<6)|(p<<12)},Move::EnPassant{from,to}=>from as u16|((to as u16)<<6),Move::Castle{king,rook}=>king as u16|((rook as u16)<<6),_=>panic!("nonstandard")}}
#[derive(Default)]struct Tags{r:Record,fen:Vec<u8>}
struct M{r:Record,board:Chess,before:Chess,stack:Vec<(Chess,Chess)>}
struct V{mode:String,errors:u64}
impl Visitor for V{type Tags=Tags;type Movetext=M;type Output=Record;
 fn begin_tags(&mut self)->ControlFlow<Record,Tags>{ControlFlow::Continue(Tags::default())}
 fn tag(&mut self,t:&mut Tags,n:&[u8],v:RawTag<'_>)->ControlFlow<Record>{if self.mode!="legal"{t.r.tag(n,v.as_bytes());}if n==b"FEN"&&self.mode!="headers"{t.fen=v.decode().into_owned();}ControlFlow::Continue(())}
 fn begin_movetext(&mut self,t:Tags)->ControlFlow<Record,M>{if self.mode=="headers"{return ControlFlow::Break(t.r);}let b=if t.fen.is_empty(){Chess::default()}else{std::str::from_utf8(&t.fen).unwrap().parse::<Fen>().unwrap().into_position(CastlingMode::Standard).unwrap()};ControlFlow::Continue(M{r:t.r,before:b.clone(),board:b,stack:Vec::new()})}
 fn san(&mut self,m:&mut M,s:SanPlus)->ControlFlow<Record>{if self.mode=="rich"{m.before=m.board.clone();}match s.san.to_move(&m.board){Ok(mv)=>{m.r.mv(word(mv));m.board.play_unchecked(mv);if let Some(s)=s.suffix{let actual=if m.board.is_checkmate(){Some(Suffix::Checkmate)}else if m.board.is_check(){Some(Suffix::Check)}else{None};if Some(s)!=actual{self.errors+=1;}}},Err(_)=>self.errors+=1}ControlFlow::Continue(())}
 fn nag(&mut self,m:&mut M,n:Nag)->ControlFlow<Record>{if self.mode=="rich"{m.r.nag(n.0.into());}ControlFlow::Continue(())}
 fn comment(&mut self,m:&mut M,b:RawComment<'_>)->ControlFlow<Record>{if self.mode=="rich"{m.r.comment(b.as_bytes());}ControlFlow::Continue(())}
 fn partial_comment(&mut self,_:&mut M,_:RawComment<'_>)->ControlFlow<Record>{assert_ne!(self.mode,"rich","rich comment exceeds one callback; unsupported benchmark corpus");ControlFlow::Continue(())}
 fn begin_variation(&mut self,m:&mut M)->ControlFlow<Record,Skip>{if self.mode=="rich"{m.stack.push((m.board.clone(),m.before.clone()));m.board=m.before.clone();m.r.begin();ControlFlow::Continue(Skip(false))}else{ControlFlow::Continue(Skip(true))}}
 fn end_variation(&mut self,m:&mut M)->ControlFlow<Record>{if self.mode=="rich"{(m.board,m.before)=m.stack.pop().unwrap();m.r.end();}ControlFlow::Continue(())}
 fn end_game(&mut self,m:M)->Record{m.r}
}
fn run<R:Read>(src:R,mode:&str,out:&str){let t=Instant::now();let mut v=V{mode:mode.to_owned(),errors:0};let mut r=Reader::new(src);let mut all=Vec::new();while let Some(rec)=r.read_game(&mut v).unwrap(){all.push(rec);}let ns=t.elapsed().as_nanos();report(all,v.errors,ns,out);}
fn main(){let a:Vec<String>=std::env::args().collect();if a[3]=="resident"{let bytes=std::fs::read(&a[1]).unwrap();run(Cursor::new(bytes),&a[2],&a[4]);}else{run(File::open(&a[1]).unwrap(),&a[2],&a[4]);}}
