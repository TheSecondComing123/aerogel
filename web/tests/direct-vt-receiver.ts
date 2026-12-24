/** Opt-in paired synthetic native H264 publisher -> loopback SFU -> real guest tile. */
import assert from 'node:assert/strict';
import { spawn } from 'node:child_process';
import { randomBytes } from 'node:crypto';
import { access, constants } from 'node:fs/promises';
import { createInterface } from 'node:readline';
import { setTimeout as wait } from 'node:timers/promises';
import { RoomServiceClient, TokenVerifier, TrackSource } from 'livekit-server-sdk';
import { chromium, type Browser, type Page } from 'playwright-core';

const SITE = 'http://127.0.0.1:5173';
const SFU = 'http://127.0.0.1:7880';
const WS = 'ws://127.0.0.1:7880';
const WIDTH = 1920, HEIGHT = 1080;
const MARKER = [16 / WIDTH, 944 / WIDTH, 32 / HEIGHT] as const;
const TIMEOUT = 20_000;
const PATTERN = process.env.AEROGEL_PATTERN ?? 'motion';
const ENCODER = process.env.AEROGEL_ENCODER ?? 'direct-vt';
assert(ENCODER === 'direct-vt' || ENCODER === 'sdk-auto', 'AEROGEL_ENCODER must be direct-vt or sdk-auto');
const EXTERNAL_FLAG = ENCODER === 'direct-vt' ? '--direct-vt-loopback-external' : '--sdk-loopback-external';
const SECONDS = Number(process.env.SAMPLE_SECONDS ?? 5);
const NATIVE = process.env.NATIVE_SHARE_BIN;
const rooms = new RoomServiceClient(SFU, 'devkey', 'secret');
const NAME = 'Synthetic direct VT publisher';
const GUEST = 'Synthetic browser receiver';
const verify = new TokenVerifier('devkey', 'secret');

function emit(row: object) { console.log(JSON.stringify({ ...row, mode: ENCODER })); }

/** Distinguish accepted raw frames from accepted AUs; never treat them as the same metric. */
function senderMetrics(summary: Record<string, unknown> | undefined, mode: string): Record<string, unknown> {
	assert(summary && typeof summary === 'object', 'publisher produced no structured result');
	assert.equal(summary.mode, mode, 'publisher encoder mode mismatch');
	assert.equal(summary.negotiated_1080p60_level, true, 'sender did not establish valid 1080p60 H264 level');
	const common = ['submissions', 'elapsed_s', 'max_schedule_lag_ms', 'skipped_deadlines'];
	const direct = ['accepted_source_aus', 'accepted_source_idrs', 'source_bytes', 'rejected', 'quarantined', 'feedback_updates', 'final_bps', 'final_fps',
		'encoder_submitted', 'encoder_output', 'encoder_dropped', 'encoder_errors', 'encoder_in_flight'];
	const metrics = [...common, ...(mode === 'direct-vt' ? direct : ['accepted_source_raw_frames'])];
	assert(metrics.every(name => typeof summary[name] === 'number' && Number.isFinite(summary[name]) && Number(summary[name]) >= 0), 'missing sender metrics');
	assert(Number(summary.submissions) > 0 && Number(summary.elapsed_s) > 0, 'no sender activity');
	if (mode === 'direct-vt') {
		assert.equal(summary.hardware_verified, true, 'direct VideoToolbox hardware not verified');
		assert(Number(summary.accepted_source_aus) > 0 && Number(summary.accepted_source_idrs) > 0, 'no sender access units');
	} else {
		assert.equal(summary.hardware_verified, null, 'SDK baseline hardware state must stay unknown');
		assert(Number(summary.accepted_source_raw_frames) > 0, 'no accepted SDK source frames');
	}
	for (const name of ['callback_p95_ms', 'schedule_p95_ms']) {
		if (typeof summary[name] === 'number' && Number.isFinite(summary[name]) && Number(summary[name]) >= 0) metrics.push(name);
	}
	return { hardwareVerified: summary.hardware_verified, ...Object.fromEntries(metrics.map(name => [name, summary[name]])) };
}
async function until<T>(check: () => T | undefined | Promise<T | undefined>, reason: string, timeout = TIMEOUT): Promise<T> {
	const end = performance.now() + timeout;
	while (performance.now() < end) {
		const found = await check();
		if (found !== undefined) return found;
		await wait(50);
	}
	throw new Error(reason);
}

