/** Warm-host, fresh-browser-context join benchmark. Local development only, no real devices. */
import assert from 'node:assert/strict';
import { randomBytes } from 'node:crypto';
import { execFileSync } from 'node:child_process';
import { availableParallelism, cpus, platform, release } from 'node:os';
import { RoomServiceClient, TrackSource } from 'livekit-server-sdk';
import { chromium, type Page } from 'playwright-core';

const SITE = process.env.SITE ?? 'http://localhost:5173';
const SFU = process.env.SFU ?? 'http://localhost:7880';
const COUNT = Number(process.env.COUNT ?? 20);
const STEADY_MS = Number(process.env.STEADY_MS ?? 2000);
const TIMEOUT = 15_000;
assert([SITE, SFU].every((url) => ['localhost', '127.0.0.1', '[::1]'].includes(new URL(url).hostname)), 'local dev servers only');
assert(Number.isSafeInteger(COUNT) && COUNT > 0 && Number.isSafeInteger(STEADY_MS) && STEADY_MS >= 1000);
const rooms = new RoomServiceClient(SFU, 'devkey', 'secret');

// No source modifications: trace peer creation before the app and measure the trusted form submit,
// not navigation, browser startup, camera permission prompts or Playwright click scheduling.
function watch() {
	type Probe = { peers: RTCPeerConnection[]; click?: number; video?: number; audio?: number; call?: number };
	const probe: Probe = { peers: [] };
	Reflect.set(window, 'joinProbe', probe);
	const Peer = window.RTCPeerConnection;
	window.RTCPeerConnection = class extends Peer {
		constructor(config?: RTCConfiguration) {
			super(config);
			probe.peers.push(this);
		}
	};
	document.addEventListener('submit', event => {
		if (event.target instanceof HTMLFormElement && event.target.querySelector('#name')) probe.click = performance.now();
	}, true);
	const seen = new WeakSet<HTMLVideoElement>();
	const watchDOM = () => {
		if (probe.click === undefined) return;
		if (probe.call === undefined && document.querySelector('.bar')) probe.call = performance.now() - probe.click;
		for (const video of document.querySelectorAll<HTMLVideoElement>('.place video:not(.mirrored)')) {
			if (seen.has(video)) continue;
			seen.add(video);
			video.requestVideoFrameCallback((now, meta) => {
				// This is presentation to the compositor, not merely a track subscription or loadedmetadata.
				if (probe.video === undefined && document.visibilityState === 'visible' && video.isConnected && meta.width > 0 && meta.height > 0 && meta.presentedFrames > 0)
					probe.video = now - probe.click!;
				else if (probe.video === undefined) {
					seen.delete(video);
					watchDOM();
				}
			});
		}
	};
	new MutationObserver(watchDOM).observe(document, { childList: true, subtree: true, attributes: true, attributeFilter: ['class'] });
	let checking = false;
	setInterval(async () => {
		if (probe.click === undefined || probe.audio !== undefined || checking) return;
		checking = true;
		try {
			for (const peer of probe.peers) {
				const stats = await peer.getStats();
				for (const stat of stats.values()) {
					// Encoded bytes or received packets alone can pass with the wrong key. Require
					// non-concealed samples, emitted jitter-buffer audio and positive audio energy.
					if (stat.type === 'inbound-rtp' && stat.kind === 'audio' &&
						stat.totalSamplesReceived > stat.concealedSamples &&
						stat.jitterBufferEmittedCount > 0 && stat.totalAudioEnergy > 0) {
						probe.audio = performance.now() - probe.click;
						return;
					}
				}
			}
		} finally { checking = false; }
	}, 25);
}

async function snapshot(page: Page) {
	return page.evaluate(async () => {
		const { peers, click, call, video, audio } = Reflect.get(window, 'joinProbe');
		const media = [];
		for (const peer of peers as RTCPeerConnection[]) {
			const report = await peer.getStats();
			for (const stat of report.values()) {
				if (stat.type !== 'inbound-rtp' || !['audio', 'video'].includes(stat.kind)) continue;
				media.push({
					id: stat.id, kind: stat.kind, timestamp: stat.timestamp,
					codec: report.get(stat.codecId)?.mimeType,
					bytesReceived: stat.bytesReceived, packetsReceived: stat.packetsReceived, packetsLost: stat.packetsLost,
					framesDecoded: stat.framesDecoded, framesDropped: stat.framesDropped, frameWidth: stat.frameWidth, frameHeight: stat.frameHeight,
					freezeCount: stat.freezeCount, totalFreezesDuration: stat.totalFreezesDuration,
					totalSamplesReceived: stat.totalSamplesReceived, concealedSamples: stat.concealedSamples,
					totalAudioEnergy: stat.totalAudioEnergy, jitterBufferEmittedCount: stat.jitterBufferEmittedCount,
					jitterBufferDelay: stat.jitterBufferDelay, jitter: stat.jitter,
				});
			}
		}
		return { click, call, video, audio, media, visible: document.visibilityState === 'visible' };
	});
}

