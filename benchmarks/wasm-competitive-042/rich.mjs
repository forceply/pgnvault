import {createHash} from 'node:crypto';
import * as pv from 'pgnvault';import * as g from 'gigachess';import * as op from 'chessops/pgn';import * as ec from '@echecs/pgn';import {Pgn} from 'cm-pgn';import {Chess} from 'chess.js';
await pv.initialize();
const headers='[Event "Authored study"]\n[Site "?"]\n[Date "2026.12.29"]\n[Round "1"]\n[White "White"]\n[Black "Black"]\n[Result "*"]\n';
const inputs=[
headers+'\n1. e4 {first} e5 (1... c5 $1 {alternative} 2. Nf3 (2. c3)) 2. Nf3 Nc6 3. Bb5 $2 *',
headers+'\n[SetUp "1"]\n[FEN "4k3/P7/8/8/8/8/7p/4K3 w - - 0 1"]\n\n1. a8=Q+ Kf7 2. Qb7+ Kg6 *',
headers+'\n1. e4 ;literal closing } brace\ne5 (1... c5 $1) 2. Nf3 *',
headers+'\n{root comment} 1. e4 e5 ({before variation} 1... c5 $1 {after variation}) 2. Nf3 *',
];
const writers={pv:t=>pv.serialize(pv.parse(t).games[0].game),giga:t=>{let p=g.parsePgn(t);if(!p.ok)throw Error('parse failure');return g.makePgn(p.value)},ops:t=>op.makePgn(op.parsePgn(t)[0]),echecs:t=>ec.stringify(ec.parse(t)),cm:t=>new Pgn(t).render(),chessjs:t=>{let b=new Chess();b.loadPgn(t,{strict:true});return b.pgn()}};
function projection(t){let r=pv.parse(t);if(r.games.length!==1||r.coverage.errorRecords||r.coverage.incompleteRecords)throw Error('coverage');let x=r.games[0];return [x.startFen,x.termination,x.game.line,Object.fromEntries(x.tags.filter(t=>['Event','Date','Round','White','Black','Result'].includes(t.name)).map(t=>[t.name,t.value]).sort((a,b)=>a[0].localeCompare(b[0])))]}
function digest(x){return createHash('sha256').update(JSON.stringify(x)).digest('hex')}
for(let i=0;i<inputs.length;i++){let original=projection(inputs[i]);for(let [arm,write] of Object.entries(writers)){try{let output=write(inputs[i]),result=projection(output);console.log(JSON.stringify({i,arm,exact:digest(original)===digest(result),expected:digest(original),actual:digest(result),...(digest(original)!==digest(result)?{output,original,result}:{})}))}catch(e){console.log(JSON.stringify({i,arm,error:e.message}))}}}
