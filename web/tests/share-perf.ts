/**
 * Local, synthetic screen-share benchmark. Needs the dev LiveKit and web servers.
 * pnpm exec node tests/share-perf.ts
 * SITE=http://localhost:5173 SLOW_KBPS=1500 SLOW_DELAY=60 SLOW_LOSS=1
 * Use --probe to verify the browser capture and stat collector with fixture counters (not a LiveKit call).
 */
import assert from 'node:assert/strict';
import { randomBytes } from 'node:crypto';
import { execFileSync } from 'node:child_process';
import { once } from 'node:events';
import { createServer } from 'node:http';
import { mkdir, writeFile } from 'node:fs/promises';
import { join as pathJoin } from 'node:path';
import { RoomServiceClient, TrackSource } from 'livekit-server-sdk';
import { chromium, type CDPSession, type Page } from 'playwright-core';
import { concurrentRuns, LOW, BASE, type Dimensions, type Pair } from './share-gate.ts';

type Presentation = { generation: number; trackId: string; counts: Record<string, number>; mediaTime: number };
type Workload = 'scroll' | 'mixed' | 'stress' | 'coherent' | 'fullmotion';
type FirstFrame = { at: number; size: [number, number]; mediaTime: number; image?: string; error?: string };
type Probe = Window & {
	firstFrames: Record<string, FirstFrame>;
	checkpoints: Record<string, FirstFrame>;
	benchmarkStart?: number;
	peers: RTCPeerConnection[];
	presentations: WeakMap<HTMLVideoElement, Presentation>;
	nextPresentation: number;
	share: { track: MediaStreamTrack; frames: number; timer: number; changedFraction?: number };
};

