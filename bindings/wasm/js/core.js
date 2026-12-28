import { invoke as nativeInvoke } from './pgnvault_wasm.js';

export class PgnVaultError extends Error {
  constructor(code, message, diagnostics = []) {
    super(message);
    this.name = 'PgnVaultError';
    this.code = code;
    this.diagnostics = diagnostics;
  }
}

let initialized = false;
let initializing;
export const isInitialized = () => initialized;
/** Shared successful initialization; a failed attempt is retryable. */
export function initializeWith(loader) {
  if (initialized) return Promise.resolve();
  if (!initializing) {
    initializing = Promise.resolve().then(loader).then(() => { initialized = true; })
      .catch(error => { initializing = undefined; throw error; });
  }
  return initializing;
}

const MAX_INPUT_BYTES = 8 * 1024 * 1024;
const MAX_JSON_BYTES = 24 * 1024 * 1024;
export const limits = Object.freeze({ inputBytes: MAX_INPUT_BYTES, jsonBytes: MAX_JSON_BYTES, records: 4096, totalMoves: 65_536, variationDepth: 24 });
const encoder = new TextEncoder();
// Typed-array identity is intrinsic, not prototype/realm identity. In mixed
// realms (iframes, jsdom + Node TextEncoder), instanceof rejects valid bytes.
// Invoke the TypedArray intrinsic tag getter rather than a spoofable own tag.
const typedArrayTag = Object.getOwnPropertyDescriptor(Object.getPrototypeOf(Uint8Array.prototype), Symbol.toStringTag).get;
function validUtf16(text) {
  if (typeof text.isWellFormed === 'function') return text.isWellFormed();
  for (let i=0; i<text.length; i++) {
    const c = text.charCodeAt(i);
    if (c>=0xd800 && c<=0xdbff) {
      if (++i>=text.length) return false;
      const low=text.charCodeAt(i);
      if(low<0xdc00 || low>0xdfff) return false;
    } else if(c>=0xdc00 && c<=0xdfff) return false;
  }
  return true;
}
function bytes(input,max) {
  if (typeof input === 'string') {
    if (input.length > max) throw new PgnVaultError('resource_limit','input byte budget exceeded');
    if (!validUtf16(input)) throw new PgnVaultError('invalid_utf8','unpaired UTF-16 surrogate');
    input = encoder.encode(input);
  }
  if (!ArrayBuffer.isView(input) || typedArrayTag.call(input) !== "Uint8Array") throw new PgnVaultError('invalid_options','expected string or Uint8Array');
  if (input.byteLength > max) throw new PgnVaultError('resource_limit','input byte budget exceeded');
  return input;
}
function call(op,input,options={},max=MAX_INPUT_BYTES) {
  if (!initialized) throw new PgnVaultError('not_initialized','Call and await initialize() once before using PgnVault');
  let opt;
  try { opt=JSON.stringify(options); } catch { throw new PgnVaultError('invalid_options','options must be serializable'); }
  if (typeof opt !== 'string' || opt.length>4096) throw new PgnVaultError('invalid_options','invalid options or options budget exceeded');
  const envelope = JSON.parse(nativeInvoke(op,bytes(input,max),opt));
  if (!envelope.ok) throw new PgnVaultError(envelope.error.code,envelope.error.message,envelope.error.diagnostics);
  return envelope.value;
}
/** Exact decoded UTF-8 byte ranges, with source record strings and diagnostics. */
export const split = (pgn, options={}) => call('split',pgn,{tolerant:true,...options});
/** Inspect one record, with ordered source tags and lexical movetext span. */
export const headers = (pgn, options={}) => call('headers',pgn,{tolerant:true,...options});
/** Checked native logical PGN parse; strict unless explicitly configured. */
export const parse = (pgn, options={}) => call('parse',pgn,options);
/** Parse a bare movetext line starting from a caller-supplied FEN. */
export const parseMovetext = (movetext, fen, options={}) => call('parseMovetext',movetext,{...options,fen});
function gameJson(game) {
  let data;
  try { data = JSON.stringify(game); } catch { throw new PgnVaultError('invalid_game','game must be a serializable ChessDB Game'); }
  if (typeof data !== 'string') throw new PgnVaultError('invalid_game','game must be a serializable ChessDB Game');
  return data;
}
export const serialize = (game, options={}) => call('serialize',gameJson(game),options,MAX_JSON_BYTES);
export const serializeMovetext = (game, {includeResult=true,...options}={}) => call(includeResult?'serializeMovetext':'serializeLine',gameJson(game),options,MAX_JSON_BYTES);

/** Normalize structured header edits using native PGN admission; no JS tag grammar. */
export const headerFromTags = (tags, mainlinePlies=0) => call('headerFromTags',gameJson({tags,mainlinePlies}));
