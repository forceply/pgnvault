import init from './pgnvault_wasm.js';
import { initializeWith } from './core.js';
export * from './core.js';
/** Browser default: load package-relative WASM once (or pass bundler URL/bytes/module). */
export const initialize = (input) => initializeWith(() => init(input === undefined ? undefined : {module_or_path: input}));