function install({ workload = 'scroll', fps = 15, evidence = false, quantify = false, height = 1440 }: { workload?: Workload; fps?: number; evidence?: boolean; quantify?: boolean; height?: number } = {}) {
	const self = window as unknown as Probe;
	self.peers = [];
	self.presentations = new WeakMap();
	self.nextPresentation = 0;
	self.firstFrames = {};
	self.checkpoints = {};
	// Watch before sharing starts: videoWidth alone is not evidence of presentation.
	const watched = new WeakSet<HTMLVideoElement>();
	const observe = () => {
		const video = document.querySelector<HTMLVideoElement>('.tile.screen video');
		if (!video || watched.has(video)) return;
		watched.add(video);
		const capture = (first: FirstFrame) => {
			if (!evidence) return;
			try {
				// Copy synchronously at this callback; PNG compression is asynchronous. Synthetic only.
				const image = document.createElement('canvas');
				// The fixed text strip is the top 192/1440 of the original scene. Keep it at
				// the actual decoded pixel scale; don't duplicate huge full-screen texture PNGs.
				image.width = first.size[0]; image.height = Math.ceil(first.size[1] * 192 / 1440);
				image.getContext('2d')!.drawImage(video, 0, 0, image.width, image.height, 0, 0, image.width, image.height);
				image.toBlob(blob => {
					if (!blob) { first.error = 'PNG encoding failed'; return; }
					const reader = new FileReader();
					reader.onload = () => { first.image = String(reader.result); };
					reader.onerror = () => { first.error = 'PNG reading failed'; };
					reader.readAsDataURL(blob);
				}, 'image/png');
			} catch (error) { first.error = String(error); }
		};
		const frame: VideoFrameRequestCallback = (_now, metadata) => {
			const key = `${metadata.width}x${metadata.height}`;
			const observed: FirstFrame = { at: performance.timeOrigin + performance.now(), size: [metadata.width, metadata.height], mediaTime: metadata.mediaTime };
			if (!self.firstFrames[key]) capture(self.firstFrames[key] = { ...observed });
			if (evidence && self.benchmarkStart !== undefined) {
				for (const checkpoint of [2000, 5000]) {
					if (observed.at - self.benchmarkStart >= checkpoint && !self.checkpoints[checkpoint]) {
						capture(self.checkpoints[checkpoint] = { ...observed });
					}
				}
			}
			if (video.isConnected) video.requestVideoFrameCallback(frame);
		};
		video.requestVideoFrameCallback(frame);
	};
	new MutationObserver(observe).observe(document, { childList: true, subtree: true });
	observe();
	const Peer = window.RTCPeerConnection;
	window.RTCPeerConnection = class extends Peer {
		constructor(config?: RTCConfiguration) {
			super(config);
			self.peers.push(this);
		}
	};
	// No real screen or sensitive content is captured, even if the app requests it.
	const capture = async () => {
		const scale = height / 1440;
		const canvas = Object.assign(document.createElement('canvas'), { width: Math.round(2560 * scale), height });
		const paint = canvas.getContext('2d')!;
		paint.scale(scale, scale);
		const stream = canvas.captureStream(0);
		const track = stream.getVideoTracks()[0] as CanvasCaptureMediaStreamTrack;
		const state: Probe['share'] = { track, frames: 0, timer: 0 };
		self.share = state;
		// Deliberately high-motion synthetic patch, to test congestion rather than compressibility.
		// Scroll-only real-world text may use << 1Mbps and cannot prove a 1.5Mbps cap.
		const noise = Object.assign(document.createElement('canvas'), { width: workload === 'fullmotion' ? 1280 : workload === 'mixed' ? 320 : 640, height: workload === 'fullmotion' ? 720 : workload === 'mixed' ? 180 : 360 });
		const nc = noise.getContext('2d')!;
		const pixels = nc.createImageData(noise.width, noise.height);
		let seed = 0x51ec7;
		if (workload === 'coherent' || workload === 'fullmotion') {
			// Fixed textured image, not fresh random noise per frame. Continuous camera motion
			// creates residuals an inter-frame encoder can exploit; the lower layer loses fine detail.
			for (let y = 0; y < noise.height; y++) {
				for (let x = 0; x < noise.width; x++) {
					const i = 4 * (y * noise.width + x);
					seed ^= seed << 13; seed ^= seed >>> 17; seed ^= seed << 5;
					const detail = Math.sin(x * 0.87 + y * 0.51) * 23 + Math.cos(x * 0.46 - y * 0.96) * 28 + (seed & 31) - 15;
					pixels.data[i] = 127 + Math.sin(x * 0.032) * 62 + detail;
					pixels.data[i + 1] = 128 + Math.cos(y * 0.048 + x * 0.015) * 66 + detail;
					pixels.data[i + 2] = 130 + Math.sin((x + y) * 0.043) * 68 + detail;
					pixels.data[i + 3] = 255;
				}
			}
			nc.putImageData(pixels, 0, 0);
		}
		// Pre-scale once, then pan via an unscaled crop. Avoid fixture-side per-frame interpolation.
		const scene = workload === 'fullmotion' ? Object.assign(document.createElement('canvas'), { width: Math.round(3072 * scale), height: Math.round(1800 * scale) }) : undefined;
		if (scene) scene.getContext('2d')!.drawImage(noise, 0, 0, scene.width, scene.height);
		let textureStep = -1;
		let firstPixels: Uint8ClampedArray | undefined;
		const frame = () => {
			// Keep 15fps scene-speed semantics even when requesting 60fps. Generated counters remain real.
			const phase = state.frames * 15 / fps;
			const y = phase * 6;
			if (scene) {
				// Whole-frame coherent motion: continuous triangle-wave translation without a wrap cut.
				const x = Math.abs(Math.round(phase * 12) % 1024 - 512);
				const offsetY = Math.round(180 + Math.sin(phase * 0.015) * 160);
				paint.drawImage(scene, Math.round(x * scale), Math.round(offsetY * scale), canvas.width, canvas.height, 0, 0, 2560, 1440);
			} else {
				paint.fillStyle = '#f8fafc';
				paint.fillRect(0, 0, 2560, 1440);
				paint.font = '24px monospace';
				paint.fillStyle = '#10243b';
				for (let row = -1; row <= 51; row++) {
					const line = row + Math.floor(y / 30);
					paint.fillText(`${String(line).padStart(5, '0')}    function draw(frame) { return frame * 17 + 42; }    // screen sharing benchmark`, 40, row * 30 - y % 30);
				}
				paint.fillRect(40 + (phase * 20) % 2300, 1300, 90, 40);
				if (workload === 'coherent') {
					paint.save();
					paint.beginPath(); paint.rect(0, 720, 2560, 720); paint.clip();
					paint.translate(1280 + Math.sin(phase * 0.07) * 112, 1080 + Math.cos(phase * 0.043) * 48);
					paint.rotate(Math.sin(phase * 0.036) * 0.19);
					paint.imageSmoothingEnabled = true;
					paint.drawImage(noise, -1700, -620, 3400, 1240);
					paint.restore();
				} else if (workload !== 'scroll') {
					// Mixed: a quarter-screen texture updated at 5 fps, while text keeps scrolling at 15 fps.
					const nextStep = Math.floor(phase / (workload === 'mixed' ? 3 : 1));
					if (nextStep !== textureStep) {
						textureStep = nextStep;
						for (let i = 0; i < pixels.data.length; i += 4) {
							seed ^= seed << 13; seed ^= seed >>> 17; seed ^= seed << 5;
							pixels.data[i] = seed & 255; pixels.data[i + 1] = seed >>> 8 & 255;
							pixels.data[i + 2] = seed >>> 16 & 255; pixels.data[i + 3] = 255;
						}
						nc.putImageData(pixels, 0, 0);
					}
					paint.imageSmoothingEnabled = false;
					if (workload === 'mixed') paint.drawImage(noise, 0, 720, 1280, 720);
					else paint.drawImage(noise, 0, 720, 2560, 720);
				}
			}
			if (evidence) {
				// Known fixed lines for blinded human review. No pixel-count/OCR proxy for readability.
				paint.fillStyle = '#f8fafc'; paint.fillRect(0, 0, 2560, 192);
				paint.fillStyle = '#10243b'; paint.textBaseline = 'alphabetic';
				paint.font = '64px monospace'; paint.fillText('amber 4297 violet', 40, 68);
				paint.font = '40px monospace'; paint.fillText('const speed = 17; return frame + 42;', 40, 122);
				paint.font = '24px monospace'; paint.fillText('function inspect(value) { return value === 73; }', 40, 168);
			}
			// Only in the local fixture probe (never in the real media benchmark).
			if (quantify && scene && state.frames < 2) {
				const pixels = paint.getImageData(0, 0, canvas.width, canvas.height).data;
				if (firstPixels) {
					let changed = 0;
					for (let i = 0; i < pixels.length; i += 4) {
						if (pixels[i] !== firstPixels[i] || pixels[i + 1] !== firstPixels[i + 1] || pixels[i + 2] !== firstPixels[i + 2]) changed++;
					}
					state.changedFraction = changed / (pixels.length / 4);
					firstPixels = undefined;
				} else firstPixels = pixels;
			}
			track.requestFrame();
			state.frames++;
		};
		frame();
		state.timer = window.setInterval(frame, 1000 / fps);
		track.addEventListener('ended', () => window.clearInterval(state.timer));
		return stream;
	};
	navigator.mediaDevices.getDisplayMedia = capture;
}