/** Keep the test on the intended local service even if the dev app is misconfigured. */
async function validateToken(body: unknown, room: string) {
	const value = body as { url?: string; token?: string };
	assert.equal(value.url === WS, true, 'token API is not the exact loopback dev SFU');
	assert.equal(typeof value.token, 'string', 'missing token');
	const claims = await verify.verify(value.token!);
	assert.equal(claims.video?.room, room, 'token room mismatch');
	assert(claims.sub && claims.video?.roomJoin, 'invalid dev join grant');
	return value.token!;
}

/** Observe all received video (no pixels), including frames before the wrong-key UI detaches. */
function installProbe() {
	const state = { peers: [] as RTCPeerConnection[], pictures: 0, firstPicture: null as number | null, dimensions: false,
		hiddenDuringRun: document.hidden, streamIds: new Map<string, number>() };
	document.addEventListener('visibilitychange', () => { if (document.hidden) state.hiddenDuringRun = true; });
	Reflect.set(window, 'directVtTest', state);
	const local = (entry: RTCIceServer) => {
		const urls = Array.isArray(entry.urls) ? entry.urls : [entry.urls];
		return urls.every(url => /^(?:stun|turn|turns):127\.0\.0\.1:\d+(?:\?transport=(?:tcp|udp))?$/.test(url));
	};
	const restrict = (config?: RTCConfiguration) => ({ ...config, iceServers: config?.iceServers?.filter(local) ?? [] });
	const Peer = window.RTCPeerConnection;
	window.RTCPeerConnection = class extends Peer {
		constructor(config?: RTCConfiguration) { super(restrict(config)); state.peers.push(this); }
		setConfiguration(config?: RTCConfiguration) { super.setConfiguration(restrict(config)); }
	};
	// Never allow a real display picker. Camera/microphone are Chromium fakes.
	navigator.mediaDevices.getDisplayMedia = async () => { throw new DOMException('synthetic receive-only test', 'NotAllowedError'); };
	const observed = new WeakSet<HTMLVideoElement>();
	function scan() {
		for (const video of document.querySelectorAll<HTMLVideoElement>('.tile.screen video')) {
			if (video.videoWidth || video.videoHeight) state.dimensions = true;
			if (observed.has(video)) continue;
			observed.add(video);
			const frame = (now: number, meta: VideoFrameCallbackMetadata) => {
				if (!video.isConnected) return;
				if (meta.width > 0 && meta.height > 0) {
					state.firstPicture ??= performance.timeOrigin + now;
					state.pictures++;
				}
				video.requestVideoFrameCallback(frame);
			};
			video.requestVideoFrameCallback(frame);
		}
	}
	new MutationObserver(scan).observe(document, { childList: true, subtree: true });
	setInterval(scan, 20);
}

async function evidence(page: Page) {
	return page.evaluate(async () => {
		const probe = Reflect.get(window, 'directVtTest');
		const inbound: { series: number; bytes?: number; decoded?: number; packets?: number; codec?: string }[] = [];
		for (const peer of probe.peers as RTCPeerConnection[]) {
			for (const receiver of peer.getReceivers()) {
				if (receiver.track.kind !== 'video') continue;
				const stats = await receiver.getStats();
				for (const row of stats.values()) {
					if (row.type !== 'inbound-rtp' || (row.kind ?? row.mediaType) !== 'video') continue;
					const id = `${probe.peers.indexOf(peer)}:${row.id}`;
					if (!probe.streamIds.has(id)) probe.streamIds.set(id, probe.streamIds.size + 1);
					inbound.push({ series: probe.streamIds.get(id), bytes: row.bytesReceived, decoded: row.framesDecoded, packets: row.packetsReceived,
						codec: stats.get(row.codecId)?.mimeType });
				}
			}
		}
		return { inbound, pictures: probe.pictures as number, firstPicture: probe.firstPicture as number | null,
			dimensions: probe.dimensions as boolean, hidden: document.hidden || probe.hiddenDuringRun as boolean };
	});
}

