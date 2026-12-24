/** Native Rust synthetic screen -> encrypted SFU -> real Chrome decoder/compositor. */
import assert from 'node:assert/strict';
import { spawn, execFileSync } from 'node:child_process';
import { randomBytes } from 'node:crypto';
import { cpus, release, availableParallelism } from 'node:os';
import { createInterface } from 'node:readline';
import { setTimeout as wait } from 'node:timers/promises';
import { RoomServiceClient, TrackSource } from 'livekit-server-sdk';
import { chromium, type Page } from 'playwright-core';

const SITE = process.env.SITE ?? 'http://127.0.0.1:5173';
const SFU = 'http://127.0.0.1:7880';
const SECONDS = Number(process.env.SAMPLE_SECONDS ?? 10);
const COUNT = Number(process.env.COUNT ?? 3);
const NATIVE = process.env.NATIVE_SHARE_BIN;
const PATH = process.env.AEROGEL_SHARE_PATH ?? 'bgra';
assert(['bgra', 'nv12'].includes(PATH), 'AEROGEL_SHARE_PATH must be bgra or nv12');
const REQUESTED_FPS = Number(process.env.AEROGEL_SHARE_FPS ?? 15);
assert([15, 60].includes(REQUESTED_FPS), 'AEROGEL_SHARE_FPS must be 15 or 60');
const MAX_BITRATE = REQUESTED_FPS === 60 ? 16_000_000 : 3_000_000;
const TIMEOUT = 20_000;
assert.equal(new URL(SITE).hostname, '127.0.0.1', 'local dev only');
assert(Number.isInteger(SECONDS) && SECONDS >= 3 && SECONDS <= 60);
assert(Number.isInteger(COUNT) && COUNT >= 2 && COUNT <= 10);
assert(NATIVE, 'build and set NATIVE_SHARE_BIN to the native-share-bench example');

const rooms = new RoomServiceClient(SFU, 'devkey', 'secret');
const room = randomBytes(10).toString('hex');
const key = randomBytes(20).toString('base64url');

function installProbe() {
	type Presentation = { first?: number; firstTagged?: number; frames: number; ages: number[] };
	const probe = { peers: [] as RTCPeerConnection[], presented: {} as Record<string, Presentation> };
	Reflect.set(window, 'nativeScreenProbe', probe);
	const Peer = window.RTCPeerConnection;
	window.RTCPeerConnection = class extends Peer {
		constructor(config?: RTCConfiguration) { super(config); probe.peers.push(this); }
	};
	const seen = new WeakMap<HTMLVideoElement, string>();
	const canvas = Object.assign(document.createElement('canvas'), { width: 26, height: 1 });
	const pixels = canvas.getContext('2d', { willReadFrequently: true })!;
	// fake share's 26 cells: white, 24 timestamp bits (LSB first), black.
	function age(video: HTMLVideoElement, epoch: number) {
		pixels.drawImage(video, 0, video.videoHeight * 20 / 1800,
			video.videoWidth * 1872 / 2880, video.videoHeight * 28 / 1800, 0, 0, 26, 1);
		const rgba = pixels.getImageData(0, 0, 26, 1).data;
		const light = Array.from({ length: 26 }, (_, i) => rgba[i * 4]);
		if (light[0] < 180 || light[25] > 75 || light.some(v => v > 75 && v < 180)) return;
		const stamp = light.slice(1, 25).reduce((n, v, i) => n + Number(v >= 180) * 2 ** i, 0);
		const modulus = 2 ** 24;
		const elapsed = (Math.floor(epoch) % modulus - stamp + modulus) % modulus;
		return elapsed < 60_000 ? elapsed : undefined;
	}
	function observe() {
		const video = document.querySelector<HTMLVideoElement>('.tile.screen video');
		const track = (video?.srcObject as MediaStream | null)?.getVideoTracks()[0];
		if (!video || !track || seen.get(video) === track.id) return;
		seen.set(video, track.id);
		let lastRead = 0;
		const frame = (now: number, metadata: VideoFrameCallbackMetadata) => {
			if (!video.isConnected || (video.srcObject as MediaStream | null)?.getVideoTracks()[0]?.id !== track.id) return;
			if (document.visibilityState === 'visible' && metadata.width > 0 && metadata.height > 0) {
				const at = performance.timeOrigin + now;
				const row = probe.presented[track.id] ??= { frames: 0, ages: [] };
				row.first ??= at;
				row.frames++;
				// Sample a tiny row at most once a second after proving non-black content.
				// This is an approximate same-host optical age, not a capture API timing.
				if (row.firstTagged === undefined || now - lastRead >= 1_000) {
					lastRead = now;
					const ms = age(video, at);
					if (ms !== undefined) {
						row.firstTagged ??= at;
						row.ages.push(ms);
					}
				}
			}
			video.requestVideoFrameCallback(frame);
		};
		video.requestVideoFrameCallback(frame);
	}
	new MutationObserver(observe).observe(document, { childList: true, subtree: true });
	setInterval(observe, 50);
}