async function sample(page: Page, publisher: boolean) {
	return page.evaluate(async (publishing) => {
		const self = window as unknown as Probe;
		const video = document.querySelector<HTMLVideoElement>('.tile.screen video');
		const track = publishing ? self.share?.track : (video?.srcObject as MediaStream | null)?.getVideoTracks()[0];
		if (!track) return null;
		// Count only callbacks actually observed at their metadata's media-pixel size.
		// A dimension snapshot alone could hide a transient switch between samples.
		if (!publishing && video && (!self.presentations.has(video) || self.presentations.get(video)?.trackId !== track.id)) {
			const shown: Presentation = { generation: ++self.nextPresentation, trackId: track.id, counts: {}, mediaTime: -1 };
			self.presentations.set(video, shown);
			const next: VideoFrameRequestCallback = (_now, frame) => {
				if (self.presentations.get(video) !== shown || !video.isConnected) return;
				const size = `${frame.width}x${frame.height}`;
				shown.counts[size] = (shown.counts[size] ?? 0) + 1;
				shown.mediaTime = frame.mediaTime;
				video.requestVideoFrameCallback(next);
			};
			video.requestVideoFrameCallback(next);
		}
		const peers = self.peers;
		const peer = peers.find((pc) => (publishing ? pc.getSenders() : pc.getReceivers()).some((end) => end.track?.id === track.id));
		const end = (publishing ? peer?.getSenders() : peer?.getReceivers())?.find((end) => end.track?.id === track.id);
		if (!peer || !end) return null;
		const reports = await end.getStats();
		const all = await peer.getStats();
		const fields = [
			'kind', 'rid', 'frameWidth', 'frameHeight', 'framesPerSecond',
			'framesEncoded', 'framesSent', 'framesReceived', 'framesDecoded', 'framesDropped',
			'bytesSent', 'bytesReceived', 'packetsSent', 'packetsReceived', 'packetsLost',
			'frames', 'targetBitrate', 'totalEncodeTime', 'totalDecodeTime',
			'qualityLimitationReason', 'qualityLimitationDurations', 'encoderImplementation',
			'decoderImplementation', 'powerEfficientEncoder', 'freezeCount', 'totalFreezesDuration',
			'jitter', 'jitterBufferDelay', 'jitterBufferEmittedCount', 'roundTripTime',
			'nackCount', 'pliCount', 'retransmittedPacketsSent'
		];
		const result: Record<string, unknown>[] = [];
		for (const stat of reports.values()) {
			if (!['inbound-rtp', 'outbound-rtp', 'media-source', 'remote-inbound-rtp'].includes(stat.type)) continue;
			if (stat.kind !== 'video') continue;
			const codec = all.get(stat.codecId);
			result.push({ id: stat.id, type: stat.type, timestamp: stat.timestamp, codec: codec?.mimeType, fmtp: codec?.sdpFmtpLine,
				...Object.fromEntries(fields.filter((key) => stat[key] !== undefined).map((key) => [key, stat[key]])) });
		}
		const transport = [...all.values()].filter((stat) => stat.type === 'transport')
			.map((stat) => all.get(stat.selectedCandidatePairId)).find(Boolean);
		const localCandidate = all.get(transport?.localCandidateId);
		const remoteCandidate = all.get(transport?.remoteCandidateId);
		const rendered = !publishing && video ? self.presentations.get(video) : undefined;
		return {
			presentation: rendered ? { generation: rendered.generation, counts: { ...rendered.counts }, mediaTime: rendered.mediaTime,
				at: performance.timeOrigin + performance.now() } : undefined,
			time: performance.now(), produced: publishing ? self.share.frames : undefined, changedFraction: publishing ? self.share.changedFraction : undefined,
			picture: video ? [video.videoWidth, video.videoHeight] : undefined,
			capture: publishing ? [track.getSettings().width, track.getSettings().height, track.getSettings().frameRate] : undefined,
			encodings: publishing ? (end as RTCRtpSender).getParameters?.().encodings.map(e => ({ rid: e.rid, scaleResolutionDownBy: e.scaleResolutionDownBy, maxBitrate: e.maxBitrate, maxFramerate: e.maxFramerate, active: e.active, scalabilityMode: Reflect.get(e, 'scalabilityMode') })) : undefined,
			bwe: transport ? { availableOutgoingBitrate: transport.availableOutgoingBitrate, currentRoundTripTime: transport.currentRoundTripTime } : undefined,
			// Protocol only. Never dump candidate addresses; report the known test veth as a boolean.
			path: transport ? { protocol: localCandidate?.protocol, remoteMediaVeth: remoteCandidate?.address === '198.18.0.1',
				localMediaVeth: localCandidate?.address === '198.18.0.2' } : undefined,
			stats: result
		};
	}, publisher);
}

