import assert from 'node:assert/strict';
import { test } from 'node:test';
import { RemoteParticipant, Track, VideoPreset, type RemoteVideoTrack } from 'livekit-client';
import { screenProfile, subscriptions } from './screen.ts';

const screen = (trackSid: string, isEncrypted = true, isMuted = false) => ({
	trackSid, isEncrypted, isMuted, source: 'screen_share'
});

test('screen profile preserves text detail and offers a 200 kbps base', () => {
	const { capture, publish } = screenProfile(VideoPreset);
	assert.deepEqual(capture, { contentHint: 'text', selfBrowserSurface: 'exclude',
		resolution: { width: 2560, height: 1440, frameRate: 15 } });
	assert.equal(publish.videoCodec, 'h264');
	assert.equal(publish.simulcast, true);
	assert.equal(publish.backupCodec, false);
	assert.equal(publish.degradationPreference, 'maintain-resolution');
	assert.deepEqual(publish.screenShareEncoding, { maxBitrate: 3_000_000, maxFramerate: 15 });
	assert.deepEqual(publish.screenShareSimulcastLayers?.map(layer => [layer.width, layer.height, layer.encoding.maxBitrate, layer.encoding.maxFramerate]), [
		[640, 360, 200_000, 15], [1280, 720, 750_000, 15]
	]);
});

test('experimental motion profile requests 1440p60 while retaining lower layers', () => {
	const { capture, publish } = screenProfile(VideoPreset, true);
	assert.deepEqual(capture.resolution, { width: 2560, height: 1440, frameRate: 60 });
	assert.equal(capture.contentHint, 'motion');
	assert.equal(publish.backupCodec, false);
	assert.equal(publish.degradationPreference, 'maintain-framerate');
	assert.deepEqual(publish.screenShareEncoding, { maxBitrate: 16_000_000, maxFramerate: 60 });
	assert.deepEqual(publish.screenShareSimulcastLayers?.map(layer => [layer.width, layer.height, layer.encoding.maxBitrate, layer.encoding.maxFramerate]), [
		[640, 360, 200_000, 15], [1280, 720, 1_500_000, 30]
	]);
});

test('explicit 1080p60 motion bounds the full layer while preserving weak-link layers', () => {
	const { capture, publish } = screenProfile(VideoPreset, 'motion');
	assert.deepEqual(capture, { contentHint: 'motion', selfBrowserSurface: 'exclude',
		resolution: { width: 1920, height: 1080, frameRate: 60 } });
	assert.equal(publish.videoCodec, 'h264');
	assert.equal(publish.simulcast, true);
	assert.equal(publish.backupCodec, false);
	assert.equal(publish.degradationPreference, 'maintain-framerate');
	assert.deepEqual(publish.screenShareEncoding, { maxBitrate: 9_000_000, maxFramerate: 60 });
	assert.deepEqual(publish.screenShareSimulcastLayers?.map(layer => [layer.width, layer.height, layer.encoding.maxBitrate, layer.encoding.maxFramerate]), [
		[640, 360, 200_000, 15], [1280, 720, 1_500_000, 30]
	]);
});

test('explicit 1440p30 clarity preserves text and default 360p15 fallback', () => {
	const { capture, publish } = screenProfile(VideoPreset, 'clarity');
	assert.deepEqual(capture, { contentHint: 'text', selfBrowserSurface: 'exclude',
		resolution: { width: 2560, height: 1440, frameRate: 30 } });
	assert.equal(publish.videoCodec, 'h264');
	assert.equal(publish.simulcast, true);
	assert.equal(publish.backupCodec, false);
	assert.equal(publish.degradationPreference, 'maintain-resolution');
	assert.deepEqual(publish.screenShareEncoding, { maxBitrate: 6_000_000, maxFramerate: 30 });
	assert.deepEqual(publish.screenShareSimulcastLayers?.map(layer => [layer.width, layer.height, layer.encoding.maxBitrate, layer.encoding.maxFramerate]), [
		[640, 360, 200_000, 15], [1280, 720, 750_000, 15]
	]);
	assert.deepEqual(screenProfile(VideoPreset, false), screenProfile(VideoPreset));
	assert.deepEqual(screenProfile(VideoPreset, true), screenProfile(VideoPreset, 'motion-1440'));
});

test('concurrent shares subscribe to exactly one eligible screen and keep it stable', () => {
	const a = screen('A'), b = screen('B'), hidden = screen('C', true, true), open = screen('D', false);
	const tracks = [hidden, open, a, b];
	let plan = subscriptions(tracks, undefined, 'screen_share');
	assert.equal(plan.screen, 'A');
	assert.deepEqual(tracks.filter(plan.wants), [a]);

	plan = subscriptions([b, open, a, hidden], plan.screen, 'screen_share');
	assert.equal(plan.screen, 'A');
	assert.deepEqual(tracks.filter(plan.wants), [a]);
});

test('a stopped, muted, or unencrypted current screen gives way without receiving both', () => {
	const a = screen('A'), b = screen('B');
	for (const tracks of [[b], [screen('A', true, true), b], [screen('A', false), b]]) {
		const plan = subscriptions(tracks, a.trackSid, 'screen_share');
		assert.equal(plan.screen, 'B');
		assert.deepEqual(tracks.filter(plan.wants), [b]);
	}
	assert.equal(subscriptions([screen('A', false), screen('B', true, true)], 'A', 'screen_share').screen, undefined);
});

test('other encrypted media is unaffected even when muted, unencrypted media stays excluded', () => {
	const a = screen('A');
	const audio = { ...screen('audio', true, true), source: 'microphone' };
	const camera = { ...screen('camera'), source: 'camera' };
	const open = { ...screen('open', false), source: 'microphone' };
	const tracks = [a, audio, camera, open];
	assert.deepEqual(tracks.filter(subscriptions(tracks, undefined, 'screen_share').wants), [a, audio, camera]);
});

/** Focused pinned-SDK regression: construct actual remote SDK video tracks with fake
 * browser media primitives, checking the source-specific adaptive settings. */
test('screen uses physical pixels without changing camera or disabled adaptive defaults', () => {
	const original = { pixelDensity: 1, pauseVideoInBackground: false };
	for (const [source, input, expected] of [
		[Track.Source.ScreenShare, original, { ...original, pixelDensity: 'screen' }],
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
