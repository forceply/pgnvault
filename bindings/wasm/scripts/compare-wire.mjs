// Scope: valid annotated standard PGN; two different public models. Native canonical reparse verifies common logical line semantics.
import { pgnImport, pgnExport, buildTree } from 'gigachess/chesstree';
import { parse, serialize } from 'pgnvault';
const RECORD='[Event "Wire study"]\n[Site "Synthetic"]\n[Date "2026.12.28"]\n[Round "1"]\n[White "White"]\n[Black "Black"]\n[Result "*"]\n\n1. e4 {center} e5 (1... c5 $1 2. Nf3 d6 (2... Nc6)) 2. Nf3 Nc6 3. Bb5 a6 4. Ba4 Nf6 5. O-O Be7 $5 *';
const TINY='1. e4 e5 *';
export function compareWire(){
 const rows=[];
 function time(name, fn, units){const t=[];let value;for(let i=0;i<11;i++){const start=performance.now();value=fn();t.push(performance.now()-start);}const warm=t.slice(1).sort((a,b)=>a-b);rows.push({name,units,first_ms:t[0],warm_median_ms:(warm[4]+warm[5])/2,warm_p95_ms:warm[9]});return value;}
 const equal=(a,b)=>{if(JSON.stringify(a)!==JSON.stringify(b))throw Error('logical line mismatch');};
 const oldParse=text=>{const d=pgnImport(text);if(!d.treeParts.length)throw Error('legacy import failed');return d;};
 const oldWrite=data=>pgnExport.renderFullTxt({data,tree:buildTree(data.treeParts[0])});
 for(const [label,text,count] of [['tiny',TINY,1],['annotated_1',RECORD,1],['annotated_100',RECORD,100],['annotated_1000',RECORD,1000]]){
  const records=Array.from({length:count},()=>text);
  // Match independent per-record consumer requests, avoiding comparing a collection-forwarding API against a one-record-only API.
  const nativeGames=time(label+'_wasm_parse',()=>records.map(x=>parse(x).games[0].game),count);
  const legacyGames=time(label+'_js_parse',()=>records.map(oldParse),count);
  const a=time(label+'_wasm_write',()=>nativeGames.map(x=>serialize(x)),count);
  const b=time(label+'_js_write',()=>legacyGames.map(oldWrite),count);
  for(let i=0;i<count;i++)equal(parse(a[i]).games[0].game.line,parse(b[i]).games[0].game.line);
  const wire=JSON.stringify(nativeGames);time(label+'_json_decode_only',()=>JSON.parse(wire),count);time(label+'_json_encode_only',()=>JSON.stringify(nativeGames),count);
  if(count>1)time(label+'_wasm_collection_parse',()=>parse(records.join('\n\n')).games,count);
 }
 return {parity:'native canonical reparse lines matched (moves, annotations, nested RAVs); public models differ, GigaChess expands per-node FEN and SAN while PgnVault returns moves2',rows};
}
