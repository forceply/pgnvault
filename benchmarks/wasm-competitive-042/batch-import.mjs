import fs from 'node:fs';import {performance} from 'node:perf_hooks';import {createHash} from 'node:crypto';
const arm=process.argv[2], corpus=JSON.parse(fs.readFileSync(process.env.CORPUS??'games.json','utf8'));
const t0=performance.now();let pv,g,ops,san,ep,mp,pp;
g=await import('gigachess');await g.ensureZobristLoaded();
if(arm==='pv'){pv=await import('pgnvault');await pv.initialize()}
if(arm==='ops'){ops=await import('chessops/pgn');san=await import('chessops/san')}
if(arm==='echecs')ep=await import('@echecs/pgn');
if(arm==='mliebelt')mp=await import('@mliebelt/pgn-parser');
if(arm==='pgnparser')pp=await import('pgn-parser');
const cold=performance.now()-t0;
const INITIAL='rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1';
const sanText=m=>m.castling?(m.long?'O-O-O':'O-O')+ (m.checkmate?'#':m.check?'+':''):(m.piece==='pawn'?'':({knight:'N',bishop:'B',rook:'R',queen:'Q',king:'K'})[m.piece])+(m.from??'')+(m.capture?'x':'')+m.to+(m.promotion?'='+({knight:'N',bishop:'B',rook:'R',queen:'Q'})[m.promotion]:'')+(m.checkmate?'#':m.check?'+':'');
const hdr=h=>['Event','White','Black','Result'].map(x=>h instanceof Map?h.get(x):h[x]);
function checked(h,moves){let start=h instanceof Map?h.get('FEN'):h.FEN;let b=g.Board96.fromFen(start??INITIAL);let bytes=Array.from(b.toBinary()),words=[];for(let s of moves){let w=b.parseSan(s);if(w===null||!b.play(w))throw Error('illegal '+s);words.push(w)}return [hdr(h),bytes,words]}
function runChunk(corpus){const input=corpus.join('');
 if(arm==='pv'){let r=pv.parse(input);if(r.coverage.errorRecords||r.coverage.incompleteRecords)throw Error('coverage');return r.games.map(x=>[hdr(Object.fromEntries(x.tags.map(t=>[t.name,t.value]))),x.startBoard96,x.game.line.moves.map(m=>m.word)])}
 if(arm==='giga'){return corpus.map(p=>{let x=g.parsePgn(p);if(!x.ok)throw Error('giga decode');return checked(x.value.headers,x.value.moves.map(m=>m.san))})}
 if(arm==='echecs')return ep.parse(input).map(y=>checked(y.meta,y.moves.flatMap(([_,w,b])=>[w,b].filter(Boolean).map(sanText))));
 if(arm==='mliebelt')return mp.parse(input,{startRule:'games'}).map(x=>checked(x.tags,x.moves.map(m=>m.notation.notation)));
 if(arm==='pgnparser')return pp.parse(input).map(x=>checked(Object.fromEntries(x.headers.map(t=>[t.name,t.value])),x.moves.map(m=>m.move)));
 if(arm==='ops')return ops.parsePgn(input).map(x=>{let b=ops.startingPosition(x.headers).unwrap(),s=g.Board96.fromFen(x.headers.get('FEN')??INITIAL),words=[];for(let node=x.moves.children[0];node;node=node.children[0]){let m=san.parseSan(b,node.data.san);if(!m||m.role)throw Error('illegal '+node.data.san);words.push(m.from|(m.to<<6)|((m.promotion?({knight:1,bishop:2,rook:3,queen:4})[m.promotion]:0)<<12));b.play(m)}return [hdr(x.headers),Array.from(s.toBinary()),words]})
}
function run(){let out=[];for(let i=0;i<corpus.length;i+=200)out.push(...runChunk(corpus.slice(i,i+200)));return out}
function trial(){const t=performance.now(),out=run(),ms=performance.now()-t;return{ms,digest:createHash('sha256').update(JSON.stringify(out)).digest('hex'),games:out.length,plies:out.reduce((s,x)=>s+x[2].length,0),out}}
const a=trial(),b=trial(),c=trial();fs.writeFileSync(arm+'-batch-'+corpus.length+'-outputs.json',JSON.stringify(c.out));delete a.out;delete b.out;delete c.out;
console.log(JSON.stringify({arm,cold,first:a,warm:[b,c],rss:process.resourceUsage().maxRSS}));
