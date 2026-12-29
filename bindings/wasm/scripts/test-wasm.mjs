import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import { performance } from 'node:perf_hooks';
import { initialize, isInitialized, parse, split, headers, serialize, serializeMovetext, PgnVaultError, limits, parseMovetext } from '../pkg/node.js';
const source=await readFile(new URL('../fixtures/native-parity.pgn',import.meta.url),'utf8');
const e=new TextEncoder(),d=new TextDecoder();
const err=code=>error=>error instanceof PgnVaultError&&error.code===code;

test('initialization is shared, asynchronous and synchronous API guarded',async()=>{
  assert.equal(isInitialized(),false);
  assert.throws(()=>parse('1. e4 *'),err('not_initialized'));
  const a=initialize(),b=initialize();assert.equal(a,b);
  await Promise.all([a,b]);assert.equal(isInitialized(),true);
});
test('structural UTF-8 split retains exact BOM/CRLF gaps and duplicate tags',()=>{
  const text='\ufeff[Event "Café"]\r\n[Event "Deux"]\r\n\r\n1. e4 *\r\n\r\n[Event "β"]\n\n1. d4 *\n';
  const bytes=e.encode(text),result=split(bytes);assert.equal(result.records.length,2);
  let offset=0;
  for(const r of result.records){assert.equal(r.precedingGap.start,offset);assert.equal(r.precedingGap.end,r.range.start);assert.equal(d.decode(bytes.slice(r.range.start,r.range.end)),r.text);offset=r.range.end;}
  assert.equal(result.trailingGap.start,offset);assert.equal(result.trailingGap.end,bytes.length);
  assert.deepEqual(headers(result.records[0].text).tags.map(t=>[t.name,t.value]),[['Event','Café'],['Event','Deux']]);
  assert.equal(headers(result.records[0].text).movetext,'1. e4 *');
  assert.equal(headers('[Event "Only"]\n\n*').hasMovetext,false);
  assert.equal(split('1. e4').records[0].status,'incomplete');
});
test('typed full tree, annotations, canonical moves and source tags',()=>{
  const result=parse(source);assert.equal(result.games.length,2);
  const {game,startBoard96,startFen,tags}=result.games[0];
  assert.equal(game.header.white.name,'Alpha');assert.deepEqual(game.header.white_elo,{Value:2450});
  assert.equal(game.header.black_elo,'Missing');assert.equal(game.header.date.year,2024);
  assert.equal(startBoard96.length,96);assert.match(startFen,/ w /);
  assert.deepEqual(game.line.initial_comments,['initial']);
  const e4=game.line.moves[0];assert.equal(e4.word,1804);assert.deepEqual(e4.annotation.after,['after']);
  assert.deepEqual(e4.alternatives[0].moves[0].annotation.nags,[65535]);
  assert.equal(e4.alternatives[0].moves[1].alternatives.length,1);
  assert.ok(tags.some(t=>t.name==='XNote'&&t.value==='Unicode — α'));
  assert.equal(result.games[1].game.header.id,2);assert.match(result.games[1].startFen,/ b /);
  for(const record of result.games){
    const serialized=serialize(record.game);const reparsed=parse(serialized).games[0].game;
    // A one-game parse allocates ordinal 1; logical data otherwise identical.
    assert.deepEqual({...record.game,header:{...record.game.header,id:1}},reparsed);
    const movetext=serializeMovetext(record.game);assert.match(movetext,/\*$/);
    assert.doesNotMatch(serializeMovetext(record.game,{includeResult:false}),/\*$/);
  }
});
test('invalid bytes, malformed SAN, nonrepresentable writes and input limits fail explicitly',()=>{
  assert.throws(()=>split(new Uint8Array([0xff])),err('invalid_utf8'));
  assert.throws(()=>split('\ud800'),err('invalid_utf8'));
  assert.throws(()=>parse('1. e4 Qz9 *'),error=>error instanceof PgnVaultError);
  assert.throws(()=>parse('1. e4'),error=>error instanceof PgnVaultError);
  assert.equal(parse('1. e4',{allowIncomplete:true}).games[0].game.line.moves.length,1);
  assert.throws(()=>split(new Uint8Array(limits.inputBytes+1)),err('resource_limit'));
  assert.throws(()=>parse('1. e4 *',{madeUp:true}),err('invalid_options'));
  const game=parse('1. e4 *').games[0].game;game.line.moves[0].word=2060;
  assert.throws(()=>serialize(game),error=>error instanceof PgnVaultError);
  game.line.moves[0].word=0xffff;assert.match(serialize(game),/--/);
  const g=parse('1. e4 *').games[0].game;assert.doesNotMatch(serializeMovetext(g,{lineWidth:0,includeResult:false}),/\n/);
  assert.match(serialize(g,{lineEnding:'crlf'}),/\r\n/);
});
test('native reference parity when oracle receipt supplied',{skip:!process.env.PGNVAULT_NATIVE_PARITY},async()=>{
  const path=process.env.PGNVAULT_NATIVE_PARITY;
  const oracle=JSON.parse(await readFile(path,'utf8'));
  const actual=parse(source).games.map(g=>g.game);
  assert.deepEqual(actual,oracle.games);
  assert.deepEqual(actual.map(g=>serialize(g)),oracle.canonical);
});

