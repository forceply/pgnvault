// Diagnostic cold initialization and repeated end-to-end wire calls (not native parser throughput).
import { performance } from 'node:perf_hooks';
import { readFile } from 'node:fs/promises';
import { createHash } from 'node:crypto';
import assert from 'node:assert/strict';
import { initialize,parse,split,headers,serialize } from '../pkg/node.js';
const source=await readFile(new URL('../fixtures/native-parity.pgn',import.meta.url),'utf8');
const collection=Array.from({length:100},()=>source).join('\n');
const start=performance.now();await initialize();const init=performance.now()-start;
const one=parse(source).games[0].game;const canonical=serialize(one);
function bench(name,fn,check){const times=[];let digest;for(let i=0;i<12;i++){const t=performance.now();const value=fn();times.push(performance.now()-t);check(value);const hash=createHash('sha256').update(JSON.stringify(value)).digest('hex');if(digest)assert.equal(hash,digest);digest=hash;}const warm=times.slice(1).sort((a,b)=>a-b);return {name,first_ms:times[0],warm_median_ms:warm[Math.floor(warm.length/2)],warm_p95_ms:warm[Math.ceil(.95*warm.length)-1],samples_ms:times,sha256:digest};}
const rows=[bench('split_200_records',()=>split(collection),r=>assert.equal(r.records.length,200)),bench('headers_one_record',()=>headers(canonical),r=>assert.ok(r.tags.length)),bench('parse_200_records',()=>parse(collection),r=>assert.equal(r.games.length,200)),bench('serialize_one_record',()=>serialize(one),r=>assert.ok(r.includes('e4')))];
console.log(JSON.stringify({runtime:process.version,platform:process.platform,arch:process.arch,collection_bytes:Buffer.byteLength(collection),cold_init_ms:init,peak_rss_kib:process.resourceUsage().maxRSS,benchmarks:rows},null,2));
