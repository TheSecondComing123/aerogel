/** The middle and the range of every line of run.mjs: node table.mjs <out.jsonl> ... */
import { readFileSync } from 'node:fs';
import { median } from './judge.mjs';
const all = process.argv.slice(2).flatMap((file) => readFileSync(file, 'utf8').trim().split('\n').map((line) => JSON.parse(line)));
const of = (values, digits = 1) => {
	const real = values.filter(Number.isFinite).sort((a, b) => a - b);
	return real.length ? `${median(real).toFixed(digits)} (${real[0].toFixed(digits)} to ${real.at(-1).toFixed(digits)}${real.length < values.length ? `, ${values.length - real.length} never` : ''})` : 'never';
};
console.log('| line | way | runs | speech missing % | the browser says % | s until clean | voice late ms | pictures a second | longest freeze s | sharpness | first picture s |\n|---|---|---|---|---|---|---|---|---|---|---|');
for (const name of new Set(all.map((run) => run.name))) for (const way of ['down', 'up']) {
	const runs = all.filter((run) => run.name === name), each = (what) => runs.map((run) => run[way][what] ?? NaN);
	console.log(`| ${name} | ${way} | ${runs.length} | ${of(each('missing'))} | ${of(runs.map((run) => run[way].browser.made))} | ${of(each('clean'))} | ${of(each('voiceLate'), 0)} | ${of(each('fps'))} | ${of(each('freeze'))} | ${of(each('sharp'), 3)} | ${way === 'down' ? of(runs.map((run) => run.first), 2) : ''} |`);
}