test('publisher annotations and explicit start fragment use the shared native reader',()=>{
  const opts={publisherDialect:true,annotationWords:['quiet']};
  const g=parse('1. e4 -/+ quiet e5 *',opts).games[0].game;
  assert.deepEqual(g.line.moves[0].annotation.nags,[17]);
  assert.deepEqual(g.line.moves[0].annotation.after,['quiet']);
  assert.throws(()=>parse('1. e4 -/+ quiet e5 *'),e=>e instanceof PgnVaultError);
  assert.throws(()=>parse('1. e4 Qz9 e5 *',opts),e=>e instanceof PgnVaultError);
  const f=parseMovetext('1... c5 2. Nf3','rnbqkbnr/pppppppp/8/8/4P3/8/PPPP1PPP/RNBQKBNR b KQkq - 0 1',opts);
  assert.equal(f.game.line.moves.length,2);
  assert.deepEqual(parseMovetext('1... c5 2. Nf3',f.startFen).game.line,f.game.line);
  assert.deepEqual(parse('[Result "*"]\n\n1. e4',{allowIncomplete:true}).games[0].game.header.result,{Value:'Unfinished'});
  assert.equal(parse('1. e4',{allowIncomplete:true}).games[0].game.header.result,'Missing');
  assert.throws(()=>parseMovetext('1. e4 *\n\n1. d4 *','rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1'),e=>e instanceof PgnVaultError);
  assert.deepEqual(parse('[Result "*"]\n\n1. e4 *',{allowIncomplete:true}).games[0].game.header.result,{Value:'Unfinished'});assert.equal(f.termination,null);assert.match(f.startFen,/ b /);assert.deepEqual(f.tags,[]);
});

test('structured header edits use native tag validation and normalization',async()=>{
  const {headerFromTags}=await import('../pkg/node.js');
  const h=headerFromTags({White:'Alpha',Black:'Beta',Date:'2026.12.??',WhiteElo:'2450',Result:'*',XNote:'quote \" and \\ slash'},7);
  assert.equal(h.white.name,'Alpha');assert.equal(h.date.year,2026);assert.deepEqual(h.white_elo,{Value:2450});assert.deepEqual(h.result,{Value:'Unfinished'});assert.equal(h.mainline_plies,7);assert.equal(h.tags.XNote,'quote \" and \\ slash');
  assert.equal(headerFromTags({}).result,'Missing');
  assert.throws(()=>headerFromTags({Date:'bad'}),e=>e instanceof PgnVaultError);
  assert.throws(()=>headerFromTags({'Bad]':'x'}),e=>e instanceof PgnVaultError);
  assert.throws(()=>headerFromTags({XNote:'bad\nvalue'}),e=>e instanceof PgnVaultError);
});

test('cross-realm Uint8Array accepted; other view brands rejected', async () => {
  const {runInNewContext}=await import('node:vm');
  const Foreign=runInNewContext('Uint8Array');
  const foreign=Foreign.from(e.encode('1. e4 e5 *'));
  assert.equal(foreign instanceof Uint8Array,false);
  assert.deepEqual(parse(foreign),parse('1. e4 e5 *'));
  const wrong=runInNewContext('new Uint16Array([49,46,32,42])');
  Object.defineProperty(wrong,Symbol.toStringTag,{value:'Uint8Array'});
  assert.throws(()=>parse(wrong),err('invalid_options'));
  assert.throws(()=>parse(new DataView(new ArrayBuffer(8))),err('invalid_options'));
  // Real mixed-realm encoder output (e.g. Node TextEncoder inside jsdom).
  // Import in a pristine child because the wrapper captures one encoder at load.
  const {execFileSync}=await import('node:child_process');
  execFileSync(process.execPath,['--input-type=module','-e',`import {runInNewContext} from 'node:vm';import assert from 'node:assert/strict';const Real=globalThis.TextEncoder,Foreign=runInNewContext('Uint8Array');globalThis.TextEncoder=class extends Real{encode(x){return Foreign.from(super.encode(x))}};const p=await import('./pkg/node.js');await p.initialize();assert.equal(p.parse('1. d4 *').games[0].game.line.moves.length,1);assert.equal(p.headerFromTags({Result:'*'}).result.Value,'Unfinished');`],{cwd:new URL('..',import.meta.url)});
});

test('closing-brace semicolon roundtrip retains exact annotations and mandatory newline',()=>{
  const src='[Result "*"]\n\n;root }\n1. ;before }\ne4 ;after }\n(1. d4 ;alt }\n) e5 ;final }\n*';
  const game=parse(src).games[0].game;
  for(const lineEnding of ['lf','crlf']){
    const out=serialize(game,{lineEnding});
    assert.deepEqual(parse(out).games[0].game,game);
    assert.ok(serializeMovetext(game,{lineEnding,includeResult:false}).endsWith(lineEnding==='crlf'?'\r\n':'\n'));
  }
  const invalid=structuredClone(game);invalid.line.initial_comments.push('impossible }\nsecond line');
  assert.throws(()=>serialize(invalid),e=>e instanceof PgnVaultError);
});
