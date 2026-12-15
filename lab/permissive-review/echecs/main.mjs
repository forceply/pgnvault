// Independent benchmark adapter for the documented public parser API.
import fs from 'node:fs';
import * as library from '@echecs/pgn';
const parse = library.parse ?? library.default;
if(typeof parse !== 'function') throw new Error('No public parse function');
const begin=process.hrtime.bigint();
const input=fs.readFileSync(process.argv[2],'utf8');
let errors=0,warnings=0,firstError=null;
const games=parse(input,{onError:e=>{errors++;firstError??={line:e.line,column:e.column,message:String(e.message).slice(0,180)}},onWarning:()=>{warnings++}});
if(!Array.isArray(games))throw new Error('Unexpected result type');
let plies=0,fp=14695981039346656037n;
for(const g of games){
 const n=g.moves.reduce((n,m)=>n+Number(m[1]!=null)+Number(m[2]!=null),0);
 plies+=n;fp=BigInt.asUintN(64,(fp^BigInt(n))*1099511628211n);
}
const ns=Number(process.hrtime.bigint()-begin);
console.log('{"games":'+games.length+',"plies":'+plies+',"fingerprint":'+fp+',"errors":'+errors+',"warnings":'+warnings+',"firstError":'+JSON.stringify(firstError)+',"ns":'+ns+'}');
