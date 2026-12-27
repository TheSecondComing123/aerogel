/** Aerogel in two or more browsers with only fake devices, some of them behind a bad line. Everything runs on this Mac. */
import { spawn } from 'node:child_process';
import { randomBytes } from 'node:crypto';
import { createRequire } from 'node:module';
import { fileURLToPath } from 'node:url';
import { probe } from './probe.mjs';
import { relay } from './relay.mjs';

const web = fileURLToPath(new URL('../../web', import.meta.url));
const { chromium } = createRequire(web + '/package.json')('playwright-core');
export const wait = (ms) => new Promise((r) => setTimeout(r, ms));
export const LOOK = 30_000;

/** `way` from `after` on, `early` from the start, and `bad` for how long before it is good again. */
export const LINES = {
	good: { way: {} },
	'2m': { way: { kbps: 2000, delay: 20, jitter: 5 } },
	'250k': { way: { kbps: 250, delay: 20, jitter: 5 } },
	'100k': { way: { kbps: 100, delay: 20, jitter: 5 } },
	'10% lost': { way: { loss: 0.1, delay: 20, jitter: 5 } },
	'20% lost': { way: { loss: 0.2, delay: 20, jitter: 5 } },
	'200 ms': { way: { delay: 100 }, early: true },
	jumpy: { way: { delay: 10, jitter: 120, loss: 0.01 } },
	'after 100k': { way: { kbps: 100, delay: 20, jitter: 5 }, bad: 30_000 },
	'cut 5 s': { way: { cut: true }, bad: 5_000 },
	'cut 20 s': { way: { cut: true }, bad: 20_000 },
	'cut 60 s': { way: { cut: true }, bad: 60_000 }
};

/** Needs a call server on `base + 1` and `base + 3` that is only reachable through the relay, and the site of BUILT or web/build. */
export async function start(clips, base = Number(process.env.PORT ?? 8040)) {
	const net = relay({ tcp: base, tcpTo: base + 1, udp: base + 2, udpTo: base + 3 });
	const site = spawn('node', ['build/index.js'], { cwd: process.env.BUILT ?? web, stdio: 'ignore', env: { ...process.env, PORT: String(base + 5), HOST: '127.0.0.1', ORIGIN: `http://localhost:${base + 5}`, LIVEKIT_URL: `ws://localhost:${base}`, LIVEKIT_API_KEY: 'devkey', LIVEKIT_API_SECRET: 'secret' } });
	await wait(1500);
	const browser = (voice) =>
		chromium.launch({ channel: 'chrome', args: ['--mute-audio', '--enable-gpu', '--use-angle=metal', '--ignore-gpu-blocklist', '--autoplay-policy=no-user-gesture-required', '--use-fake-device-for-media-stream', '--use-fake-ui-for-media-stream', `--use-file-for-fake-audio-capture=${clips}/${voice}.wav`] });
	const sides = { good: await browser('a'), bad: await browser('b') };
	return {
		net,
		url: () => `http://localhost:${base + 5}/r/${randomBytes(8).toString('hex')}#${'k'.repeat(22)}`,
		/** Someone on the good or the bad line. `also` runs in their page too, with what comes after it. */
		async join(side, url, also, about) {
			net.now(side);
			const page = await (await sides[side].newContext({ viewport: { width: 1280, height: 800 }, bypassCSP: true, permissions: ['camera', 'microphone'] })).newPage();
			page.on('pageerror', (e) => console.log('PAGE', side, String(e)));
			await page.addInitScript(probe);
			if (also) await page.addInitScript(also, about);
			await page.route('**/clip.mp4', (route) => route.fulfill({ path: `${clips}/clip.mp4` }));
			await page.goto(url);
			await page.locator('.mic', { hasText: 'mute' }).waitFor();
			await page.fill('#name', side);
			const clicked = Date.now();
			await page.keyboard.press('Enter');
			await page.locator('.bar').waitFor({ timeout: 30_000 });
			return { page, clicked };
		},
		async close() {
			await Promise.all(Object.values(sides).map((b) => b.close()));
			net.close();
			site.kill();
		}
	};
}

const unpack = (text, As = Uint8Array) => { const b = Buffer.from(text, 'base64'); return new As(b.buffer.slice(b.byteOffset, b.byteOffset + b.byteLength)); };
/** What someone's page wrote down. */
export async function tell({ page }) {
	const t = await page.evaluate(() => window.tell());
	for (const tape of [t.mic, t.heard]) tape.pcm = Float32Array.from(unpack(tape.pcm, Int16Array));
	return { ...t, stills: t.stills.map(([at, n, g]) => [at, n, unpack(g)]) };
}
