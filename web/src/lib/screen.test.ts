import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import { RemoteParticipant, Track, type RemoteVideoTrack } from 'livekit-client';
import { captureScreen, publishScreen, smallScreen, subscriptions, wakeChip } from './screen.ts';

const screen = (trackSid: string, isEncrypted = true, isMuted = false) => ({
	trackSid, isEncrypted, isMuted, source: 'screen_share'
});
const owned = (publication: ReturnType<typeof screen>, participantId = publication.trackSid) => ({ publication, participantId });
const planFor = (tracks: ReturnType<typeof owned>[], previous?: string) =>
	subscriptions(tracks, previous, 'screen_share', 'screen_share_audio');
const wanted = (tracks: ReturnType<typeof owned>[], previous?: string) => tracks.filter(planFor(tracks, previous).wants).map(({ publication }) => publication.trackSid);

test('screen shares retain native text quality but offer a second adaptive layer', () => {
	assert.deepEqual(captureScreen, { contentHint: 'motion', selfBrowserSurface: 'exclude',
		resolution: { width: 2560, height: 1440, frameRate: 30 } });
	assert.equal(publishScreen.videoCodec, 'h264');
	assert.equal(publishScreen.simulcast, true);
	assert.equal(publishScreen.backupCodec, false);
	assert.equal(publishScreen.degradationPreference, 'maintain-resolution');
	assert.deepEqual(publishScreen.screenShareEncoding, { maxBitrate: 10_000_000, maxFramerate: 30 });
});

test('Firefox screen publishing prefers its negotiated H.264 profile without changing Chrome', () => {
	const patch = readFileSync(new URL('../../patches/livekit-client.patch', import.meta.url), 'utf8');
	const expression = patch.match(/^\+\s*const profile = 'profile-level-id=' \+ \((.+)\);$/m)?.[1];
	assert(expression, 'pinned LiveKit patch must set the screen codec preference');
	const profile = new Function('track', 'Track', 'isFireFox', `return ${expression}`);
	const Track = { Source: { ScreenShare: 'screen_share', Camera: 'camera' } };
	assert.equal(profile({ source: Track.Source.ScreenShare }, Track, () => true), '42e01f');
	assert.equal(profile({ source: Track.Source.ScreenShare }, Track, () => false), '42001f');
	assert.equal(profile({ source: Track.Source.Camera }, Track, () => true), '42e01f');
});

test('concurrent shares subscribe to exactly one eligible screen and keep it stable', () => {
	const a = screen('A'), b = screen('B'), hidden = screen('C', true, true), open = screen('D', false);
	const tracks = [hidden, open, a, b].map((publication) => owned(publication));
	let plan = planFor(tracks);
	assert.equal(plan.screen, 'A');
	assert.deepEqual(tracks.filter(plan.wants).map(({ publication }) => publication), [a]);

	plan = planFor([b, open, a, hidden].map((publication) => owned(publication)), plan.screen);
	assert.equal(plan.screen, 'A');
	assert.deepEqual(tracks.filter(plan.wants).map(({ publication }) => publication), [a]);
});

test('a stopped, muted, or unencrypted current screen gives way without receiving both', () => {
	const a = screen('A'), b = screen('B');
	for (const tracks of [[b], [screen('A', true, true), b], [screen('A', false), b]]) {
		const plan = planFor(tracks.map((publication) => owned(publication)), a.trackSid);
		assert.equal(plan.screen, 'B');
		assert.deepEqual(wanted(tracks.map((publication) => owned(publication)), a.trackSid), ['B']);
	}
	assert.equal(planFor([screen('A', false), screen('B', true, true)].map((publication) => owned(publication)), 'A').screen, undefined);
});

test('other encrypted media is unaffected even when muted, unencrypted media stays excluded', () => {
	const a = screen('A');
	const audio = { ...screen('audio', true, true), source: 'microphone' };
	const camera = { ...screen('camera'), source: 'camera' };
	const open = { ...screen('open', false), source: 'microphone' };
	const tracks = [a, audio, camera, open];
	assert.deepEqual(wanted(tracks.map((publication) => owned(publication))), ['A', 'audio', 'camera']);
});

test('screen sound follows only the selected participant while microphones remain audible', () => {
	const tracks = [
		owned(screen('A'), 'alice'),
		owned({ ...screen('A-sound'), source: 'screen_share_audio' }, 'alice'),
		owned(screen('B'), 'bob'),
		owned({ ...screen('B-sound'), source: 'screen_share_audio' }, 'bob'),
		owned({ ...screen('B-mic'), source: 'microphone' }, 'bob')
	];
	assert.deepEqual(wanted(tracks), ['A', 'A-sound', 'B-mic']);
	assert.deepEqual(wanted(tracks, 'B'), ['B', 'B-sound', 'B-mic']);
	assert.deepEqual(wanted(tracks.slice(2), 'A'), ['B', 'B-sound', 'B-mic'], 'sound follows handoff');
	assert.deepEqual(wanted(tracks.slice(1), 'A'), ['B', 'B-sound', 'B-mic'], 'sound follows video even when audio arrives first');
});

