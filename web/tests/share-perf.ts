/**
 * Local, synthetic screen-share benchmark. Needs the dev LiveKit and web servers.
 * pnpm exec node tests/share-perf.ts
 * SITE=http://localhost:5173 SLOW_KBPS=1500 SLOW_DELAY=60 SLOW_LOSS=1
 * Use --probe to verify the browser capture and stat collector with fixture counters (not a LiveKit call).
 */
import assert from 'node:assert/strict';
import { randomBytes } from 'node:crypto';
import { once } from 'node:events';
import { createServer } from 'node:http';
import { chromium, type Page } from 'playwright-core';

type Probe = Window & {
	peers: RTCPeerConnection[];
	share: { track: MediaStreamTrack; frames: number; timer: number };
};

function install() {
	const self = window as unknown as Probe;
	self.peers = [];
	const Peer = window.RTCPeerConnection;
	window.RTCPeerConnection = class extends Peer {
		constructor(config?: RTCConfiguration) {
			super(config);
			self.peers.push(this);
		}
	};
	// No real screen or sensitive content is captured, even if the app requests it.
	const capture = async () => {
		const canvas = Object.assign(document.createElement('canvas'), { width: 2560, height: 1440 });
		const paint = canvas.getContext('2d')!;
		const stream = canvas.captureStream(0);
		const track = stream.getVideoTracks()[0] as CanvasCaptureMediaStreamTrack;
		const state = { track, frames: 0, timer: 0 };
		self.share = state;
		const frame = () => {
			const y = state.frames * 6;
			paint.fillStyle = '#f8fafc';
			paint.fillRect(0, 0, canvas.width, canvas.height);
			paint.font = '24px monospace';
			paint.fillStyle = '#10243b';
			for (let row = -1; row <= 51; row++) {
				const line = row + Math.floor(y / 30);
				paint.fillText(`${String(line).padStart(5, '0')}    function draw(frame) { return frame * 17 + 42; }    // screen sharing benchmark`, 40, row * 30 - y % 30);
			}
			paint.fillRect(40 + (state.frames * 20) % 2300, 1300, 90, 40);
			track.requestFrame();
			state.frames++;
		};
		frame();
		state.timer = window.setInterval(frame, 1000 / 15);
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
		return {
			time: performance.now(), produced: publishing ? self.share.frames : undefined,
			picture: video ? [video.videoWidth, video.videoHeight] : undefined,
			capture: publishing ? [track.getSettings().width, track.getSettings().height, track.getSettings().frameRate] : undefined,
			encodings: publishing ? (end as RTCRtpSender).getParameters?.().encodings.map(({ rid, scaleResolutionDownBy, maxBitrate, maxFramerate, active }) => ({ rid, scaleResolutionDownBy, maxBitrate, maxFramerate, active })) : undefined,
			bwe: transport ? { availableOutgoingBitrate: transport.availableOutgoingBitrate, currentRoundTripTime: transport.currentRoundTripTime } : undefined,
			stats: result
		};
	}, publisher);
}

const SITE = process.env.SITE ?? 'http://localhost:5173';
const SLOW_KBPS = Number(process.env.SLOW_KBPS ?? 0);
const SLOW_DELAY = Number(process.env.SLOW_DELAY ?? 0);
const SLOW_LOSS = Number(process.env.SLOW_LOSS ?? 0);
const SECONDS = Number(process.env.SECONDS ?? 20);
assert([SLOW_KBPS, SLOW_DELAY, SLOW_LOSS, SECONDS].every(Number.isFinite));
assert((SLOW_KBPS === 0 || SLOW_KBPS >= 100) && SLOW_KBPS < 3000 && SLOW_DELAY >= 0 && SLOW_LOSS >= 0 && SLOW_LOSS <= 100 && Number.isInteger(SECONDS) && SECONDS >= 3);
// This is a developer workload, never a production room.
assert(['localhost', '127.0.0.1', '[::1]'].includes(new URL(SITE).hostname));
const probe = process.argv.includes('--probe');
const browser = await chromium.launch({
	...(process.env.CHROME ? { executablePath: process.env.CHROME } : { channel: 'chrome' }),
	args: ['--mute-audio', '--use-fake-device-for-media-stream', '--use-fake-ui-for-media-stream',
		'--disable-background-timer-throttling', '--disable-renderer-backgrounding', '--disable-backgrounding-occluded-windows']
});