const browser = await chromium.launch({
	...(process.env.CHROME ? { executablePath: process.env.CHROME } : { channel: 'chrome' }),
	args: ['--use-fake-device-for-media-stream', '--use-fake-ui-for-media-stream', '--mute-audio',
		'--disable-background-timer-throttling', '--disable-renderer-backgrounding', '--disable-backgrounding-occluded-windows']
});
const errors: string[] = [];
async function prepare(link: string, name: string) {
	const context = await browser.newContext({ viewport: { width: 1200, height: 800 }, permissions: ['camera', 'microphone'] });
	try {
		await context.addInitScript(watch);
		const page = await context.newPage();
		page.on('pageerror', e => errors.push(String(e)));
		await page.goto(link);
		await page.getByRole('button', { name: 'mute', exact: true }).waitFor({ timeout: TIMEOUT });
		await page.getByRole('button', { name: 'stop camera', exact: true }).waitFor({ timeout: TIMEOUT });
		await page.fill('#name', name);
		return page;
	} catch (e) {
		await context.close();
		throw e;
	}
}
async function enter(page: Page) {
	await page.bringToFront();
	await page.getByRole('button', { name: 'join', exact: true }).click();
	await page.locator('.bar').waitFor({ timeout: TIMEOUT });
}

function percentile(values: number[], p: number) {
	const sorted = values.toSorted((a,b) => a-b);
	if (sorted.length === 0) return undefined;
	return sorted[Math.ceil(p * sorted.length) - 1];
}

if (process.argv.includes('--probe')) {
	// This checks the in-browser form timestamp & rendered-frame observation, not RTP or a call.
	try {
		const page = await prepareProbe();
		await page.getByRole('button', { name: 'join', exact: true }).click();
		await page.waitForFunction(() => Reflect.get(window, 'joinProbe')?.video !== undefined, undefined, { timeout: 6000 }).catch(async e => {
			console.error(await page.evaluate(() => ({ p:Reflect.get(window,'joinProbe'), html:document.body.innerHTML, video:[...document.querySelectorAll('video')].map(v=>({w:v.videoWidth,t:v.currentTime,p:v.paused,frames:v.getVideoPlaybackQuality()})), visibility:document.visibilityState })));
			throw e;
		});
		const probe = await snapshot(page);
		assert(probe.click >= 0 && probe.call >= 0 && probe.video >= 0 && probe.audio === undefined && probe.media.length === 0);
		assert.equal(percentile([2, 1, 4, 3], .5), 2);
		assert.equal(percentile(Array.from({length:20}, (_,i) => i+1), .95), 19);
		assert.equal(percentile([], .95), undefined);
		console.log(JSON.stringify({type:'probe-only', simulatedCallUI: true, renderedLocalCanvas: true, noRTP: true, percentileChecks: 'passed'}));
	} finally { await browser.close(); }
	process.exit(0);
}
async function prepareProbe() {
	const context = await browser.newContext();
	await context.addInitScript(watch);
	const page = await context.newPage();
	await page.goto('data:text/html,' + encodeURIComponent('<form><input id="name"><button>join</button></form>'));
	await page.evaluate(() => {
		document.querySelector('form')!.addEventListener('submit', event => {
			event.preventDefault();
			const place = document.createElement('div');
			place.className = 'place';
			const bar = document.createElement('div');
			bar.className = 'bar';
			const video = document.createElement('video');
			video.muted = true;
			video.autoplay = true;
			video.playsInline = true;
			const canvas = document.createElement('canvas');
			canvas.width = 320;
			canvas.height = 180;
			const paint = canvas.getContext('2d')!;
			let frame = 0;
			setInterval(() => {
				paint.fillStyle = '#24415e';
				paint.fillRect(0,0,320,180);
				paint.fillStyle = '#f3b4c6';
				paint.fillRect(frame++ % 300,20,12,12);
			}, 50);
			video.srcObject = canvas.captureStream(20);
			place.append(video);
			document.body.append(place, bar);
		});
	});
	return page;
}

