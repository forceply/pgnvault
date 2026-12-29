// Independent benchmark interchange protocol. No comparator implementation code.
use std::io::Write;
const FNV: u64 = 14695981039346656037;
#[derive(Clone,Copy)] struct Record { h:u64, moves:u64, tags:u64, comments:u64,nags:u64,rav:u64 }
impl Default for Record { fn default()->Self { Self{h:FNV,moves:0,tags:0,comments:0,nags:0,rav:0} } }
impl Record {
 fn n(&mut self,x:u64){self.h=(self.h^x).wrapping_mul(1099511628211)}
 fn b(&mut self,x:&[u8]) {self.n(x.len() as u64); for &b in x {self.n(b.into());}}
 fn tag(&mut self,n:&[u8],v:&[u8]){self.tags+=1;self.n(1);self.b(n);self.b(v);}
 fn mv(&mut self,w:u16){self.moves+=1;self.n(2);self.n(w.into());}
 fn comment(&mut self,b:&[u8]){self.comments+=1;self.n(3);self.b(b);}
 fn nag(&mut self,n:u16){self.nags+=1;self.n(4);self.n(n.into());}
 fn begin(&mut self){self.rav+=1;self.n(5);}
 fn end(&mut self){self.n(6);}
}
fn report(records:Vec<Record>, errors:u64, ns:u128, path:&str) {
 let mut total=Record::default();let mut out=if path=="-" {None} else {Some(std::io::BufWriter::new(std::fs::File::create(path).unwrap()))};
 for r in &records {total.n(r.h);total.moves+=r.moves;total.tags+=r.tags;total.comments+=r.comments;total.nags+=r.nags;total.rav+=r.rav; if let Some(w)=&mut out {for x in [r.h,r.moves,r.tags,r.comments,r.nags,r.rav] {w.write_all(&x.to_le_bytes()).unwrap();}}}
 if let Some(mut w)=out {w.flush().unwrap();}
 println!("{{\"games\":{},\"moves\":{},\"tags\":{},\"comments\":{},\"nags\":{},\"rav\":{},\"digest\":{},\"errors\":{},\"ns\":{}}}",records.len(),total.moves,total.tags,total.comments,total.nags,total.rav,total.h,errors,ns);
}
