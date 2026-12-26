/**
 * How a call holds up on bad lines, judged by what comes out of it.
 * node run.mjs <folder of clips.sh> <out.jsonl> <runs> [line ...]
 * Needs a call server that is only reachable through the relay, and the site of BUILT or web/build in front of it.
 */
import { spawn } from 'node:child_process';
import { randomBytes } from 'node:crypto';
import { appendFileSync, readFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import { fileURLToPath } from 'node:url';
import { judge } from './judge.mjs';
import { probe } from './probe.mjs';
import { relay } from './relay.mjs';

const web = fileURLToPath(new URL('../../web', import.meta.url));
const { chromium } = createRequire(web + '/package.json')('playwright-core');
const [clips, out, runs, ...only] = process.argv.slice(2);
const wait = (ms) => new Promise((r) => setTimeout(r, ms));

/** `way` from `after` on, `from` the start or not, and what comes `then`. */
const LINES = {
	good: { way: {} },
	'250k': { way: { kbps: 250, delay: 20, jitter: 5 } },
	'100k': { way: { kbps: 100, delay: 20, jitter: 5 } },
	'10% lost': { way: { loss: 0.1, delay: 20, jitter: 5 } },
	'20% lost': { way: { loss: 0.2, delay: 20, jitter: 5 } },
	'200 ms': { way: { delay: 100 }, early: true },
	'after 100k': { way: { kbps: 100, delay: 20, jitter: 5 }, bad: 30_000 }
};
const LOOK = 30_000;

const base = Number(process.env.PORT ?? 8040);
const net = relay({ tcp: base, tcpTo: base + 1, udp: base + 2, udpTo: base + 3 });
const site = spawn('node', ['build/index.js'], { cwd: process.env.BUILT ?? web, stdio: 'ignore', env: { ...process.env, PORT: String(base + 5), HOST: '127.0.0.1', ORIGIN: `http://localhost:${base + 5}`, LIVEKIT_URL: `ws://localhost:${base}`, LIVEKIT_API_KEY: 'devkey', LIVEKIT_API_SECRET: 'secret' } });
await wait(1500);

const gray = readFileSync(`${clips}/clip.gray`), SIZE = 640 * 360;
const frames = (n) => gray.subarray(n * SIZE, (n + 1) * SIZE);
const browser = (voice) =>
	chromium.launch({ channel: 'chrome', args: ['--mute-audio', '--enable-gpu', '--use-angle=metal', '--ignore-gpu-blocklist', '--autoplay-policy=no-user-gesture-required', '--use-fake-device-for-media-stream', '--use-fake-ui-for-media-stream', `--use-file-for-fake-audio-capture=${clips}/${voice}.wav`] });
const sides = { good: await browser('a'), bad: await browser('b') };

async function join(side, url) {
	net.now(side);
	const page = await (await sides[side].newContext({ viewport: { width: 1280, height: 800 }, bypassCSP: true, permissions: ['camera', 'microphone'] })).newPage();
	page.on('pageerror', (e) => console.log('PAGE', side, String(e)));
	await page.addInitScript(probe);
	await page.route('**/clip.mp4', (route) => route.fulfill({ path: `${clips}/clip.mp4` }));
	await page.goto(url);
	await page.locator('.mic', { hasText: 'mute' }).waitFor();
	await page.fill('#name', side);
	const clicked = Date.now();
	await page.keyboard.press('Enter');
	await page.locator('.bar').waitFor({ timeout: 30_000 });
	return { page, clicked };
}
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
const unpack = (text, As = Uint8Array) => { const b = Buffer.from(text, 'base64'); return new As(b.buffer.slice(b.byteOffset, b.byteOffset + b.byteLength)); };
async function tell({ page }) {
	const t = await page.evaluate(() => window.tell());
	for (const tape of [t.mic, t.heard]) tape.pcm = Float32Array.from(unpack(tape.pcm, Int16Array));
	return { ...t, stills: t.stills.map(([at, n, g]) => [at, n, unpack(g)]) };
}

async function once(name) {
	const { way, early, bad } = LINES[name];
	net.set(early ? way : {});
	const url = `http://localhost:${base + 5}/r/${randomBytes(8).toString('hex')}#${'k'.repeat(22)}`;
	const good = await join('good', url);
	await wait(3000);
	const poor = await join('bad', url);
	await wait(8000);
	net.set(way);
	if (bad) { await wait(bad); net.set({}); }
	const start = Date.now(), before = await Promise.all([counts(good), counts(poor)]);
	await wait(LOOK);
	const end = Date.now(), after = await Promise.all([counts(good), counts(poor)]);
	// So that what was said last can still arrive.
	await wait(1500);
	const [g, b] = [await tell(good), await tell(poor)];
	net.set({});
	for (const { page } of [good, poor]) await page.context().close();
	const browsers = [0, 1].map((i) => ({ made: (100 * (after[i].made - before[i].made)) / (after[i].all - before[i].all), fps: (1000 * (after[i].frames - before[i].frames)) / (end - start) }));
	return { name, at: new Date().toISOString(), first: (b.first - poor.clicked) / 1000, up: { ...judge(b, g, start, end, frames), browser: browsers[0] }, down: { ...judge(g, b, start, end, frames), browser: browsers[1] } };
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
}
await Promise.all(Object.values(sides).map((b) => b.close()));
net.close();
site.kill();
process.exit(0);
