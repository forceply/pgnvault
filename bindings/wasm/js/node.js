import init from './pgnvault_wasm.js';
import { readFile } from 'node:fs/promises';
import { initializeWith } from './core.js';
export {PgnVaultError,isInitialized,limits,split,headers,headerFromTags,parse,parseMovetext,serialize,serializeMovetext} from './core.js';
/** Node default: one local read of the package-resident module. */
export const initialize = (input) => initializeWith(async () => {
  const module_or_path = input ?? await readFile(new URL('./pgnvault_wasm_bg.wasm', import.meta.url));
  await init({module_or_path});
});