async function snapshot(page: Page) {
	return page.evaluate(async () => {
		const probe = Reflect.get(window, 'nativeScreenProbe');
		const video = document.querySelector<HTMLVideoElement>('.tile.screen video');
		const track = (video?.srcObject as MediaStream | null)?.getVideoTracks()[0];
		if (!video || !track) return;
		for (const pc of probe.peers as RTCPeerConnection[]) {
			const receiver = pc.getReceivers().find(r => r.track.id === track.id);
			if (!receiver) continue;
			const stats = await receiver.getStats();
			const inbound = [...stats.values()].filter(row => row.type === 'inbound-rtp' &&
				row.kind === 'video' && row.framesDecoded > 0);
			return {
				track: track.id, width: video.videoWidth, height: video.videoHeight,
				presentation: probe.presented[track.id] as { first?: number; firstTagged?: number; frames: number; ages: number[] } | undefined,
				stats: inbound.map(row => ({
					id: row.id, codec: stats.get(row.codecId)?.mimeType,
					timestamp: row.timestamp, bytes: row.bytesReceived, frames: row.framesDecoded,
					packetsLost: row.packetsLost, framesDropped: row.framesDropped,
					framesReceived: row.framesReceived, totalDecodeTime: row.totalDecodeTime,
					jitterBufferDelay: row.jitterBufferDelay, jitterBufferEmittedCount: row.jitterBufferEmittedCount,
					freezeCount: row.freezeCount, totalFreezesDuration: row.totalFreezesDuration,
					decoderImplementation: row.decoderImplementation, powerEfficientDecoder: row.powerEfficientDecoder
				}))
			};
		}
	});
}