const SITE = process.env.SITE ?? 'http://localhost:5173';
const SLOW_KBPS = Number(process.env.SLOW_KBPS ?? 0);
const SLOW_DELAY = Number(process.env.SLOW_DELAY ?? 0);
const SLOW_LOSS = Number(process.env.SLOW_LOSS ?? 0);
const SECONDS = Number(process.env.SECONDS ?? 20);
const RECOVERY_SECONDS = Number(process.env.RECOVERY_SECONDS ?? 0);
const EXPECT_FULL_CONTROL = process.env.EXPECT_FULL_CONTROL === '1';
const WORKLOAD = (process.env.SHARE_WORKLOAD ?? 'scroll') as Workload;
const PROFILE = process.env.SHARE_PROFILE ?? 'baseline';
const DIAGNOSTIC_CODEC = process.env.DIAGNOSTIC_CODEC?.toLowerCase();
assert(!DIAGNOSTIC_CODEC || ['h264', 'vp9', 'av1'].includes(DIAGNOSTIC_CODEC));
assert(PROFILE !== 'single' || DIAGNOSTIC_CODEC, 'single profile is diagnostic only');
assert(['baseline', 'progressive', 'single'].includes(PROFILE), 'unknown share profile');
const SHARE_FPS = Number(process.env.SHARE_FPS ?? 15);
assert(Number.isInteger(SHARE_FPS) && SHARE_FPS >= 5 && SHARE_FPS <= 60);
const SHARE_HEIGHT = Number(process.env.SHARE_HEIGHT ?? 1440);
assert([1080, 1440].includes(SHARE_HEIGHT), 'use only 1080p or 1440p source dimensions');
const HIGH: Dimensions = [SHARE_HEIGHT * 16 / 9, SHARE_HEIGHT];
const EVIDENCE_DIR = process.env.STARTUP_EVIDENCE_DIR;
const FIXTURE = { workload: WORKLOAD, fps: SHARE_FPS, evidence: !!EVIDENCE_DIR, quantify: process.argv.includes('--probe'), height: SHARE_HEIGHT };
const scales = PROFILE === 'progressive' ? (SHARE_HEIGHT === 1080 ? [1, 1.5, 3] : [1, 2, 4]) : PROFILE === 'single' ? [1] : [1, 2];
const weakSize = PROFILE === 'progressive' ? BASE : LOW;
const ceilings = (env: string | undefined, defaults: number[]) => {
	const values = env ? env.split(',').map(Number) : defaults;
	assert(values.length === scales.length && values.every(v => Number.isFinite(v) && v > 0));
	return values;
};
const expectedBitrates = ceilings(process.env.EXPECT_MAX_BITRATES, PROFILE === 'progressive' ? [3_000_000, 750_000, 200_000] : PROFILE === 'single' ? [16_000_000] : [3_000_000, 750_000]);
const expectedFramerates = ceilings(process.env.EXPECT_MAX_FRAMERATES, scales.map(() => 15));
const JOIN_TIMEOUT = Number(process.env.JOIN_TIMEOUT_MS ?? (SLOW_KBPS ? 90_000 : 30_000));
assert(Number.isInteger(JOIN_TIMEOUT) && JOIN_TIMEOUT >= 15_000 && JOIN_TIMEOUT <= 180_000);
const BENCHMARK_NETWORK = process.env.BENCHMARK_NETWORK === '1';
const EXTERNAL_SHAPER = process.env.EXTERNAL_SHAPER === '1';
const SLOW_CDP = process.env.SLOW_CDP;
assert(!EXTERNAL_SHAPER || (BENCHMARK_NETWORK && SLOW_CDP), 'external shaper requires the isolated test network');
assert(!RECOVERY_SECONDS || !EXTERNAL_SHAPER || process.env.RECOVERY_HOOK, 'external recovery needs a local recovery hook');
assert(['scroll', 'mixed', 'stress', 'coherent', 'fullmotion'].includes(WORKLOAD));
assert(Number.isInteger(RECOVERY_SECONDS) && (RECOVERY_SECONDS === 0 || RECOVERY_SECONDS >= 6));
assert(!RECOVERY_SECONDS || SLOW_KBPS > 0, 'recovery needs a nonzero shaping cap');
assert(!EXPECT_FULL_CONTROL || (!SLOW_KBPS && !SLOW_DELAY && !SLOW_LOSS), 'full control must be unshaped');
assert(!(SLOW_KBPS || EXPECT_FULL_CONTROL) || SECONDS >= 6, 'layer benchmark needs at least six seconds');
assert([SLOW_KBPS, SLOW_DELAY, SLOW_LOSS, SECONDS].every(Number.isFinite));
assert((SLOW_KBPS === 0 || SLOW_KBPS >= 100) && SLOW_KBPS < 3000 && SLOW_DELAY >= 0 && SLOW_LOSS >= 0 && SLOW_LOSS <= 100 && Number.isInteger(SECONDS) && SECONDS >= 3);
// This is a developer workload, never a production room.
const host = new URL(SITE).hostname;
assert(['localhost', '127.0.0.1', '[::1]'].includes(host) || (BENCHMARK_NETWORK && host === '198.18.0.1' && new URL(SITE).protocol === 'http:'), 'developer workload must use loopback or the reserved namespace-test address');
if (SLOW_CDP) assert(BENCHMARK_NETWORK && new URL(SLOW_CDP).hostname === '198.18.1.2' && new URL(SLOW_CDP).protocol === 'http:', 'slow browser CDP must be on the isolated control veth');
const probe = process.argv.includes('--probe');
if (SHARE_HEIGHT === 1080) assert(probe || (DIAGNOSTIC_CODEC === 'h264' && EXPECT_FULL_CONTROL && !SLOW_KBPS && PROFILE === 'progressive'), '1080p is a diagnostic-only H264 motion comparison');
const networkOnly = process.argv.includes('--network-probe');
const SFU = process.env.SFU ?? 'http://127.0.0.1:7880';
if (DIAGNOSTIC_CODEC) {
	assert(['localhost', '127.0.0.1', '[::1]'].includes(new URL(SFU).hostname) &&
		['localhost', '127.0.0.1', '[::1]'].includes(host) && !SLOW_KBPS && !BENCHMARK_NETWORK &&
		!EXTERNAL_SHAPER && !probe && !networkOnly && SHARE_FPS === 60, 'diagnostic codecs are loopback-only, real media tests');
}
assert(!networkOnly || (!probe && SLOW_KBPS > 0), 'network preflight requires a nonzero cap');
const browser = await chromium.launch({
	...(process.env.CHROME ? { executablePath: process.env.CHROME } : { channel: 'chrome' }),
	args: ['--mute-audio', '--use-fake-device-for-media-stream', '--use-fake-ui-for-media-stream',
		'--disable-background-timer-throttling', '--disable-renderer-backgrounding', '--disable-backgrounding-occluded-windows',
		...(BENCHMARK_NETWORK ? [`--unsafely-treat-insecure-origin-as-secure=${new URL(SITE).origin}`] : [])]
});

let slowBrowser: Awaited<ReturnType<typeof chromium.connectOverCDP>> | undefined;
const slowContexts: Awaited<ReturnType<typeof browser.newContext>>[] = [];
async function isolatedSlow() {
	if (!SLOW_CDP) return browser;
	if (slowBrowser) return slowBrowser;
	const endpoint = new URL(SLOW_CDP);
	const response = await fetch(new URL('/json/version', endpoint));
	assert(response.ok, 'isolated browser debugging endpoint unavailable');
	const version = await response.json() as { webSocketDebuggerUrl: string };
	const ws = new URL(version.webSocketDebuggerUrl);
	// A debugger behind the namespace-local proxy may advertise its loopback listener.
	ws.host = endpoint.host;
	return (slowBrowser = await chromium.connectOverCDP(ws.href));
}
const sessions = new WeakMap<Page, CDPSession>();
async function shape(page: Page, active: boolean) {
	let session = sessions.get(page);
	if (!session) {
		session = await page.context().newCDPSession(page);
		sessions.set(page, session);
		await session.send('Network.enable');
	}
	await session.send('Network.emulateNetworkConditions', {
		offline: false, latency: active ? SLOW_DELAY : 0, downloadThroughput: active && SLOW_KBPS ? SLOW_KBPS * 125 : -1,
		uploadThroughput: -1, packetLoss: active ? SLOW_LOSS : 0
	});
}
async function clearShape(page: Page) {
	if (!EXTERNAL_SHAPER) return shape(page, false);
	const hook = process.env.RECOVERY_HOOK;
	assert(hook, 'external recovery needs a local hook');
	console.log(JSON.stringify({ externalRecovery: execFileSync(hook, [], { encoding: 'utf8' }).trim() }));
}
async function freshPage(slow = false) {
	const context = await (slow ? await isolatedSlow() : browser).newContext({ viewport: { width: 1600, height: 1000 }, deviceScaleFactor: 2, permissions: ['camera', 'microphone'] });
	if (slow && slowBrowser) slowContexts.push(context);
	const page = await context.newPage();
	// Set network conditions on this target before navigation or creating a peer.
	if (slow && !EXTERNAL_SHAPER && (SLOW_KBPS || SLOW_DELAY || SLOW_LOSS)) await shape(page, true);
	await page.addInitScript(install, FIXTURE);
	return page;
}

