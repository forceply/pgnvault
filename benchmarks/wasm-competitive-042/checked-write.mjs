import fs from 'node:fs';import {performance} from 'node:perf_hooks';import {createHash} from 'node:crypto';
const arm=process.argv[2];
const corpus=JSON.parse(fs.readFileSync('games.json','utf8')).filter(p=>!/[({;$]/.test(p.slice(p.indexOf('\n\n')+2)));
const t=performance.now();let pv,g,op,san,ec,cm,cj;
if(arm==='pv'){pv=await import('pgnvault');await pv.initialize()}
if(arm==='giga'||arm==='echecs')g=await import('gigachess');
if(arm==='echecs')ec=await import('@echecs/pgn');
if(arm==='ops'){op=await import('chessops/pgn');san=await import('chessops/san')}
if(arm==='cm')cm=await import('cm-pgn');if(arm==='chessjs')cj=await import('chess.js');
const cold=performance.now()-t;
const sanText=m=>m.castling?(m.long?'O-O-O':'O-O')+ (m.checkmate?'#':m.check?'+':''):(m.piece==='pawn'?'':({knight:'N',bishop:'B',rook:'R',queen:'Q',king:'K'})[m.piece])+(m.from??'')+(m.capture?'x':'')+m.to+(m.promotion?'='+({knight:'N',bishop:'B',rook:'R',queen:'Q'})[m.promotion]:'')+(m.checkmate?'#':m.check?'+':'');
function check(start,moves){let b=g.Board96.fromFen(start);for(let s of moves){let w=b.parseSan(s);if(w===null||!b.play(w))throw Error('illegal '+s)}}
function one(p){
 if(arm==='pv'){let r=pv.parse(p);if(r.games.length!==1||r.coverage.errorRecords||r.coverage.incompleteRecords)throw Error('coverage');return pv.serialize(r.games[0].game)}
 if(arm==='giga'){let x=g.parsePgn(p);if(!x.ok)throw Error('parse');check(x.value.headers.get('FEN'),x.value.moves.map(m=>m.san));return g.makePgn(x.value)}
 if(arm==='echecs'){let x=ec.parse(p);if(x.length!==1)throw Error('parse');check(x[0].meta.FEN,x[0].moves.flatMap(([_,w,b])=>[w,b].filter(Boolean).map(sanText)));return ec.stringify(x)}
 if(arm==='ops'){let x=op.parsePgn(p);if(x.length!==1)throw Error('parse');let b=op.startingPosition(x[0].headers).unwrap();for(let n=x[0].moves.children[0];n;n=n.children[0]){let m=san.parseSan(b,n.data.san);if(!m)throw Error('illegal '+n.data.san);b.play(m)}return op.makePgn(x[0])}
 if(arm==='cm'){let q=new cm.Pgn(p);return q.render()}
 if(arm==='chessjs'){let b=new cj.Chess();b.loadPgn(p,{strict:true});return b.pgn()}
}
function trial(){const start=performance.now();let outputs=corpus.map(one);return{ms:performance.now()-start,outputs}}
const a=trial(),b=trial(),c=trial();const rss=process.resourceUsage().maxRSS;
pv??=await import('pgnvault');await pv.initialize();
function projection(p){let r=pv.parse(p);if(r.games.length!==1||r.coverage.errorRecords||r.coverage.incompleteRecords)throw Error('coverage');let x=r.games[0];return [x.startFen,x.termination,x.game.line,['Event','White','Black','Result'].map(k=>x.tags.find(t=>t.name===k)?.value)]}
const expected=corpus.map(projection);let digest=x=>createHash('sha256').update(JSON.stringify(x)).digest('hex');const expectedDigest=digest(expected);
for(let q of [a,b,c]){q.digest=digest(q.outputs.map(projection));q.bytes=q.outputs.reduce((s,x)=>s+Buffer.byteLength(x),0);q.equal=q.digest===expectedDigest;delete q.outputs;}
console.log(JSON.stringify({arm,cold,first:a,warm:[b,c],rss,games:corpus.length,expectedDigest}));