test('screen sound requires an eligible picture and encryption', () => {
	const a = owned(screen('A'), 'alice');
	const sound = owned({ ...screen('sound'), source: 'screen_share_audio' }, 'alice');
	const plain = owned({ ...screen('plain', false), source: 'screen_share_audio' }, 'alice');
	const mic = owned({ ...screen('mic'), source: 'microphone' }, 'alice');
	assert.deepEqual(wanted([sound, mic]), ['mic'], 'no video, no screen sound');
	assert.deepEqual(wanted([owned(screen('A', true, true), 'alice'), sound]), [], 'muted video stops screen sound');
	assert.deepEqual(wanted([a, sound, plain, mic]), ['A', 'sound', 'mic']);
	assert.deepEqual(wanted([a, mic]), ['A', 'mic'], 'video can precede audio');
});

/** Focused pinned-SDK regression: construct actual remote SDK video tracks with fake
 * browser media primitives, checking the source-specific adaptive settings. */
test('a shared screen is asked for at twice its tile at least, without changing camera or disabled adaptive defaults', () => {
	const original = { pixelDensity: 1, pauseVideoInBackground: false };
	for (const [source, input, expected] of [
		[Track.Source.ScreenShare, original, { ...original, pixelDensity: 2 }],
		[Track.Source.Camera, original, original],
		[Track.Source.ScreenShare, undefined, undefined]
	] as const) {
		const publication = {
			source, isMuted: false, track: undefined as RemoteVideoTrack | undefined,
			setTrack(track: RemoteVideoTrack) { this.track = track; }
		};
		const participant = Object.assign(Object.create(RemoteParticipant.prototype), {
			volumeMap: new Map(), getTrackPublicationBySid: () => publication
		});
		participant.addSubscribedMediaTrack(
			{ kind: 'video', id: 'video', readyState: 'live', enabled: true },
			'TR_test', { addEventListener() {} }, {}, input
		);
		assert(publication.track);
		try {
			const internal = publication.track as unknown as { adaptiveStreamSettings?: unknown };
			assert.deepEqual(internal.adaptiveStreamSettings, expected);
			assert.deepEqual(original, { pixelDensity: 1, pauseVideoInBackground: false });
		} finally {
			publication.track.stop();
		}
	}
});


test('encoder warm-up releases its frame and encoder on every failure path', async () => {
	const originals = ['VideoEncoder', 'VideoFrame'].map((key) => [key, Object.getOwnPropertyDescriptor(globalThis, key)] as const);
	let fail: 'configure' | 'encode' | 'flush' | undefined;
	let encoders = 0, frames = 0;
	class Encoder {
		state = 'unconfigured';
		constructor() { encoders++; }
		configure() {
			if (fail === 'configure') throw new Error('configure');
			this.state = 'configured';
		}
		encode() { if (fail === 'encode') throw new Error('encode'); }
		async flush() { if (fail === 'flush') throw new Error('flush'); }
		close() { assert.notEqual(this.state, 'closed'); this.state = 'closed'; encoders--; }
	}
	class Frame {
		constructor() { frames++; }
		close() { frames--; }
	}
	try {
		Object.defineProperty(globalThis, 'VideoEncoder', { configurable: true, value: Encoder });
		Object.defineProperty(globalThis, 'VideoFrame', { configurable: true, value: Frame });
		for (const stage of ['configure', 'encode', 'flush', undefined] as const) {
			fail = stage;
			if (stage) await assert.rejects(wakeChip(), new RegExp(stage));
			else await wakeChip();
			assert.deepEqual([encoders, frames], [0, 0], `cleanup after ${stage ?? 'success'}`);
		}
	} finally {
		for (const [key, descriptor] of originals) {
			if (descriptor) Object.defineProperty(globalThis, key, descriptor);
			else Reflect.deleteProperty(globalThis, key);
		}
	}
});

test('the small version of a screen keeps its shape', () => {
	const size = (width: number, height: number) => smallScreen({ width, height }).slice(0, 2);
	assert.deepEqual(size(2560, 1440), [1280, 720]);
	assert.deepEqual(size(800, 1600), [640, 1280]);
	assert.deepEqual(size(2560, 640), [1280, 320]);
	assert.deepEqual(size(900, 600), [900, 600]);
});