/** Calibrate the requested CDP HTTP cap and confirm the untouched viewer is uncapped.
 * HTTP calibration is necessary but not sufficient to verify a WebRTC cap. */
async function preflight(fast: Page, slow: Page, active = true) {
	if (!SLOW_KBPS) return;
	const payload = Buffer.alloc(Math.max(128 * 1024, Math.ceil(SLOW_KBPS * 125 * 3)));
	const server = createServer((request, response) => {
		response.setHeader('cache-control', 'no-store');
		if (request.url === '/payload') {
			response.setHeader('content-length', payload.length);
			response.end(payload);
		} else {
			response.setHeader('content-type', 'text/html');
			response.end('<!doctype html><body>network preflight</body>');
		}
	});
	const listen = BENCHMARK_NETWORK ? '198.18.0.1' : '127.0.0.1';
	server.listen(0, listen);
	await once(server, 'listening');
	const address = server.address();
	assert(address && typeof address !== 'string');
	const url = `http://${listen}:${address.port}`;
	try {
		const measure = async (page: Page) => {
			await page.goto(url);
			return page.evaluate(async () => {
				const start = performance.now();
				const bytes = (await (await fetch('/payload', { cache: 'no-store' })).arrayBuffer()).byteLength;
				return { bytes, kbps: bytes * 8 / (performance.now() - start) };
			});
		};
		const [control, limited] = await Promise.all([measure(fast), measure(slow)]);
		console.log(JSON.stringify({ preflight: 'http', active, targetKbps: SLOW_KBPS, control, limited }));
		assert(control.bytes === payload.length && limited.bytes === payload.length, 'incomplete preflight payload');
		assert(control.kbps > SLOW_KBPS * 1.5, 'fast viewer did not beat slow cap');
		if (active) assert(limited.kbps <= SLOW_KBPS * 1.3, 'HTTP cap not effective');
		else assert(limited.kbps > SLOW_KBPS * 1.5, 'HTTP cap did not clear');
	} finally {
		server.closeAllConnections();
		await new Promise<void>((done) => server.close(() => done()));
	}
}

async function join(page: Page, name: string, link: string, phase = 'initial') {
	// Only synthetic benchmark rooms are loaded. Don't dump URL fragments or tokens.
	const started = Date.now(), events: { type: string; text: string }[] = [];
	const record = (type: string, text: string) => {
		if (events.length < 20) events.push({ type, text: text.replace(/https?:\/\/[^\s]+/g, '[url]').slice(0, 200) });
	};
	const browserError = (error: Error) => record('pageerror', error.message);
	const requestFailed = (request: import('playwright-core').Request) => record('requestfailed', `${request.resourceType()}: ${request.failure()?.errorText}`);
	const consoleError = (message: import('playwright-core').ConsoleMessage) => { if (message.type() === 'error') record('console', message.text()); };
	page.on('pageerror', browserError).on('requestfailed', requestFailed).on('console', consoleError);
	let step = 'navigation';
	try {
		await page.goto(link, { waitUntil: 'domcontentloaded', timeout: JOIN_TIMEOUT });
		// Isolate the share: switch both devices off before joining rather than briefly publishing them.
		for (const [on, off] of [['mute', 'unmute'], ['stop camera', 'start camera']]) {
			step = on;
			await page.getByRole('button', { name: on, exact: true }).click({ timeout: JOIN_TIMEOUT });
			await page.getByRole('button', { name: off, exact: true }).waitFor({ timeout: JOIN_TIMEOUT });
		}
		step = 'join';
		await page.fill('#name', name, { timeout: JOIN_TIMEOUT });
		await page.keyboard.press('Enter');
		await page.locator('.bar').waitFor({ timeout: JOIN_TIMEOUT });
		console.log(JSON.stringify({ phase, role: name, joinedAfterMs: Date.now() - started }));
		return page;
	} catch (error) {
		const snapshot = await Promise.race([page.evaluate(() => {
			const resources = performance.getEntriesByType('resource') as PerformanceResourceTiming[];
			const timing = performance.getEntriesByType('navigation')[0] as PerformanceNavigationTiming | undefined;
			return { ready: document.readyState, secure: isSecureContext, mediaDevices: !!navigator.mediaDevices,
				nameInput: !!document.querySelector('#name'), buttons: [...document.querySelectorAll('button')].slice(0, 20).map(b => ({ text: b.innerText.trim().slice(0, 80), disabled: b.disabled })),
				body: document.body?.innerText.slice(0, 400), resources: resources.length,
				resourceBytes: resources.reduce((n, r) => n + r.transferSize, 0), scriptResources: resources.filter(r => r.initiatorType === 'script').length,
				navigationMs: timing?.domContentLoadedEventEnd };
		}).catch(() => null), new Promise<null>(resolve => setTimeout(() => resolve(null), 3000))]);
		console.log(JSON.stringify({ phase, role: name, joinFailedAt: step, elapsedMs: Date.now() - started, snapshot, events }));
		throw error;
	} finally {
		page.off('pageerror', browserError).off('requestfailed', requestFailed).off('console', consoleError);
	}
}