/** Reject absence of encrypted traffic: a disconnected wrong-key guest proves nothing. */
export function wrongKeyGate(rows: Awaited<ReturnType<typeof evidence>>[]) {
	assert(rows.length >= 2, 'missing wrong-key samples');
	assert(rows.every(row => !row.hidden), 'wrong-key viewer not visible');
	assert(rows.every(row => !row.dimensions && row.pictures === 0 && row.inbound.every(r => r.decoded === 0)),
		'wrong-key guest decoded or displayed video, or decode counter unavailable');
	const usable = (row: Awaited<ReturnType<typeof evidence>>) => row.inbound.filter(r => r.codec?.toLowerCase() === 'video/h264'
		&& r.decoded === 0 && Number.isFinite(r.packets) && Number.isFinite(r.bytes));
	const series = rows.map(usable);
	assert(series.every(items => items.length === 1), 'ambiguous or missing wrong-key H264 stream; negative sample inconclusive');
	const sample = series.map(items => items[0]);
	assert(sample.every((r, i) => r.series === sample[0].series && (i === 0 ||
		(r.packets! >= sample[i - 1].packets! && r.bytes! >= sample[i - 1].bytes!))), 'wrong-key RTP stream changed/reset');
	assert(sample.at(-1)!.packets! > sample[0].packets! && sample.at(-1)!.bytes! > sample[0].bytes!, 'no advancing wrong-key encrypted H264 traffic; negative sample inconclusive');
}

async function guest(browser: Browser, room: string, key: string) {
	const context = await browser.newContext({ viewport: { width: 1920, height: 1200 }, permissions: ['camera', 'microphone'] });
	try {
		let blocked = false;
		await context.route('**/*', async route => {
			const url = new URL(route.request().url());
			if (url.origin !== SITE) { blocked = true; await route.abort(); return; }
			if (url.pathname !== '/api/token' || route.request().method() !== 'POST') return route.continue();
			const response = await route.fetch({ maxRedirects: 0 });
			try {
				assert(response.ok());
				await validateToken(await response.json(), room);
				await route.fulfill({ response });
			} catch { blocked = true; await route.abort(); }
		});
		await context.routeWebSocket('**/*', ws => {
			if (new URL(ws.url()).origin === WS || new URL(ws.url()).origin === 'ws://127.0.0.1:5173') ws.connectToServer();
			else { blocked = true; ws.close(); }
		});
		await context.addInitScript(installProbe);
		const page = await context.newPage();
		// Do not print navigation exceptions: URLs contain the live ephemeral key.
		await page.goto(`${SITE}/r/${room}?receiver-qoe=1#${key}`);
		assert(await page.evaluate(() => typeof HTMLVideoElement.prototype.requestVideoFrameCallback === 'function'), 'video callback API unavailable');
		for (const [on, off] of [['mute', 'unmute'], ['stop camera', 'start camera']]) {
			await page.getByRole('button', { name: on, exact: true }).click();
			await page.getByRole('button', { name: off, exact: true }).waitFor();
		}
		await page.fill('#name', GUEST);
		await page.getByRole('button', { name: 'join', exact: true }).click();
		await page.locator('.bar').waitFor({ timeout: TIMEOUT });
		assert(!blocked, 'nonlocal network or invalid token blocked');
		return { context, page, networkOk: () => !blocked };
	} catch { await context.close(); throw new Error('guest local join failed (no URL logged)'); }
}