async function freshPage(slow = false) {
	const context = await browser.newContext({ viewport: { width: 1600, height: 1000 }, deviceScaleFactor: 2, permissions: ['camera', 'microphone'] });
	const page = await context.newPage();
	if (slow && (SLOW_KBPS || SLOW_DELAY || SLOW_LOSS)) {
		// Set network conditions on this target before navigation or creating a peer.
		const session = await context.newCDPSession(page);
		await session.send('Network.enable');
		await session.send('Network.emulateNetworkConditions', {
			offline: false, latency: SLOW_DELAY, downloadThroughput: SLOW_KBPS ? SLOW_KBPS * 125 : -1,
			uploadThroughput: -1, packetLoss: SLOW_LOSS
		});
	}
	await page.addInitScript(install);
	return page;
}

/** Calibrate the requested CDP HTTP cap and confirm the untouched viewer is uncapped.
 * HTTP calibration is necessary but not sufficient to verify a WebRTC cap. */
async function preflight(fast: Page, slow: Page) {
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
	server.listen(0, '127.0.0.1');
	await once(server, 'listening');
	const address = server.address();
	assert(address && typeof address !== 'string');
	const url = `http://127.0.0.1:${address.port}`;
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
		console.log(JSON.stringify({ preflight: 'http', targetKbps: SLOW_KBPS, control, limited }));
		assert(control.bytes === payload.length && limited.bytes === payload.length, 'incomplete preflight payload');
		assert(control.kbps > SLOW_KBPS * 1.5, 'fast viewer did not beat slow cap');
		assert(limited.kbps <= SLOW_KBPS * 1.3, 'HTTP cap not effective');
	} finally {
		server.closeAllConnections();
		await new Promise<void>((done) => server.close(() => done()));
	}
}

