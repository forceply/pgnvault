#![forbid(unsafe_code)]
include!("common.rs");
use gigachess::{Board,Variant};
use pgnvault_core::{lex::CommentStyle,policy::{RecordId,RecordStatus,SuffixPolicy},scan::ParseOptions,san::resolve_san_strict_and_play_fast_bytes,stream_visit::{PgnVisitor,visit_pgn_reader,visit_pgn_bytes}};
use std::{ops::ControlFlow,fs::File,time::Instant};
struct V { mode:String, r:Record, all:Vec<Record>,board:Board,before:Board,stack:Vec<(Board,Board)>,fen:Vec<u8>,errors:u64 }
impl PgnVisitor for V {
 fn wants_tags(&self)->bool{true}
 fn wants_movetext(&self)->bool{self.mode!="headers"}
 fn wants_variations(&self)->bool{self.mode=="rich"}
 fn begin_game(&mut self,_:RecordId)->ControlFlow<()> {self.r=Record::default();self.fen.clear();self.stack.clear();ControlFlow::Continue(())}
 fn tag(&mut self,n:&[u8],v:&[u8])->ControlFlow<()> {if self.mode!="legal" {self.r.tag(n,v);}if n==b"FEN"&&self.mode!="headers"{self.fen.extend(v);}ControlFlow::Continue(())}
 fn begin_movetext(&mut self)->ControlFlow<()> {if self.mode!="headers"{self.board=if self.fen.is_empty(){Board::startpos()}else{gigachess::fen::parse_fen_with_variant(std::str::from_utf8(&self.fen).unwrap(),Variant::Standard).unwrap()};self.before=self.board.clone();}ControlFlow::Continue(())}
 fn san(&mut self,s:&[u8],nag:Option<u8>)->ControlFlow<()> {if self.mode=="rich"{self.before=self.board.clone();} match resolve_san_strict_and_play_fast_bytes(&mut self.board,s,SuffixPolicy::ValidatePresent){Ok(m)=>self.r.mv(m.mv.word()),Err(_)=>self.errors+=1} if self.mode=="rich"{if let Some(n)=nag{self.r.nag(n.into());}}ControlFlow::Continue(())}
 fn nag(&mut self,n:u16)->ControlFlow<()> {if self.mode=="rich"{self.r.nag(n);}ControlFlow::Continue(())}
 fn comment(&mut self,_:CommentStyle,b:&[u8])->ControlFlow<()> {if self.mode=="rich"{self.r.comment(b);}ControlFlow::Continue(())}
 fn begin_variation(&mut self)->ControlFlow<()> {self.stack.push((self.board.clone(),self.before.clone()));self.board=self.before.clone();self.r.begin();ControlFlow::Continue(())}
 fn end_variation(&mut self)->ControlFlow<()> {(self.board,self.before)=self.stack.pop().unwrap();self.r.end();ControlFlow::Continue(())}
 fn end_game(&mut self,_:RecordId,_:RecordStatus)->ControlFlow<()> {self.all.push(self.r);ControlFlow::Continue(())}
}
fn main(){let a:Vec<String>=std::env::args().collect();let mut v=V{mode:a[2].clone(),r:Record::default(),all:Vec::new(),board:Board::startpos(),before:Board::startpos(),stack:Vec::new(),fen:Vec::new(),errors:0};let opts=ParseOptions::default();let data=if a[3]=="resident"{Some(std::fs::read(&a[1]).unwrap())}else{None};let file=if data.is_none(){Some(File::open(&a[1]).unwrap())}else{None};let t=Instant::now();let rep=if let Some(b)=&data{visit_pgn_bytes(b,&opts,&mut v)}else{visit_pgn_reader(file.unwrap(),&opts,&mut v).unwrap()};let ns=t.elapsed().as_nanos();report(v.all,v.errors+rep.error_records,ns,&a[4]);}