async function run(browser: Browser, wrong: boolean) {
	const room = randomBytes(10).toString('hex'), key = randomBytes(20).toString('base64url');
	const viewer = await guest(browser, room, wrong ? randomBytes(20).toString('base64url') : key);
	const page = viewer.page;
	let stage = 'guest connected';
	let child: ReturnType<typeof spawn> | undefined;
	let ended: Promise<{ code: number | null }> | undefined;
	try {
		const peer = await until(async () => {
			const members = await rooms.listParticipants(room);
			return members.length === 1 && members[0].name === GUEST ? members[0] : undefined;
		}, 'not exactly one test guest');
		assert.equal(peer.tracks.length, 0, 'guest published media unexpectedly');
		const response = await fetch(`${SITE}/api/token`, { method: 'POST', redirect: 'error', headers: { 'content-type': 'application/json' }, body: JSON.stringify({ room, name: NAME }) });
		assert(response.ok, 'native dev token unavailable');
		const token = await validateToken(await response.json(), room);
		const duration = Math.min(60, Math.max(25, SECONDS + 15));
		const events = new Set<string>();
		let summary: Record<string, unknown> | undefined, launchFailed = false;
		// Allowlist only the process execution paths needed by the synthetic executable.
		const env = Object.fromEntries(['PATH', 'HOME', 'TMPDIR', 'DYLD_LIBRARY_PATH', 'LD_LIBRARY_PATH'].flatMap(k => process.env[k] ? [[k, process.env[k]!]] : []));
		stage = 'native start';
		child = spawn(NATIVE!, [EXTERNAL_FLAG], { env: { ...env, AEROGEL_URL: WS, AEROGEL_KEY: key,
			AEROGEL_ROOM: room, AEROGEL_TOKEN: token, AEROGEL_PEER: peer.identity, AEROGEL_PATTERN: PATTERN, AEROGEL_DURATION_S: String(duration) }, stdio: ['pipe', 'pipe', 'pipe'] });
		child.stderr!.resume(); // Native logs are intentionally not exported; may contain secrets.
		child.stdin!.on('error', () => { launchFailed = true; });
		child.on('error', () => { launchFailed = true; });
		ended = new Promise(resolve => child!.once('close', code => resolve({ code })));
		createInterface({ input: child.stdout! }).on('line', line => {
			if (line === 'DIRECT_VT_READY' || line === 'DIRECT_VT_STARTED') events.add(line);
			else if (line.startsWith('DIRECT_VT_RESULT ')) {
				try { summary = JSON.parse(line.slice('DIRECT_VT_RESULT '.length)); } catch { launchFailed = true; }
			}
		});
		const healthy = () => assert(!launchFailed && child!.exitCode === null && child!.signalCode === null, 'publisher unavailable (native log withheld)');
		await until(() => { healthy(); return events.has('DIRECT_VT_READY') ? true : undefined; }, 'publisher did not reach READY');
		await page.evaluate(() => { Reflect.get(window, 'directVtTest').hiddenDuringRun = document.hidden; });
		const started = Date.now();
		child.stdin!.write('start\n');
		await until(() => { healthy(); return events.has('DIRECT_VT_STARTED') ? true : undefined; }, 'publisher did not start');
		stage = 'GCM publication';
		const publication = async () => {
			const members = await rooms.listParticipants(room);
			const p = members.find(p => p.name === NAME);
			return p?.tracks.find(t => t.source === TrackSource.SCREEN_SHARE);
		};
		const published = await until(async () => { healthy(); const p = await publication(); return p && !p.muted ? p : undefined; }, 'no unmuted synthetic screen publication');
		assert.equal(published.encryption, 1, 'SCREEN_SHARE must be GCM encrypted');
		assert(viewer.networkOk(), 'blocked unexpected network');
		stage = wrong ? 'negative encrypted media' : 'correct key media';
		if (wrong) {
			// Capture a baseline before allowing the negative receiver the same sample window.
			const baseline = await until(async () => {
				healthy(); const s = await evidence(page);
				assert(!s.dimensions && s.pictures === 0 && s.inbound.every(r => r.decoded === 0), 'wrong key produced video or decode counter missing');
				return s.inbound.some(r => r.codec?.toLowerCase() === 'video/h264' && (r.packets ?? 0) > 0 && (r.bytes ?? 0) > 0) ? s : undefined;
			}, 'no wrong-key encrypted traffic reached the guest', 4_000);
			const rows = [baseline];
			for (let i = 0; i < SECONDS; i++) { await wait(1000); healthy(); rows.push(await evidence(page)); }
			wrongKeyGate(rows);
			emit({ type: 'wrong-key', pattern: PATTERN, samples: rows, result: 'no decoded/rendered video despite advancing encrypted RTP' });
		} else {
			const initial = await until(async () => {
				healthy();
				return page.evaluate(marker => {
					const video = document.querySelector<HTMLVideoElement>('.tile.screen video');
					const qoe = Reflect.get(window, 'aerogelReceiverQoe');
					if (!video?.videoWidth || !qoe) return;
					qoe.setMarker(...marker);
					return [video.videoWidth, video.videoHeight];
				}, MARKER);
			}, 'no picture or dev receiver probe (use Vite DEV, not production build)', 8_000);
			assert.deepEqual(initial, [WIDTH, HEIGHT], 'actual receiver dimensions differ');
			const sample = () => page.evaluate(() => Reflect.get(window, 'aerogelReceiverQoe').sample());
			const first = await until(async () => {
				healthy(); const s = await sample();
				return s.videoSnapshotMarker !== undefined ? s : undefined;
			}, 'no decoded CRC marker', 4_000);
			const presentation = await evidence(page);
			emit({ type: 'first-picture', pattern: PATTERN, width: first.videoWidth, height: first.videoHeight,
				firstCallbackMs: presentation.firstPicture === null ? undefined : presentation.firstPicture - started,
				firstTaggedSnapshotObservedMs: Date.now() - started });
			// Discard initial startup interval; compare identical steady windows across binaries.
			await wait(500); await sample();
			const samples = [];
			for (let i = 0; i < SECONDS; i++) { await wait(1000); healthy(); const s = await sample(); samples.push(s); emit({ type: 'correct-key-sample', pattern: PATTERN, second: i + 1, ...s }); }
			assert(samples.every(s => s.markerEnabled && s.rvfcSupported && s.videoWidth === WIDTH && s.videoHeight === HEIGHT
				&& s.rtp?.codec?.toLowerCase() === 'video/h264' && s.rtp.decodedFps > 0 && s.presentation?.compositorFps > 0
				&& s.presentation?.visibleThroughout && s.presentation?.markerCoverage >= 0.8 && s.presentation?.observedMarkerFps > 0),
				'correct-key media, frame dimensions or CRC cadence missing; not a successful baseline');
			const qualified60 = samples.every(s => s.rtp.decodedFps >= 55 && s.presentation.compositorFps >= 55 && s.presentation.observedMarkerFps >= 55);
			emit({ type: 'correct-key', pattern: PATTERN, qualified1080p60: qualified60, note: 'observed marker transitions lower-bound; not physical optical latency' });
		}
		assert(viewer.networkOk(), 'blocked unexpected network');
		healthy();
		stage = 'stop and unpublish';
		child.stdin!.write('stop\n');
		const status = await Promise.race([ended, wait(TIMEOUT).then(() => ({ code: -1 }))]);
		assert.equal(status.code, 0, 'publisher failed to stop cleanly');
		emit({ type: 'sender-result', wrong, pattern: PATTERN, negotiated1080p60Level: true, ...senderMetrics(summary, ENCODER) });
		await until(async () => !(await publication()) ? true : undefined, 'screen remained published after stop');
		await page.locator('.tile.screen video').waitFor({ state: 'detached', timeout: TIMEOUT });
		assert.equal(await page.evaluate(() => !!Reflect.get(window, 'aerogelReceiverQoe')), false, 'receiver probe remained attached');
		emit({ type: 'lifecycle', wrong, pattern: PATTERN, unpublish: true, childExited: true });
	} catch {
		emit({ type: 'failure', wrong, pattern: PATTERN, stage });
		throw new Error('synthetic trial failed; stage logged');
	} finally {
		child?.stdin?.end();
		if (child && child.exitCode === null && child.signalCode === null) {
			child.kill('SIGTERM');
			await Promise.race([ended, wait(2000)]);
			if (child.exitCode === null && child.signalCode === null) child.kill('SIGKILL');
		}
		await viewer.context.close();
	}
}

