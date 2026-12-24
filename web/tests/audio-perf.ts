/** Local-only encrypted audio diagnostics; Chrome fake media device, never the host microphone.
 * Run against an isolated Aerogel/LiveKit pair; see audio-perf.md. */
import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { randomBytes } from 'node:crypto';
import { chromium, type Page, type Browser } from 'playwright-core';
import { RoomServiceClient, TrackSource } from 'livekit-server-sdk';

const site = process.env.SITE ?? 'http://127.0.0.1:15179';
const sfu = process.env.SFU ?? 'http://127.0.0.1:17880';
const local = (url: string) => ['localhost', '127.0.0.1', '[::1]', '198.18.0.1'].includes(new URL(url).hostname);
assert(local(site) && local(sfu), 'isolated local test servers only');
const room = randomBytes(10).toString('hex');
const url = `${site}/r/${room}#${randomBytes(20).toString('base64url')}`;
const rooms = new RoomServiceClient(sfu, 'devkey', 'secret');
const seconds = Number(process.env.SECONDS ?? 24);
const recoverySeconds = Number(process.env.RECOVERY_SECONDS ?? 132);
assert(Number.isSafeInteger(seconds) && seconds >= 16 && Number.isSafeInteger(recoverySeconds) && recoverySeconds >= 16);
const shape = process.env.SHAPE_HOOK;
const recover = process.env.RECOVERY_HOOK;
assert(!!shape === !!recover, 'provide both hooks or neither');
const mode = process.env.BUFFER ?? 'production';
assert(['production', 'default'].includes(mode));
const chrome = process.env.CHROME;
const browser = await chromium.launch({ ...(chrome ? { executablePath: chrome } : { channel: 'chrome' }), args: [
	'--use-fake-device-for-media-stream', '--use-fake-ui-for-media-stream', '--mute-audio',
	'--disable-background-timer-throttling', '--disable-renderer-backgrounding',
		`--unsafely-treat-insecure-origin-as-secure=${site}`
]});
let viewer: Page | undefined;
let remoteBrowser: Browser | undefined;
try {
	if (process.env.SLOW_CDP) {
		const cdp = new URL(process.env.SLOW_CDP);
		assert(cdp.hostname === '198.18.1.2' && process.env.BENCHMARK_NETWORK?.startsWith('udp-downlink-'), 'attach only to the benchmark-owned private CDP process');
		const response = await fetch(new URL('/json/version', cdp));
		assert(response.ok, 'isolated browser CDP unavailable');
		const version = await response.json() as { webSocketDebuggerUrl: string };
		const ws = new URL(version.webSocketDebuggerUrl);
		ws.host = cdp.host; // The namespace proxy may advertise its loopback listener.
		remoteBrowser = await chromium.connectOverCDP(ws.href);
	}
	async function prepare(name: string, remote = false) {
		const b = remote ? remoteBrowser! : browser;
		const ctx = await b.newContext({ permissions: ['microphone', 'camera'], viewport: { width: 1100, height: 700 } });
		await ctx.addInitScript(({ defaultBuffer }: { defaultBuffer: boolean }) => {
			const peers: RTCPeerConnection[] = [];
			Reflect.set(window, 'audioPeers', peers);
			const Peer = window.RTCPeerConnection;
			window.RTCPeerConnection = class extends Peer {
				constructor(config?: RTCConfiguration) {
					super(config);
					peers.push(this);
				}
			};
			// A/B: leave all production subscription, E2EE, and codec choices unchanged.
			if (defaultBuffer) {
				const prop = Object.getOwnPropertyDescriptor(RTCRtpReceiver.prototype, 'jitterBufferTarget');
				if (prop?.set && prop.configurable) Object.defineProperty(RTCRtpReceiver.prototype, 'jitterBufferTarget', { ...prop, set() { prop.set!.call(this, null); } });
			}
		}, { defaultBuffer: mode === 'default' && name === 'Viewer' });
		const page = await ctx.newPage();
		await page.goto(url);
		await page.locator('.mic', { hasText: 'mute' }).waitFor();
		await page.fill('#name', name);
		await page.keyboard.press('Enter');
		await page.locator('.bar').waitFor();
		return page;
	}
	async function sample(page: Page, send = false) {
		return page.evaluate(async (send) => {
			const peers = Reflect.get(window, 'audioPeers') as RTCPeerConnection[];
			for (const peer of peers) {
				for (const endpoint of send ? peer.getSenders() : peer.getReceivers()) {
					if (endpoint.track?.kind !== 'audio') continue;
					const stats = await endpoint.getStats();
					const all = await peer.getStats();
					for (const stat of stats.values()) {
						if (stat.kind !== 'audio' || stat.type !== (send ? 'outbound-rtp' : 'inbound-rtp')) continue;
						const transport = all.get(stat.transportId);
						const pair = all.get(transport?.selectedCandidatePairId);
						return {
							id: stat.id, ssrc: stat.ssrc, at: stat.timestamp, codec: all.get(stat.codecId)?.mimeType,
							fmtp: all.get(stat.codecId)?.sdpFmtpLine,
							rtt: pair?.currentRoundTripTime, selectedProtocol: all.get(pair?.localCandidateId)?.protocol,
							target: 'jitterBufferTarget' in endpoint ? endpoint.jitterBufferTarget : undefined,
							stats: Object.fromEntries(['bytesSent', 'headerBytesSent', 'packetsSent', 'bytesReceived', 'packetsReceived',
								'packetsLost', 'packetsDiscarded', 'totalSamplesReceived', 'concealedSamples', 'silentConcealedSamples',
								'concealmentEvents', 'jitterBufferEmittedCount', 'jitterBufferDelay', 'jitterBufferMinimumDelay',
								'jitterBufferTargetDelay', 'insertedSamplesForDeceleration', 'removedSamplesForAcceleration',
								'totalAudioEnergy', 'jitter'].filter(k => stat[k] !== undefined).map(k => [k, stat[k]])),
							settings: send ? (() => { const s = endpoint.track?.getSettings(); return { sampleRate: s?.sampleRate, channelCount: s?.channelCount, echoCancellation: s?.echoCancellation, noiseSuppression: s?.noiseSuppression, autoGainControl: s?.autoGainControl }; })() : undefined,
							port: all.get(pair?.remoteCandidateId)?.port,
							remoteMediaVeth: all.get(pair?.remoteCandidateId)?.address === '198.18.0.1',
							// No PCM/audio recordings, no user device, no persistent identities.
						};
					}
				}
			}
			return undefined;
		}, send);
	}
	await rooms.listRooms();
	const host = await prepare('Publisher');
	await host.getByRole('button', { name: 'stop camera' }).click();
	const viewerPage = await prepare('Viewer', !!remoteBrowser);
	viewer = viewerPage;
	await viewerPage.getByRole('button', { name: 'stop camera' }).click();
	await viewerPage.getByRole('button', { name: 'mute', exact: true }).click();
	for (let i = 0; i < 50; i++) {
		const people = await rooms.listParticipants(room);
		const mic = people.find(p => p.name === 'Publisher')?.tracks.find(t => t.source === TrackSource.MICROPHONE);
		if (mic?.encryption === 1) break;
		assert(i < 49, 'sender did not publish encrypted microphone');
		await new Promise(r => setTimeout(r, 100));
	}
	console.log(JSON.stringify({ type:'environment', revision: execFileSync('git', ['rev-parse','HEAD'], { encoding:'utf8' }).trim(), mode, seconds, recoverySeconds, browser: browser.version(), network: process.env.BENCHMARK_NETWORK ?? 'loopback' }));
	let inbound: Awaited<ReturnType<typeof sample>>;
	let sent: Awaited<ReturnType<typeof sample>>;
	for (let i = 0; i < 100; i++) {
		inbound = await sample(viewerPage);
		sent = await sample(host, true);
		if (inbound && inbound.stats.totalAudioEnergy > 0 && inbound.stats.jitterBufferEmittedCount > 0 && sent?.codec?.toLowerCase() === 'audio/opus') break;
		assert(i < 99, 'no decoded nonzero audio');
		await new Promise(r => setTimeout(r, 100));
	}
	assert(inbound && sent);
	async function phase(name: string, length: number) {
		for (let t = 0; t <= length; t++) {
			const recv = await sample(viewerPage);
			const outbound = await sample(host, true);
			assert(recv && outbound);
			assert.equal(recv.selectedProtocol, 'udp', 'non-UDP route invalidates the packet impairment test');
			assert.equal(recv.codec?.toLowerCase(), 'audio/opus');
			if (remoteBrowser) {
				assert.equal(recv.remoteMediaVeth, true, 'unintended remote address bypassed benchmark veth');
				assert.equal(recv.port, 7892, 'unintended remote port bypassed benchmark veth');
			}
			assert.notEqual(recv.target, undefined, 'browser does not expose jitterBufferTarget');
			for (const k of ['concealedSamples', 'silentConcealedSamples', 'totalSamplesReceived',
				'jitterBufferEmittedCount', 'jitterBufferDelay', 'jitterBufferTargetDelay', 'jitterBufferMinimumDelay'])
				assert(Number.isFinite(recv.stats[k]), `browser does not expose required audio counter ${k}`);
			console.log(JSON.stringify({ type:'sample', phase:name, t, recv, outbound }));
			await new Promise(r => setTimeout(r, 1000));
		}
	}
	await phase('clean', 12);
	if (shape && recover) {
		execFileSync(shape, { stdio: 'inherit' });
		try { await phase('shaped', seconds); }
		finally { execFileSync(recover, { stdio: 'inherit' }); }
		await phase('recovered', recoverySeconds);
	}
	const final = await sample(viewerPage);
	assert(final && final.stats.totalSamplesReceived > inbound.stats.totalSamplesReceived);
	assert(final.stats.totalAudioEnergy > inbound.stats.totalAudioEnergy);
} finally {
	await viewer?.context().close().catch(() => {});
	await remoteBrowser?.close();
	await browser.close();
}