async function join(page: Page, name: string, link: string) {
	await page.goto(link);
	// Isolate the share: switch both devices off before joining rather than briefly publishing them.
	for (const [on, off] of [['mute', 'unmute'], ['stop camera', 'start camera']]) {
		await page.getByRole('button', { name: on, exact: true }).click();
		await page.getByRole('button', { name: off, exact: true }).waitFor();
	}
	await page.fill('#name', name);
	await page.keyboard.press('Enter');
	await page.locator('.bar').waitFor();
	return page;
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

try {
	let publisher: Page, viewers: Page[];
	let start: number;
	if (probe) {
		// Real synthetic capture, deterministic RTC stats fixtures; no network required.
		publisher = await browser.newPage();
		await publisher.route('**/*', (route) => route.fulfill({ contentType: 'text/html', body: '<!doctype html><body></body>' }));
		await publisher.goto(SITE);
		await publisher.evaluate(install);
		start = Date.now();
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
				framesEncoded: 14, framesDecoded: 13, targetBitrate: 2_000_000,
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
		const link = `${SITE}/r/${randomBytes(10).toString('hex')}#${randomBytes(18).toString('base64url')}`;
		const [source, fast, slow] = await Promise.all([freshPage(), freshPage(), freshPage(true)]);
		await preflight(fast, slow);
		publisher = await join(source, 'Publisher', link);
		viewers = await Promise.all([join(fast, 'Fast viewer', link), join(slow, 'Slow viewer', link)]);
		start = Date.now();
		await publisher.getByRole('button', { name: 'share', exact: true }).click();
		await publisher.getByRole('button', { name: 'choose what to show' }).click();
	}
	console.log(JSON.stringify({ mode: probe ? 'capture-probe-fixture' : 'livekit', browser: browser.version(), seconds: SECONDS,
		slow: { kbps: SLOW_KBPS, delayMs: SLOW_DELAY, lossPercent: SLOW_LOSS } }));
	// Samples start at the first decoded picture. The raw cumulative counters make it possible to
	// calculate rates over real elapsed seconds, and expose resets during layer changes/reconnects.
	await Promise.all(viewers.map(async (viewer, i) => {
		await viewer.waitForFunction(() => (document.querySelector<HTMLVideoElement>('.tile.screen video')?.videoWidth ?? 0) > 0, undefined, { timeout: 15_000 });
		console.log(JSON.stringify({ viewer: i, firstPictureObservedAfterMs: Date.now() - start }));
	}));
	const base = await sample(publisher, true);
	assert(base && base.stats.some((stat) => stat.type === 'outbound-rtp'), 'no screen sender stats');
	if (probe) {
		assert.deepEqual(base?.capture?.slice(0, 2), [2560, 1440]);
		assert.equal(base?.stats[0]?.codec, 'video/H264');
		assert(!JSON.stringify(base).includes('must not appear'));
		assert(mediaGate(1500, 2500, 2400, 900));
		assert(!mediaGate(1500, 1200, 1100, 800));
		assert(!mediaGate(1500, 2500, 2400, 2200));
		assert(!mediaGate(1500, undefined, 2400, 900));
	} else {
		assert(base.stats.some((stat) => stat.type === 'outbound-rtp' && stat.codec === 'video/H264'), 'screen did not negotiate H.264');
		if (process.env.EXPECT_SIMULCAST === '1') {
			assert(base.encodings && base.encodings.length === 2, 'expected two screen encodings');
			assert.deepEqual(base.encodings.map((encoding) => encoding.scaleResolutionDownBy).sort(), [1, 2]);
		}
	}
	let first: Snapshot[] = [], last: Snapshot[] = [], previous: Snapshot[] = [];
	const decoded = viewers.map(() => 0);
	for (let n = 0; n <= SECONDS; n++) {
		const [sent, ...received] = await Promise.all([sample(publisher, true), ...viewers.map((p) => sample(p, false))]);
		console.log(JSON.stringify({ second: n, sent, received }));
		if (n === Math.min(5, Math.floor(SECONDS / 3))) first = [sent, ...received];
		if (n === SECONDS) last = [sent, ...received];
		for (const [i, picture] of received.entries()) {
			for (const stat of picture?.stats ?? []) {
				if (stat.type !== 'inbound-rtp') continue;
				const before = previous[i]?.stats.find((old) => old.id === stat.id);
				if (before) decoded[i] += Math.max(0, Number(stat.framesDecoded ?? 0) - Number(before.framesDecoded ?? 0));
			}
		}
		previous = received;
		if (probe && n === SECONDS) assert(sent!.produced! > base!.produced! + (SECONDS * 5), 'synthetic screen stalled');
		if (n !== SECONDS) await new Promise((resolve) => setTimeout(resolve, 1000));
	}
	assert(await Promise.all(viewers.map(async (v) => (await sample(v, false))?.stats.some((stat) => stat.type === 'inbound-rtp'))).then((all) => all.every(Boolean)),
		'no screen receiver stats');
	if (!probe) {
		console.log(JSON.stringify({ decodedDuringSamples: decoded }));
		assert(decoded.every((frames) => frames >= 3), 'a viewer froze across the sample window');
	}
	if (!probe && SLOW_KBPS) {
		const high = bitrate(first[0], last[0], 'outbound-rtp', true);
		const fast = bitrate(first[1], last[1], 'inbound-rtp');
		const slow = bitrate(first[2], last[2], 'inbound-rtp');
		const separated = mediaGate(SLOW_KBPS, high, fast, slow);
		console.log(JSON.stringify({ preflight: 'rtp-observed', targetKbps: SLOW_KBPS, high, fast, slow, separated }));
		assert(separated, 'inconclusive: RTP high/fast did not exceed the cap or slow was not limited; use external shaping');
	}
} finally {
	await browser.close();
}