type Snapshot = Awaited<ReturnType<typeof sample>>;
function bitrate(first: Snapshot, last: Snapshot, type: string, highOnly = false) {
	const field = type === 'outbound-rtp' ? 'bytesSent' : 'bytesReceived';
	const rates = last?.stats.filter((stat) => stat.type === type).flatMap((stat) => {
		const before = first?.stats.find((old) => old.id === stat.id);
		if (!before) return [];
		const duration = Number(stat.timestamp) - Number(before.timestamp);
		const bytes = Number(stat[field]) - Number(before[field]);
		if (!(duration > 0 && bytes >= 0)) return [];
		return [{ width: Number(stat.frameWidth) || 0, kbps: bytes * 8 / duration }];
	}) ?? [];
	if (!rates.length) return undefined;
	if (highOnly) return rates.filter((rate) => rate.width >= (last?.capture?.[0] ?? Infinity) * 0.9).sort((a, b) => b.width - a.width || b.kbps - a.kbps)[0]?.kbps;
	return rates.reduce((sum, rate) => sum + rate.kbps, 0);
}

/** Reject underutilized or unseparated RTP runs, even when the HTTP cap looked fine. */
function mediaGate(target: number, high?: number, fast?: number, slow?: number) {
	return high !== undefined && fast !== undefined && slow !== undefined &&
		high > target * 1.1 && fast > target * 1.1 && slow <= target * 1.25;
}

async function startup(viewer: Page, i: number, start: number) {
	const deadline = start + 15_000;
	let decoded: { at: number; size: number[]; frames: number } | undefined;
	let presented: Omit<FirstFrame, 'image' | 'error'> | undefined;
	let last: Snapshot = null;
	for (;;) {
		last = await sample(viewer, false);
		const inbound = last?.stats.find(s => s.type === 'inbound-rtp' && Number(s.framesDecoded) > 0);
		if (!decoded && inbound) decoded = { at: Date.now(), size: [Number(inbound.frameWidth), Number(inbound.frameHeight)], frames: Number(inbound.framesDecoded) };
		presented = await viewer.evaluate(() => {
			const first = Object.values((window as unknown as Probe).firstFrames).sort((a, b) => a.at - b.at)[0];
			return first ? { at: first.at, size: first.size, mediaTime: first.mediaTime } : undefined;
		});
		if ((decoded && presented) || Date.now() >= deadline) break;
		await new Promise(resolve => setTimeout(resolve, 100));
	}
	const success = !!decoded && !!presented && decoded.at <= deadline && presented.at <= deadline;
	console.log(JSON.stringify({ startup: true, viewer: i, success, decodePollMs: 100,
		firstDecodedObservedAfterMs: decoded ? decoded.at - start : null, decodedSize: decoded?.size, decodedFramesAtObservation: decoded?.frames,
		firstPictureObservedAfterMs: presented ? presented.at - start : null, presentedSize: presented?.size, firstPresentedMediaTime: presented?.mediaTime,
		deadlineMs: 15000, last }));
	return success;
}

async function evidence(viewers: Page[], start: number, phase: string) {
	if (!EVIDENCE_DIR) return;
	await mkdir(EVIDENCE_DIR, { recursive: true });
	for (const [i, viewer] of viewers.entries()) {
		// Wait briefly for PNG compression without delaying the timestamp observation.
		await viewer.waitForFunction(() => [...Object.values((window as unknown as Probe).firstFrames), ...Object.values((window as unknown as Probe).checkpoints)].every(frame => frame.image || frame.error), undefined, { timeout: 1000 }).catch(() => {});
		const frames = await viewer.evaluate(() => { const p = window as unknown as Probe; return { ...p.firstFrames, ...Object.fromEntries(Object.entries(p.checkpoints).map(([k, v]) => [`checkpoint-${k}ms`, v])) }; });
		const metadata = [];
		for (const [size, frame] of Object.entries(frames)) {
			const file = `${phase}-viewer-${i}-${size}.png`;
			const png = frame.image?.startsWith('data:image/png;base64,') ? Buffer.from(frame.image.slice('data:image/png;base64,'.length), 'base64') : undefined;
			if (png) await writeFile(pathJoin(EVIDENCE_DIR, file), png);
			metadata.push({ observation: size, presentedAfterMs: frame.at - start, size: frame.size, mediaTime: frame.mediaTime,
				evidenceCrop: [0, 0, frame.size[0], Math.ceil(frame.size[1] * 192 / 1440)], file: png ? file : null, error: frame.error ?? (!png ? 'image missing' : undefined) });
		}
		await writeFile(pathJoin(EVIDENCE_DIR, `${phase}-viewer-${i}.json`), JSON.stringify({ phase, viewer: i, frames: metadata }, null, 2));
	}
}

type Triplet = [Snapshot, Snapshot, Snapshot];
async function collect(publisher: Page, viewers: Page[], seconds: number, phase: string) {
	const rows: Snapshot[][] = [];
	const decoded = viewers.map(() => 0);
	for (let n = 0; n <= seconds; n++) {
		const [sent, ...received] = await Promise.all([sample(publisher, true), ...viewers.map((p) => sample(p, false))]);
		console.log(JSON.stringify({ phase, second: n, sent, received }));
		for (const [i, picture] of received.entries()) {
			for (const stat of picture?.stats ?? []) {
				if (stat.type !== 'inbound-rtp') continue;
				const before = rows.at(-1)?.[i + 1]?.stats.find((old) => old.id === stat.id);
				if (before) decoded[i] += Math.max(0, Number(stat.framesDecoded ?? 0) - Number(before.framesDecoded ?? 0));
			}
		}
		rows.push([sent, ...received]);
		if (n !== seconds) await new Promise((resolve) => setTimeout(resolve, 1000));
	}
	return { rows, decoded };
}
function viewGate(rows: Snapshot[][], slow: boolean, warmup: number) {
	const triplets = rows.slice(warmup) as Triplet[];
	const pairs = triplets.map(([, fast, slow]) => [fast, slow] as Pair);
	const outcome = concurrentRuns(pairs, [HIGH, slow ? weakSize : HIGH], `video/${DIAGNOSTIC_CODEC ?? 'h264'}`);
	console.log(JSON.stringify({ preflight: 'overlapping-presented-resolution', expected: slow ? [HIGH, weakSize] : [HIGH, HIGH], warmup, ...outcome }));
	assert(outcome.longest >= 3, 'inconclusive: expected concurrent layer resolutions did not decode AND visibly advance over three consecutive windows');
	return { triplets, runs: outcome.runs.filter(r => r.intervals >= 3) };
}

