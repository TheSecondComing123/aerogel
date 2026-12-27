import { readFileSync } from 'node:fs';
import { load } from '../../../web/src/lib/rules.ts';
import { chatBlocks } from '../../../web/src/lib/chat-format.ts';
await load(readFileSync('../../../web/src/lib/rules.wasm'));
const text = '[w](https://en.wikipedia.org/wiki/A_(b))';
console.log(text, '=>', JSON.stringify(chatBlocks(text)));
