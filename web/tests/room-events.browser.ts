/** Real pinned SDK media-element lifecycle, offline Chromium. Uses only a
 * generated canvas and unconnected (silent) audio destination, no device/SFU.
 * Run: CHROME=/path/to/chromium node tests/room-events.browser.ts */
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { stripTypeScriptTypes } from 'node:module';
import { chromium } from 'playwright-core';

const moduleSource = stripTypeScriptTypes(readFileSync(new URL('../src/lib/room-events.ts', import.meta.url), 'utf8'));
const moduleUrl = 'data:text/javascript;base64,' + Buffer.from(moduleSource).toString('base64');
const browser = await chromium.launch({
	...(process.env.CHROME ? { executablePath: process.env.CHROME } : { channel: 'chrome' }),
	args: ['--mute-audio', '--autoplay-policy=no-user-gesture-required']
});
try {
	const context = await browser.newContext({ offline: true });
	const page = await context.newPage();
	const requests: string[] = [];
	page.on('request', (request) => requests.push(request.url()));
	await page.setContent('<main></main>');
	await page.addScriptTag({ path: new URL('../node_modules/livekit-client/dist/livekit-client.umd.js', import.meta.url).pathname });
	const got = await page.evaluate(async (moduleUrl) => {
		const { settledRoomUpdate, Speakers, visiblePicture } = await import(moduleUrl);
		const kit = (globalThis as any).LivekitClient;
		const audio = new AudioContext();
		const audioTrack = () => {
			// No node connected to the silent destination; never captures
			// microphone or produces an audible signal.
			const track = audio.createMediaStreamDestination().stream.getAudioTracks()[0];
			return new kit.RemoteAudioTrack(track, 'TR_audio', {});
		};
		const pub = (kind: string) => new kit.RemoteTrackPublication(kind, {
			sid: 'TR_fixture', name: 'fixture', source: kind === 'video' ? 3 : 2,
			muted: false, encryption: 1, type: kind === 'video' ? 1 : 0
		}, true);
		try {
			const oldBox = document.createElement('div'), old = pub('audio');
			old.on(kit.TrackEvent.Unsubscribed, (track: any) => {
				// Old guest code, after the SDK already detached.
				for (const element of track.detach()) element.remove();
			});
			for (let i = 0; i < 30; i++) {
				const track = audioTrack();
				old.setTrack(track);
				oldBox.append(track.attach());
				old.setTrack(undefined);
				track.mediaStreamTrack.stop();
			}
			const leaked = oldBox.children.length;
			oldBox.replaceChildren();

			const ownBox = document.createElement('div'), speakers = new Speakers(ownBox), current = pub('audio');
			const elements = new Set();
			let maxChildren = 0;
			current.on(kit.TrackEvent.Unsubscribed, (track: any) => speakers.remove(track));
			for (let i = 0; i < 30; i++) {
				const track = audioTrack();
				current.setTrack(track);
				// Repeated room/speaker events must not force reattachment.
				for (let j = 0; j < 20; j++) speakers.sync(new Set([track]));
				elements.add(ownBox.firstChild);
				maxChildren = Math.max(maxChildren, ownBox.children.length);
				current.setTrack(undefined);
				if (ownBox.children.length) throw Error('owned audio still parented after SDK unsubscribe');
				track.mediaStreamTrack.stop();
			}
			speakers.clear();

			const canvas = Object.assign(document.createElement('canvas'), { width: 160, height: 90 });
			const stream = canvas.captureStream(0), source = stream.getVideoTracks()[0];
			const screen = pub('video'), track = new kit.RemoteVideoTrack(source, 'TR_screen', {});
			screen.setTrack(track);
			const video = Object.assign(document.createElement('video'), { muted: true, autoplay: true, playsInline: true });
			document.querySelector('main')!.append(video);
			track.attach(video);
			canvas.getContext('2d')!.fillRect(0, 0, 160, 90);
			(source as CanvasCaptureMediaStreamTrack).requestFrame();
			let oldHandleStillAssigned = false, projections = 0;
			const render = settledRoomUpdate(() => true, () => {
				projections++;
				if (!visiblePicture(screen)) video.remove();
			});
			screen.on(kit.TrackEvent.Unsubscribed, () => {
				oldHandleStillAssigned = screen.track === track;
				render();
			});
			screen.setTrack(undefined);
			for (let i = 0; i < 100; i++) render();
			await new Promise<void>((resolve) => queueMicrotask(resolve));
			source.stop();
			return { leaked, retained: ownBox.children.length, maxChildren, distinctElements: elements.size,
				oldHandleStillAssigned, projections, staleVideoRemoved: !video.isConnected };
		} finally {
			await audio.close();
		}
	}, moduleUrl);
	assert.deepEqual(requests, []);
	assert.equal(got.leaked, 30);
	assert.equal(got.retained, 0);
	assert.equal(got.maxChildren, 1);
	assert.equal(got.oldHandleStillAssigned, true);
	assert.equal(got.projections, 1);
	assert.equal(got.staleVideoRemoved, true);
	console.log(JSON.stringify(got));
	await context.close();
} finally {
	await browser.close();
}
