// Runs against the packed npm archive, not the source checkout.
import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { mkdtemp, readFile, writeFile, stat, rm, readdir } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join, resolve, extname } from 'node:path';
import { fileURLToPath } from 'node:url';
import { createServer } from 'node:http';
import { build } from 'vite';
import { chromium, webkit } from 'playwright';
const root=resolve(fileURLToPath(new URL('..',import.meta.url)));
const archive=resolve(process.argv[2]??'');assert.ok(archive.endsWith('.tgz'));
const temp=await mkdtemp(join(tmpdir(),'pgnvault-browser-consumer-'));
let server;
try{
  await writeFile(join(temp,'package.json'),JSON.stringify({type:'module',private:true}));
  execFileSync('npm',['install','--ignore-scripts','--no-audit','--no-fund',archive,'gigachess@0.8.0'],{cwd:temp,stdio:'inherit'});
  await writeFile(join(temp,'compare-wire.mjs'),await readFile(join(root,'scripts/compare-wire.mjs'),'utf8'));
  const sample=await readFile(join(root,'fixtures/native-parity.pgn'),'utf8');
  const semi='[Result \"*\"]\n\n1. ;before }\ne4 ;after }\n(1. d4 ;alt }\n) e5 *';
  // External Node consumer exercises export conditions and offline init.
  await writeFile(join(temp,'node.mjs'),`import assert from 'node:assert/strict';import {initialize,parse,serialize} from 'pgnvault';await initialize();const g=parse(${JSON.stringify(sample)}).games;assert.equal(g.length,2);assert.match(serialize(g[0].game),/e4/);console.log('packed Node consumer pass'); const {compareWire}=await import('./compare-wire.mjs');console.log(JSON.stringify({host:'node',benchmark:compareWire()}));`);
  execFileSync(process.execPath,[join(temp,'node.mjs')],{cwd:temp,stdio:'inherit'});
  // The same public import the Vite/WKWebView consumer uses. Exported WASM
  // asset must be emitted as a local URL, not loaded from a remote CDN.
  await writeFile(join(temp,'index.html'),'<!doctype html><meta charset="utf-8"><title>PgnVault offline browser verification</title><script type="module" src="/entry.js"></script>');
  await writeFile(join(temp,'entry.js'),`import wasmUrl from 'pgnvault/wasm?url';import {initialize,parse,split,serialize,parseMovetext,isInitialized,PgnVaultError} from 'pgnvault/web';import {compareWire} from './compare-wire.mjs';window.measureWire=compareWire;window.boot=async()=>{const a=initialize(wasmUrl);if(a!==initialize(wasmUrl))throw Error('duplicate initialization');await a;return isInitialized()};window.verify=(pgn)=>{const g=parse(pgn).games;const frame=document.createElement('iframe');document.body.append(frame);const foreign=frame.contentWindow.Uint8Array.from(new TextEncoder().encode(pgn));const cross=parse(foreign).games;frame.remove();if(JSON.stringify(cross)!==JSON.stringify(g))throw Error('cross-realm PGN parity mismatch');const r=split(pgn);let failure=false;try{parse('1. e4 Qz9 *')}catch(e){failure=e instanceof PgnVaultError}const fragment=parseMovetext('1... c5','rnbqkbnr/pppppppp/8/8/4P3/8/PPPP1PPP/RNBQKBNR b KQkq - 0 1');const semi=parse(${JSON.stringify(semi)}).games[0].game;const semicolon=JSON.stringify(parse(serialize(semi,{lineEnding:'crlf'})).games[0].game)===JSON.stringify(semi);return {games:g.map(x=>x.game),canonical:g.map(x=>serialize(x.game)),ranges:r.records.map(x=>x.range),failure,fragment:fragment.game.line.moves.length,semicolon};};`);
  await build({root:temp,configFile:false,logLevel:'warn',build:{target:'safari16',assetsInlineLimit:0}});
  const dist=join(temp,'dist'),assets=await readdir(join(dist,'assets'));assert.equal(assets.filter(x=>x.endsWith('.wasm')).length,1);
  const wasmFile=assets.find(x=>x.endsWith('.wasm'));assert.ok((await stat(join(dist,'assets',wasmFile))).size>0);
  server=createServer(async(req,res)=>{
    try{const rel=new URL(req.url,'http://localhost').pathname;const path=resolve(dist,'.'+(rel==='/'?'/index.html':rel));if(!path.startsWith(dist+'/'))throw Error('outside dist');const body=await readFile(path);res.setHeader('Content-Type',({'html':'text/html','js':'text/javascript','wasm':'application/wasm'})[extname(path).slice(1)]??'application/octet-stream');res.end(body);}catch{res.statusCode=404;res.end();}
  });
  await new Promise((ok,fail)=>server.listen(0,'127.0.0.1',ok).once('error',fail));const url='http://127.0.0.1:'+server.address().port;
  const native=JSON.parse(await readFile(process.env.PGNVAULT_NATIVE_PARITY,'utf8'));
  for(const [name,engine] of [['chromium',chromium],['webkit',webkit]]){
    const browser=await engine.launch({headless:true});
    try{const ctx=await browser.newContext();const page=await ctx.newPage();const requests=[];page.on('request',r=>requests.push(r.url()));await page.goto(url);await page.waitForFunction(()=>typeof window.boot==='function');const init=await page.evaluate(async()=>{const t=performance.now();if(!await window.boot())throw Error('not initialized');return performance.now()-t;});
      const result=await page.evaluate(pgn=>window.verify(pgn),sample);assert.deepEqual(result.games,native.games);assert.deepEqual(result.canonical,native.canonical);assert.equal(result.failure,true);assert.equal(result.fragment,1);assert.equal(result.semicolon,true);assert.equal(requests.filter(r=>r.endsWith('.wasm')).length,1);assert.ok(requests.every(r=>r.startsWith(url+'/')));
      await ctx.setOffline(true);const later=await page.evaluate(pgn=>window.verify(pgn),sample);assert.deepEqual(later,result);assert.equal(requests.filter(r=>r.endsWith('.wasm')).length,1);console.log(JSON.stringify({host:name,version:browser.version(),init_ms:init,one_local_wasm_request:true,offline_after_init:true,native_parity:true,cross_realm_parity:true,semicolon_parity:true,benchmark:await page.evaluate(()=>window.measureWire())}));
    }finally{await browser.close()}
  }
}finally{if(server)await new Promise(ok=>server.close(ok));await rm(temp,{recursive:true,force:true});}