try {
	if (networkOnly) {
		console.log(JSON.stringify({ mode: 'http-preflight-only', browser: browser.version() }));
		const [fast, slow] = await Promise.all([freshPage(), freshPage(true)]);
		await preflight(fast, slow);
		await clearShape(slow);
		await preflight(fast, slow, false);
	} else {
		let publisher: Page, viewers: Page[];
		let start: number;
		if (probe) {
			// Real synthetic capture, deterministic RTC stats fixtures; no network required.
			publisher = await browser.newPage();
			await publisher.route('**/*', (route) => route.fulfill({ contentType: 'text/html', body: '<!doctype html><body></body>' }));
			await publisher.goto(SITE);
			await publisher.evaluate(install, FIXTURE);
			start = Date.now();
			await publisher.evaluate(at => { (window as unknown as Probe).benchmarkStart = at; }, start);
			await publisher.evaluate(async () => {
				const self = window as unknown as Probe;
				const stream = await navigator.mediaDevices.getDisplayMedia();
				const track = stream.getVideoTracks()[0];
				const video = document.createElement('video'), place = document.createElement('div');
				place.className = 'tile screen'; place.append(video); document.body.prepend(place);
				video.autoplay = true; video.muted = true;
				video.srcObject = stream;
				const sample = (type: string) => new Map([['video', {
					id: 'video', type, kind: 'video', timestamp: performance.now(), codecId: 'codec',
					framesEncoded: 14, framesDecoded: 13, frameWidth: track.getSettings().width, frameHeight: track.getSettings().height, targetBitrate: 2_000_000,
					privateAddress: 'must not appear'
				}]]);
				const mock = {
					getSenders: () => [{ track, getStats: async () => sample('outbound-rtp') }],
					getReceivers: () => [{ track, getStats: async () => sample('inbound-rtp') }],
					getStats: async () => new Map([['codec', { mimeType: 'video/H264', sdpFmtpLine: 'profile-level-id=42001f' }]])
				};
				self.peers.push(mock as unknown as RTCPeerConnection);
			});
			viewers = [publisher];
		} else {
			const room = randomBytes(10).toString('hex');
			const link = `${SITE}/r/${room}#${randomBytes(18).toString('base64url')}`;
			const [source, fast, slow] = await Promise.all([freshPage(), freshPage(), freshPage(true)]);
			if (DIAGNOSTIC_CODEC) {
				// Advertisement is not proof of actual encode support. Verify actual selected RTP codec separately.
				const capabilities = await source.goto(SITE).then(() => source.evaluate(() => ({
					send: RTCRtpSender.getCapabilities('video')?.codecs,
					receive: RTCRtpReceiver.getCapabilities('video')?.codecs
				})));
				console.log(JSON.stringify({ diagnosticCapabilities: capabilities, expected: DIAGNOSTIC_CODEC }));
				for (const direction of [capabilities.send,capabilities.receive])
					assert(direction?.some(c => c.mimeType.toLowerCase() === `video/${DIAGNOSTIC_CODEC}`), 'requested codec not advertised');
			}
			await preflight(fast, slow);
			publisher = await join(source, 'Publisher', link);
			const joined = await Promise.allSettled([join(fast, 'Fast viewer', link), join(slow, 'Slow viewer', link)]);
			const failed = joined.find(result => result.status === 'rejected');
			if (failed) {
				if (SLOW_KBPS && RECOVERY_SECONDS && joined[1].status === 'rejected') {
					// They never joined under the cap. This is a diagnostic retry, not media recovery.
					await clearShape(slow);
					try { await join(slow, 'Slow viewer', link, 'uncapped-join-diagnostic'); }
					catch { /* The diagnostic logged its own failure. */ }
				}
				throw failed.reason;
			}
			viewers = [fast, slow];
			start = Date.now();
			await Promise.all(viewers.map(viewer => viewer.evaluate(at => { (window as unknown as Probe).benchmarkStart = at; }, start)));
			await publisher.getByRole('button', { name: 'share', exact: true }).click();
			if (DIAGNOSTIC_CODEC) {
				const rooms = new RoomServiceClient(SFU, 'devkey', 'secret');
				let gcm = false;
				for (let attempt = 0; attempt < 40 && !gcm; attempt++) {
					const participants = await rooms.listParticipants(room);
					gcm = !!participants.find(p => p.name === 'Publisher')?.tracks.some(t => t.source === TrackSource.SCREEN_SHARE && t.encryption === 1);
					if (!gcm) await new Promise(resolve => setTimeout(resolve, 100));
				}
				console.log(JSON.stringify({ diagnosticEncryption: gcm ? 'GCM' : 'unknown-or-off' }));
				assert(gcm, 'cannot benchmark a plaintext or missing screen-share publication');
			}
		}
		console.log(JSON.stringify({ mode: probe ? 'capture-probe-fixture' : 'livekit', browser: browser.version(), seconds: SECONDS, workload: WORKLOAD, profile: PROFILE, diagnosticCodec: DIAGNOSTIC_CODEC, requestedSize: HIGH, requestedFps: SHARE_FPS, expectedBitrates, expectedFramerates, shaper: EXTERNAL_SHAPER ? 'external' : 'cdp',
			slow: { kbps: SLOW_KBPS, delayMs: SLOW_DELAY, lossPercent: SLOW_LOSS } }));
		// Both counters must advance before the fixed first-picture deadline. Preserve timeout snapshots.
		const pictures = await Promise.all(viewers.map((viewer, i) => startup(viewer, i, start)));
		await evidence(viewers, start, 'startup');
		const base = await sample(publisher, true);
		let encodingError: unknown;
		try {
			assert(base && base.stats.some(stat => stat.type === 'outbound-rtp'), 'no screen sender stats');
			if (probe) {
				assert.deepEqual(base.capture?.slice(0, 2), HIGH);
				assert.equal(base.stats[0]?.codec, 'video/H264');
				assert(!JSON.stringify(base).includes('must not appear'));
				assert(mediaGate(1500, 2500, 2400, 900));
				assert(!mediaGate(1500, 1200, 1100, 800));
				assert(!mediaGate(1500, 2500, 2400, 2200));
				assert(!mediaGate(1500, undefined, 2400, 900));
			} else {
				const target = `video/${DIAGNOSTIC_CODEC ?? 'h264'}`;
				if (DIAGNOSTIC_CODEC) assert.deepEqual(base.capture?.slice(0, 2), HIGH, 'actual captured track must use requested dimensions');
				assert(base.stats.some(stat => stat.type === 'outbound-rtp' && String(stat.codec).toLowerCase() === target), 'screen did not negotiate requested codec');
				if (process.env.EXPECT_SIMULCAST === '1' || PROFILE === 'progressive' || PROFILE === 'single') {
					const encodings = base.encodings?.slice().sort((a, b) => (a.scaleResolutionDownBy ?? 0) - (b.scaleResolutionDownBy ?? 0));
					console.log(JSON.stringify({ negotiatedEncodings: encodings, expectedScales: scales, expectedBitrates, expectedFramerates }));
					assert.deepEqual(encodings?.map(e => e.scaleResolutionDownBy ?? (PROFILE === 'single' ? 1 : undefined)), scales, 'unexpected number or scale of encodings');
					assert.deepEqual(encodings?.map(e => e.maxBitrate), expectedBitrates, 'unexpected bitrate ceilings');
					assert.deepEqual(encodings?.map(e => e.maxFramerate), expectedFramerates, 'unexpected frame rate ceilings');
					if (DIAGNOSTIC_CODEC && DIAGNOSTIC_CODEC !== 'h264') assert.deepEqual(encodings?.map(e => e.scalabilityMode), ['L1T1'], 'alternate codec may have enabled SVC');
				}
			}
		} catch (error) {
			encodingError = error;
			console.log(JSON.stringify({ encodingFailure: String(error), sender: base }));
		}
		if (pictures.some(ok => !ok) || encodingError) {
			console.log(JSON.stringify({ firstPictureFailed: pictures.map(ok => ok ? 'fulfilled' : 'rejected') }));
			if (!probe && SLOW_KBPS && RECOVERY_SECONDS) {
				await clearShape(viewers[1]);
				console.log(JSON.stringify({ phase: 'recovery-no-first-picture', at: Date.now() }));
				const recovery = await collect(publisher, viewers, RECOVERY_SECONDS, 'recovery');
				await evidence(viewers, start, 'recovery');
				viewGate(recovery.rows, false, 0);
			}
			throw encodingError ?? new Error('first decoded/presented frame was not observed within 15 seconds');
		}
		assert(base);
		const { rows, decoded } = await collect(publisher, viewers, SECONDS, probe ? 'probe' : SLOW_KBPS ? 'shaped' : 'control');
		await evidence(viewers, start, 'sample');
		assert(await Promise.all(viewers.map(async (v) => (await sample(v, false))?.stats.some((stat) => stat.type === 'inbound-rtp'))).then((all) => all.every(Boolean)),
			'no screen receiver stats');
		if (probe) {
			assert(rows.at(-1)![0]!.produced! > base!.produced! + (SECONDS * 5), 'synthetic screen stalled');
			const frames = rows.at(-1)![1]?.presentation?.counts[HIGH.join('x')] ?? 0;
			assert(frames >= 3, 'browser presentation callback not advancing on synthetic stream');
			console.log(JSON.stringify({ fixturePresentationCallbacks: frames }));
		} else {
			console.log(JSON.stringify({ decodedDuringSamples: decoded }));
			assert(decoded.every((frames) => frames >= 3), 'a viewer froze across the sample window');
		}
		const warmup = Math.min(5, Math.floor(SECONDS / 3));
		if (!probe && SLOW_KBPS) {
			let shapedError: unknown;
			try {
				const first = rows[warmup], last = rows.at(-1)!;
				if (EXTERNAL_SHAPER) assert(rows.slice(warmup).every(row => row[2]?.path?.protocol === 'udp' && row[2]?.path?.remoteMediaVeth), 'inconclusive: slow viewer selected a non-UDP or wrong remote media path');
				const high = bitrate(first[0], last[0], 'outbound-rtp', true);
				const fast = bitrate(first[1], last[1], 'inbound-rtp');
				const slow = bitrate(first[2], last[2], 'inbound-rtp');
				const separated = mediaGate(SLOW_KBPS, high, fast, slow);
				console.log(JSON.stringify({ preflight: 'rtp-observed', targetKbps: SLOW_KBPS, high, fast, slow, separated }));
				const { triplets, runs } = viewGate(rows, true, warmup);
				const concurrent = runs.map(run => {
					const [a, b] = [triplets[run.from], triplets[run.to]];
					const rates = [bitrate(a[0], b[0], 'outbound-rtp', true), bitrate(a[1], b[1], 'inbound-rtp'), bitrate(a[2], b[2], 'inbound-rtp')] as const;
					return { ...run, high: rates[0], fast: rates[1], slow: rates[2], separated: mediaGate(SLOW_KBPS, ...rates) };
				});
				console.log(JSON.stringify({ preflight: 'concurrent-rtp-and-resolution', targetKbps: SLOW_KBPS, concurrent }));
				assert(separated, 'inconclusive: RTP high/fast did not exceed the cap or slow was not limited; use external shaping');
				assert(concurrent.some(run => run.separated), 'inconclusive: bitrate separation did not coincide with the actual layer-delivery windows');
			} catch (error) {
				shapedError = error;
				console.log(JSON.stringify({ phase: 'shaped-inconclusive', reason: String(error) }));
			}
			if (RECOVERY_SECONDS) {
				await clearShape(viewers[1]);
				console.log(JSON.stringify({ phase: 'recovery-start', at: Date.now() }));
				const recovery = await collect(publisher, viewers, RECOVERY_SECONDS, 'recovery');
				await evidence(viewers, start, 'recovery');
				viewGate(recovery.rows, false, 0);
			}
			if (shapedError) throw shapedError;
		} else if (!probe && EXPECT_FULL_CONTROL) viewGate(rows, false, warmup);
	}
} finally {
	await Promise.all(slowContexts.map(context => context.close()));
	await slowBrowser?.close(); // disconnects a connected Playwright browser
	await browser.close();
}