const tokenResponse = await fetch(`${SITE}/api/token`, {
	method: 'POST', headers: { 'content-type': 'application/json' },
	body: JSON.stringify({ room, name: 'Native synthetic publisher' })
});
assert(tokenResponse.ok, 'local token API failed');
const { token, url } = await tokenResponse.json();
assert.equal(url, 'ws://127.0.0.1:7880');
const nativeEnv = { ...process.env };
delete nativeEnv.AEROGEL_FAKE_MIC;
const child = spawn(NATIVE, [], {
	env: { ...nativeEnv, AEROGEL_TOKEN: token, AEROGEL_URL: url, AEROGEL_KEY: key,
		AEROGEL_SHARE_PATH: PATH, AEROGEL_SHARE_FPS: String(REQUESTED_FPS), AEROGEL_SHARE_PROFILE: '1', AEROGEL_FAKE_SHARE: 'scroll', AEROGEL_NO_CAMERA: '1', AEROGEL_NO_AUDIO: '1' },
	stdio: ['pipe', 'pipe', 'pipe']
});
const events: string[] = [];
let spawnFailure: Error | undefined;
child.on('error', e => { spawnFailure = e; });
child.stdin.on('error', e => { spawnFailure = e; });
createInterface({ input: child.stderr }).on('line', line => {
	if (line.startsWith('share-profile ')) {
		console.log(JSON.stringify({ type: 'native-profile', line }));
	} else {
		console.error(line);
	}
});
createInterface({ input: child.stdout }).on('line', line => {
	events.push(line);
	console.log(JSON.stringify({ type: 'native-event', line }));
});
function command(value: string) {
	assert.equal(child.exitCode, null, 'native publisher exited');
	const at = Date.now();
	child.stdin.write(value + '\n');
	return at;
}
async function until<T>(check: () => T | undefined | Promise<T | undefined>, reason: string): Promise<T> {
	const deadline = Date.now() + TIMEOUT;
	while (Date.now() < deadline) {
		if (spawnFailure) throw spawnFailure;
		assert.equal(child.exitCode, null, 'native publisher exited');
		const found = await check();
		if (found !== undefined) return found;
		await wait(100);
	}
	throw new Error(reason);
}
let identity: string | undefined;
async function publication() {
	const people = await rooms.listParticipants(room);
	const publisher = people.find(p => p.name === 'Native synthetic publisher');
	identity ??= publisher?.identity;
	return publisher?.tracks.find(t => t.source === TrackSource.SCREEN_SHARE);
}