if (process.argv.includes('--probe')) {
	const row = (packets: number, decoded = 0, width = false, series = 1) => ({ inbound: [{ series, bytes: packets * 100, decoded, packets, codec: 'video/H264' }], pictures: 0, firstPicture: null, dimensions: width, hidden: false });
	wrongKeyGate([row(0), row(12)]);
	assert.throws(() => wrongKeyGate([row(0), row(0)]));
	assert.throws(() => wrongKeyGate([row(0), row(12, 1)]));
	assert.throws(() => wrongKeyGate([row(0), row(12, 0, true)]));
	assert.throws(() => wrongKeyGate([row(0), row(12, 0, false, 2)]));
	assert.throws(() => wrongKeyGate([row(0), row(12), row(6)]));
	assert.throws(() => wrongKeyGate([row(0), { ...row(12), hidden: true }]));
	const common = { submissions: 60, elapsed_s: 1, max_schedule_lag_ms: 1, skipped_deadlines: 0, negotiated_1080p60_level: true };
	const sdk = { ...common, mode: 'sdk-auto', hardware_verified: null, accepted_source_raw_frames: 60 };
	const direct = { ...common, mode: 'direct-vt', hardware_verified: true, accepted_source_aus: 60, accepted_source_idrs: 1, source_bytes: 6000,
		rejected: 0, quarantined: 0, feedback_updates: 1, final_bps: 8000000, final_fps: 60, encoder_submitted: 60, encoder_output: 60,
		encoder_dropped: 0, encoder_errors: 0, encoder_in_flight: 0 };
	assert.equal(senderMetrics(sdk, 'sdk-auto').accepted_source_aus, undefined);
	assert.equal(senderMetrics(direct, 'direct-vt').accepted_source_raw_frames, undefined);
	assert.throws(() => senderMetrics(sdk, 'direct-vt'));
	assert.throws(() => senderMetrics({ ...direct, hardware_verified: false }, 'direct-vt'));
	assert.throws(() => senderMetrics({ ...sdk, accepted_source_raw_frames: 0 }, 'sdk-auto'));
	emit({ type: 'probe', passed: true, note: 'gate fixtures only, no native decoding or SFU' });
} else {
	assert(process.argv.includes('--direct-vt-loopback-browser'), 'explicit synthetic loopback test flag required');
	assert(NATIVE, 'set NATIVE_SHARE_BIN to the built direct-vt-loopback example');
	await access(NATIVE, constants.X_OK);
	assert(['motion', 'full_change'].includes(PATTERN));
	assert(Number.isInteger(SECONDS) && SECONDS >= 3 && SECONDS <= 10);
	// Preflight the exact dev API before opening a browser with its ephemeral link.
	const room = randomBytes(10).toString('hex');
	const response = await fetch(`${SITE}/api/token`, { method: 'POST', redirect: 'error', headers: { 'content-type': 'application/json' }, body: JSON.stringify({ room, name: NAME }) });
	assert(response.ok, 'local dev token API unavailable');
	await validateToken(await response.json(), room);
	const browser = await chromium.launch({ ...(process.env.CHROME ? { executablePath: process.env.CHROME } : { channel: 'chrome' }), args: [
		'--mute-audio', '--use-fake-device-for-media-stream', '--use-fake-ui-for-media-stream', '--disable-background-timer-throttling',
		'--disable-renderer-backgrounding', '--disable-backgrounding-occluded-windows', '--disable-background-networking'
	] });
	try {
		emit({ type: 'environment', browser: browser.version(), pattern: PATTERN, sampleSeconds: SECONDS });
		await run(browser, false);
		await run(browser, true);
		emit({ type: 'complete', passed: true, synthetic: true, bothKeysTested: true });
	} catch {
		// Errors from Playwright or network APIs may include private fragment keys or tokens.
		console.error('Direct VT receiver validation failed or was inconclusive; inspect the preceding allowlisted records.');
		process.exitCode = 1;
	} finally { await browser.close(); }
}