const trials: Record<'call'|'video'|'audio',number>[] = [];
let failures = 0;
try {
	console.log(JSON.stringify({ type: 'environment', revision: execFileSync('git', ['rev-parse', 'HEAD'], { encoding: 'utf8' }).trim(), browser: browser.version(), host: { platform:platform(), release:release(), cpu:cpus()[0]?.model, logicalCPUs:availableParallelism() }, count: COUNT, steadyMs: STEADY_MS }));
	// Make a preflight against the authenticated, local SFU; do not benchmark a failing app token path as media latency.
	await rooms.listRooms();
	const room = randomBytes(10).toString('hex');
	const key = randomBytes(20).toString('base64url');
	const link = `${SITE}/r/${room}#${key}`;
	const host = await prepare(link, 'Publisher');
	await enter(host);
	// Ensure the genuine camera and microphone publications are encrypted at the SFU.
	let encrypted = false;
	for (let i = 0; i < 50; i++) {
		const people = await rooms.listParticipants(room);
		const tracks = people.find(p => p.name === 'Publisher')?.tracks ?? [];
		// Protocol Encryption.Type.GCM = 1; TrackInfo from livekit-server-sdk contains encryption.
		encrypted = [TrackSource.CAMERA, TrackSource.MICROPHONE].every(source => tracks.some(t => t.source === source && t.encryption === 1));
		if (encrypted) break;
		await new Promise(r => setTimeout(r, 100));
	}
	assert(encrypted, 'publisher must actually publish GCM camera and microphone tracks');
	const onlyPublisher = async () => {
		for (let i=0; i<80; i++) {
			const people = await rooms.listParticipants(room);
			if (people.length === 1 && people[0].name === 'Publisher') return;
			await new Promise(r => setTimeout(r, 100));
		}
		throw new Error('previous viewer did not leave; cannot attribute incoming media to publisher');
	};
	for (let trial = 0; trial < COUNT; trial++) {
		let guest: Page | undefined;
		try {
			await onlyPublisher();
			guest = await prepare(link, 'Viewer');
			await enter(guest);
			await guest.waitForFunction(() => {
				const p = Reflect.get(window,'joinProbe');
				return p.video !== undefined && p.audio !== undefined && p.call !== undefined;
			}, undefined, { timeout: TIMEOUT });
			const first = await snapshot(guest);
			assert(first.visible, 'viewer must be visible');
			assert(first.media.some(s => s.kind === 'video' && s.codec?.toLowerCase() === 'video/h264' && s.framesDecoded > 0), 'no decoded H.264 video');
			await guest.waitForTimeout(STEADY_MS);
			const last = await snapshot(guest);
			assert(last.media.some(s => s.kind === 'video' && first.media.some(t => t.id === s.id && s.framesDecoded > t.framesDecoded)), 'video did not progress after first frame');
			assert(last.media.some(s => s.kind === 'audio' && first.media.some(t => t.id === s.id && s.totalSamplesReceived - s.concealedSamples > t.totalSamplesReceived - t.concealedSamples)), 'audio did not progress');
			trials.push({call:first.call,video:first.video,audio:first.audio});
			console.log(JSON.stringify({ type: 'trial', trial: trial + 1, first, last }));
		} catch (e) {
			failures++;
			console.log(JSON.stringify({ type:'failure', trial: trial + 1, error:String(e), state: guest ? await snapshot(guest).catch(() => undefined) : undefined }));
		} finally {
			if (guest) {
				await guest.getByRole('button', { name: 'leave', exact: true }).click({ timeout: 2000 }).catch(() => {});
				await guest.context().close();
			}
		}
	}
	// Wrong-key negative control: use a fresh context, identical room, valid but different key.
	await onlyPublisher();
	const wrong = await prepare(`${SITE}/r/${room}#${randomBytes(20).toString('base64url')}`, 'Wrong key');
	await enter(wrong);
	await host.locator('.note', { hasText: 'you and Wrong key have different links' }).waitFor({ timeout: TIMEOUT });
	await wrong.waitForTimeout(5000);
	const rejected = await snapshot(wrong);
	assert(rejected.call !== undefined && rejected.video === undefined && rejected.audio === undefined, 'wrong key decoded media or never joined');
	console.log(JSON.stringify({type:'wrong-key-control', joined: true, decodedAudio: false, renderedVideo: false, state:rejected}));
	await wrong.context().close();
	console.log(JSON.stringify({type:'summary', completed:trials.length, failures, timings:Object.fromEntries((['call','video','audio'] as const).map(k => [k, {medianNearestRank:percentile(trials.map(t=>t[k]),.5),p95NearestRank:percentile(trials.map(t=>t[k]),.95),min:percentile(trials.map(t=>t[k]),0.000001),max:percentile(trials.map(t=>t[k]),1)}])), pageErrors:errors}));
	assert.equal(failures, 0, 'benchmark had failed trials (do not ignore)');
	assert.deepEqual(errors, []);
} finally {
	await browser.close();
}
