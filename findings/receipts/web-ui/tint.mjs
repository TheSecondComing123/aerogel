import { readFileSync } from 'node:fs';
import { color } from '../../../web/src/lib/color.ts';
const root = '../../../web/src';
const css = readFileSync(root + '/app.css', 'utf8');
const rec = readFileSync(root + '/lib/Record.svelte', 'utf8').match(/style:--color="(var\(--person-\{tint\}\))"/g);
console.log('Record.svelte:', rec);
for (let tint = 4; tint <= 11; tint++) console.log(tint, 'record:', `--person-${tint}`, css.includes(`--person-${tint}:`) ? 'defined' : 'UNDEFINED', '| tile:', color(tint));