let browser: Awaited<ReturnType<typeof chromium.launch>> | undefined;
try {
	await until(() => events.includes('state Connected') ? true : undefined, 'native join failed');
	browser = await chromium.launch({
		channel: 'chrome',
		args: ['--use-fake-device-for-media-stream', '--use-fake-ui-for-media-stream', '--mute-audio',
			'--disable-background-timer-throttling', '--disable-renderer-backgrounding', '--disable-backgrounding-occluded-windows']
	});
	console.log(JSON.stringify({ type: 'environment', revision: execFileSync('git', ['rev-parse', 'HEAD'], { encoding: 'utf8' }).trim(),
		browser: browser.version(), arch: process.arch, platform: process.platform, release: release(),
		cpu: cpus()[0]?.model, logicalCPUs: availableParallelism(), input: 'native-synthetic-scroll', path: PATH, requestedFps: REQUESTED_FPS, configuredMaxBitrate: MAX_BITRATE, count: COUNT, seconds: SECONDS }));
	const context = await browser.newContext({ viewport: { width: 1600, height: 1000 }, permissions: ['camera', 'microphone'] });
	await context.addInitScript(installProbe);
	const page = await context.newPage();
	page.on('pageerror', e => console.error(e));
	await page.goto(`${SITE}/r/${room}#${key}`);
	for (const [on, off] of [['mute', 'unmute'], ['stop camera', 'start camera']]) {
		await page.getByRole('button', { name: on, exact: true }).click();
		await page.getByRole('button', { name: off, exact: true }).waitFor();
	}
	await page.fill('#name', 'Chrome viewer');
	await page.getByRole('button', { name: 'join', exact: true }).click();
	await page.locator('.bar').waitFor();
	const used = new Set<string>();
	for (let trial = 1; trial <= COUNT; trial++) {
		await page.evaluate(() => { Reflect.get(window, 'nativeScreenProbe').presented = {}; });
		const began = command('start');
		const published = await until(publication, 'no native screen publication');
		assert(!used.has(published.sid), 'restart reused a removed publication');
		used.add(published.sid);
		assert.equal(published.encryption, 1, 'native screen was not GCM encrypted');
		const picture = await until(async () => {
			const row = await snapshot(page);
			return row?.presentation?.firstTagged !== undefined && row.stats.length === 1 ? row : undefined;
		}, 'no decoded tagged native picture');
		assert.equal(picture.stats[0].codec, 'video/H264');
		const firstTagged = picture.presentation!.firstTagged!;
		assert(firstTagged >= began);
		console.log(JSON.stringify({ type: 'first-picture', trial, sid: published.sid,
			firstPaintedMs: picture.presentation!.first! - began, firstTaggedMs: firstTagged - began, width: picture.width, height: picture.height }));
		await wait(2_000); // Warm codec/congestion controller after first picture.
		const before = await snapshot(page);
		assert(before?.stats.length === 1 && before.presentation);
		for (let i = 0; i < SECONDS; i++) {
			await wait(1_000);
			console.log(JSON.stringify({ type: 'sample', trial, second: i + 1, ...(await snapshot(page)) }));
		}
		const after = await snapshot(page);
		assert(after?.stats.length === 1 && after.presentation);
		assert.equal(after.track, before.track);
		const a = before.stats[0], b = after.stats[0];
		assert.equal(a.id, b.id, 'RTP statistics changed source mid-trial');
		assert.equal(b.codec, 'video/H264');
		const duration = (b.timestamp - a.timestamp) / 1000;
		assert(duration > 0 && b.frames - a.frames >= 3 && b.bytes > a.bytes, 'remote H.264 stopped decoding');
		assert(after.presentation.frames > before.presentation.frames, 'decoded frames did not reach the compositor');
		console.log(JSON.stringify({ type: 'steady', trial, duration, decodedFps: (b.frames - a.frames) / duration,
			receivedKbps: (b.bytes - a.bytes) * 8 / duration / 1000,
			receivedFrames: b.framesReceived != null && a.framesReceived != null ? b.framesReceived - a.framesReceived : undefined,
			decodedFrames: b.frames - a.frames,
			droppedFrames: b.framesDropped != null && a.framesDropped != null ? b.framesDropped - a.framesDropped : undefined,
			decodeMsPerFrame: b.totalDecodeTime != null && a.totalDecodeTime != null ? (b.totalDecodeTime - a.totalDecodeTime) * 1000 / (b.frames - a.frames) : undefined,
			wallStartMs: a.timestamp, wallEndMs: b.timestamp,
			presentedFrames: after.presentation.frames - before.presentation.frames,
			freezeSeconds: b.totalFreezesDuration != null && a.totalFreezesDuration != null ? b.totalFreezesDuration - a.totalFreezesDuration : undefined,
			opticalAgeMs: after.presentation.ages.slice(before.presentation.ages.length),
			decoderImplementation: b.decoderImplementation, powerEfficientDecoder: b.powerEfficientDecoder }));
		if (trial === 1) {
			const n = events.length;
			command('switch');
			await until(() => events.slice(n).includes('sharing true') ? true : undefined, 'synthetic switch did not announce');
			assert.equal((await publication())?.sid, published.sid, 'switch replaced the active track');
			await until(async () => ((await snapshot(page))?.presentation?.frames ?? 0) > after.presentation!.frames ? true : undefined,
				'no presentation after synthetic switch');
		}
		const n = events.length;
		command('stop');
		await until(() => events.slice(n).includes('sharing false') ? true : undefined, 'native stop not acknowledged');
		await until(async () => !(await publication()) ? true : undefined, 'screen remained published');
		await page.locator('.tile.screen video').waitFor({ state: 'detached', timeout: TIMEOUT });
		console.log(JSON.stringify({ type: 'lifecycle', trial, removed: published.sid }));
	}
	command('leave');
	const status = await new Promise<number | null>((resolve, reject) => {
		if (child.exitCode !== null) return resolve(child.exitCode);
		const timer = setTimeout(() => reject(new Error('native leave timed out')), TIMEOUT);
		child.once('exit', code => { clearTimeout(timer); resolve(code); });
	});
	assert.equal(status, 0);
	assert(events.includes('ended HungUp'));
	assert(identity);
	console.log(JSON.stringify({ type: 'complete', trials: COUNT, source: 'native fake screen, real encrypted video', runnerPerformanceOnly: true }));
} finally {
	child.stdin.end();
	if (child.exitCode === null && child.signalCode === null) child.kill('SIGTERM');
	await browser?.close();
}
