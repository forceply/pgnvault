// Benchmark-only public API adapter. chessops mode is GPL oracle only.
import fs from 'node:fs';
const mode=process.argv[3];
let parse, count;
if(mode==='echecs'){
  parse=(await import('@echecs/pgn')).default;
  count=g=>g.moves.reduce((n,m)=>n+Number(m[1]!=null)+Number(m[2]!=null),0);
}else if(mode==='mliebelt'){
  const lib=await import('@mliebelt/pgn-parser');
  parse=s=>lib.parse(s,{startRule:'games'});
  count=g=>g.moves.length;
}else if(mode==='chessops'){
  const lib=await import('chessops/pgn');
  parse=s=>lib.parsePgn(s);
  count=g=>{let n=0;for(const m of g.moves.mainline())n++;return n};
}else throw Error('unknown parser');
const s=fs.readFileSync(process.argv[2],'utf8');
const begin=process.hrtime.bigint();
let g=0,p=0,fp=14695981039346656037n,errors=0;
for(const game of parse(s,{onError:()=>{errors++}})){
 const n=count(game);g++;p+=n;fp=BigInt.asUintN(64,(fp^BigInt(n))*1099511628211n);
}
const ns=Number(process.hrtime.bigint()-begin);
console.log('{"games":'+g+',"plies":'+p+',"errors":'+errors+',"fingerprint":'+fp+',"ns":'+ns+'}');
