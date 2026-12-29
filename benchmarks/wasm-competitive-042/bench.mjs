import fs from 'node:fs';
import {performance} from 'node:perf_hooks';
import {createHash} from 'node:crypto';
const arm=process.argv[2], corpus=JSON.parse(fs.readFileSync('games.json','utf8'));
const cold0=performance.now();
let pv, g, ep, mp, pp, ops, san, fen, cj, cm;
if(arm==='pv') {pv=await import('pgnvault'); await pv.initialize();g=await import('gigachess');await g.ensureZobristLoaded()}
if(['giga','echecs','mliebelt','pgnparser','cm'].includes(arm)){g=await import('gigachess');if(arm==='echecs')ep=await import('@echecs/pgn');if(arm==='mliebelt')mp=await import('@mliebelt/pgn-parser');if(arm==='pgnparser')pp=await import('pgn-parser');if(arm==='cm')cm=await import('cm-pgn')}
if(arm==='ops'){ops=await import('chessops/pgn');san=await import('chessops/san');fen=await import('chessops/fen')}
if(arm==='chessjs'){cj=await import('chess.js')}
const coldMs=performance.now()-cold0;
const INITIAL='rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1';
const sanText=m=>m.castling?(m.long?'O-O-O':'O-O')+ (m.checkmate?'#':m.check?'+':''):(m.piece==='pawn'?'':({knight:'N',bishop:'B',rook:'R',queen:'Q',king:'K'})[m.piece])+(m.from??'')+(m.capture?'x':'')+m.to+(m.promotion?'='+({knight:'N',bishop:'B',rook:'R',queen:'Q'})[m.promotion]:'')+(m.checkmate?'#':m.check?'+':'');
const header=h=>['Event','White','Black','Result'].map(x=>h instanceof Map?h.get(x):h[x]);
function coordinates(word,b){const from=word&63;let to=(word>>>6)&63;const fp=b.pieceAt(from),tp=b.pieceAt(to);if(fp?.role===5&&tp?.role===3&&fp.color===tp.color)to=(from&56)+(to>from?6:2);let a=i=>String.fromCharCode(97+(i&7))+((i>>>3)+1);return a(from)+a(to)+(' nbrq'[(word>>>12)&7]?.trim()??'')}
function replay(h,moves,start=INITIAL){let b=g.Board96.fromFen(start);let coords=[];for(let s of moves){let w=b.parseSan(s);if(w===null)throw Error('illegal '+s);coords.push(coordinates(w,b));if(!b.play(w))throw Error('illegal '+s)}return [header(h),coords,b.toFenWithLegalEp()]}
function one(p){
 if(arm==='pv'){let r=pv.parse(p);if(r.games.length!==1||r.coverage.errorRecords||r.coverage.incompleteRecords)throw Error('coverage');let x=r.games[0],b=g.Board96.fromBinary(Uint8Array.from(x.startBoard96)), coords=[];for(let m of x.game.line.moves){coords.push(coordinates(m.word,b));b.playTrusted(m.word)}return [header(Object.fromEntries(x.tags.map(t=>[t.name,t.value]))),coords,b.toFenWithLegalEp()]}
 if(arm==='giga'){let x=g.parsePgn(p);if(!x.ok)throw Error('giga parse');return replay(x.value.headers,x.value.moves.map(m=>m.san),x.value.headers.get('FEN'))}
 if(arm==='echecs'){let x=ep.parse(p);if(x.length!==1)throw Error('echecs count');let y=x[0];return replay(y.meta,y.moves.flatMap(([_,w,b])=>[w,b].filter(Boolean).map(sanText)),y.meta.FEN)}
 if(arm==='mliebelt'){let x=mp.parse(p,{startRule:'games'});if(x.length!==1)throw Error('mliebelt count');return replay(x[0].tags,x[0].moves.map(m=>m.notation.notation),x[0].tags.FEN)}
 if(arm==='pgnparser'){let x=pp.parse(p);if(x.length!==1)throw Error('pgnparser count');let h=Object.fromEntries(x[0].headers.map(t=>[t.name,t.value]));return replay(h,x[0].moves.map(m=>m.move),h.FEN)}
 if(arm==='ops'){let x=ops.parsePgn(p);if(x.length!==1)throw Error('ops count');let y=x[0],b=ops.startingPosition(y.headers).unwrap(),coords=[];for(let node=y.moves.children[0];node;node=node.children[0]){let m=san.parseSan(b,node.data.san);if(!m)throw Error('ops illegal '+node.data.san); // normalize internal king-rook castling to standard king destination
 let to=m.to; if(b.board.kingOf(b.turn)===m.from&&b.board.get(m.to)?.role==='rook'&&b.board.get(m.to)?.color===b.turn){to=(m.from&56)+(m.to>m.from?6:2)}let a=i=>String.fromCharCode(97+(i&7))+((i>>>3)+1);coords.push(a(m.from)+a(to)+(m.promotion?({knight:'n',bishop:'b',rook:'r',queen:'q'})[m.promotion]:''));b.play(m)}return [header(y.headers),coords,fen.makeFen(b.toSetup())]}
 if(arm==='chessjs'){let b=new cj.Chess();b.loadPgn(p,{strict:true});return [header(b.getHeaders()),b.history({verbose:true}).map(m=>m.from+m.to+(m.promotion??'')),b.fen()]}
 if(arm==='cm'){let x=new cm.Pgn(p);const m=x.history.moves;return[header(x.header.tags),m.map(y=>y.uci),g.Board96.fromFen(m.at(-1)?.fen??x.header.tags.FEN??INITIAL).toFenWithLegalEp()]}
}
function run(){let data=[], errors=[];const t=performance.now();for(let i=0;i<corpus.length;i++){try{data.push(one(corpus[i]))}catch(e){errors.push([i,String(e.message)]);data.push(null)}}let ms=performance.now()-t;return{ms,errors,digest:createHash('sha256').update(JSON.stringify(data)).digest('hex'),data}}
const a=run(),b=run(),c=run();fs.writeFileSync(arm+'-outputs.json',JSON.stringify(c.data));console.log(JSON.stringify({arm,coldMs,firstMs:a.ms,warm:[b.ms,c.ms],errors:c.errors,digest:c.digest,stable:a.digest===b.digest&&b.digest===c.digest,rss:process.resourceUsage().maxRSS}));
