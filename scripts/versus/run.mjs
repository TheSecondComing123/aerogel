/**
 * How a call holds up on bad lines, judged by what comes out of it.
 * node run.mjs <folder of clips.sh> <out.jsonl> <runs> [line ...]
 * What it needs is in call.mjs.
 */
import { appendFileSync, readFileSync } from 'node:fs';
import { LINES, LOOK, start, tell, wait } from './call.mjs';
import { judge } from './judge.mjs';

const [clips, out, runs, ...only] = process.argv.slice(2);
const gray = readFileSync(`${clips}/clip.gray`), SIZE = 640 * 360;
const frames = (n) => gray.subarray(n * SIZE, (n + 1) * SIZE);
const { net, url: room, join, close } = await start(clips);
/** What the browser itself counts, only to check the judge against. */
const counts = ({ page }) =>
	page.evaluate(async () => {
		const o = { all: 0, made: 0, frames: 0 };
		for (const pc of window.seen.pcs) if (pc.connectionState !== 'closed') for (const s of (await pc.getStats()).values()) if (s.type === 'inbound-rtp') {
			if (s.kind === 'video') o.frames += s.framesDecoded ?? 0;
			else { o.all += s.totalSamplesReceived ?? 0; o.made += (s.concealedSamples ?? 0) - (s.silentConcealedSamples ?? 0); }
		}
		return o;
	});
const calls = [];
async function once(name) {
	const { way, early, bad } = LINES[name];
	net.set(early ? way : {});
	const url = room();
	const good = await join('good', url);
	calls.push(good);
	await wait(3000);
	const poor = await join('bad', url);
	calls.push(poor);
	await wait(8000);
	net.set(way);
	if (bad) { await wait(bad); net.set({}); }
	const from = Date.now(), before = await Promise.all([counts(good), counts(poor)]);
	await wait(LOOK);
	const to = Date.now(), after = await Promise.all([counts(good), counts(poor)]);
	// So that what was said last can still arrive.
	await wait(1500);
	const [g, b] = [await tell(good), await tell(poor)];
	net.set({});
	const browsers = [0, 1].map((i) => ({ made: (100 * (after[i].made - before[i].made)) / (after[i].all - before[i].all), fps: (1000 * (after[i].frames - before[i].frames)) / (to - from) }));
	return { name, at: new Date().toISOString(), first: (b.first - poor.clicked) / 1000, up: { ...judge(b, g, from, to, frames), browser: browsers[0] }, down: { ...judge(g, b, from, to, frames), browser: browsers[1] } };
}

const todo = Array.from({ length: Number(runs) }, () => (only.length ? only : Object.keys(LINES)).map((name) => [Math.random(), name]).sort((a, b) => a[0] - b[0]).map(([, name]) => name)).flat();
const short = (d) => `missing ${d.missing.toFixed(1)}% (browser ${d.browser.made.toFixed(1)}) clean ${d.clean} late ${d.voiceLate.toFixed(0)}/${d.pictureLate.toFixed(0)} ms, ${d.fps.toFixed(1)} fps (${d.browser.fps.toFixed(1)}) freeze ${d.freeze.toFixed(1)} sharp ${d.sharp.toFixed(3)} width ${d.width}`;
for (const name of todo) {
	try {
		const got = await once(name);
		appendFileSync(out, JSON.stringify(got) + '\n');
		console.log(`${name} | first picture ${got.first.toFixed(2)} s\n   down: ${short(got.down)}\n   up:   ${short(got.up)}`);
	} catch (e) {
		console.log(name, 'FAILED', String(e).slice(0, 300));
		net.set({});
	}
	for (const { page } of calls.splice(0)) await page.context().close();
}
await close();
process.exit(0);
