/** Real Chromium test with two in-page peer connections, no ICE server, no account,
 * no real camera/screen, and only the generated synthetic marker video. */
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { stripTypeScriptTypes } from 'node:module';
import { chromium } from 'playwright-core';

const source = stripTypeScriptTypes(readFileSync(new URL('../src/lib/receiver-qoe.ts', import.meta.url), 'utf8'));
const direct = process.argv.includes('--direct');
const moduleUrl = 'data:text/javascript;base64,' + Buffer.from(source).toString('base64');
const browser = await chromium.launch({
	executablePath: process.env.CHROME || '/usr/bin/chromium',
	args: ['--disable-background-timer-throttling', '--disable-renderer-backgrounding', '--no-sandbox']
});
try {
	const page = await browser.newPage({ viewport: { width: 900, height: 600 } });
	await page.setContent('<video autoplay muted playsinline style="width:640px;height:360px"></video>');
	const result = await page.evaluate(async ({ moduleUrl, direct }) => {
		const { attachReceiverQoe, markerCrc } = await import(moduleUrl);
		const canvas = Object.assign(document.createElement('canvas'), { width: 640, height: 360 });
		const ctx = canvas.getContext('2d')!;
		// Request each source frame explicitly. A one-shot canvas update can
		// otherwise fall between the captureStream rate-limit ticks and be lost.
		const stream = canvas.captureStream(0);
		const canvasTrack = stream.getVideoTracks()[0] as CanvasCaptureMediaStreamTrack;
		const sender = direct ? undefined : new RTCPeerConnection({ iceServers: [] });
		const receiver = direct ? undefined : new RTCPeerConnection({ iceServers: [] });
		const video = document.querySelector('video')!;
		const sleep = (ms: number) => new Promise((resolve) => setTimeout(resolve, ms));
		let counter = 0, mode = 'motion', dispose: (() => void) | undefined;
		let stamp = 1000, timer = 0;
		function draw() {
			counter++;
			if (mode === 'motion') stamp = 1000 + counter;
			ctx.fillStyle = '#123456';
			ctx.fillRect(0, 0, 640, 360);
			const payload = stamp << 4 | markerCrc(stamp);
			const bars = [0, 1, 0, 1, ...Array.from({ length: 24 }, (_, i) => payload >> (23 - i) & 1), 1, 0];
			bars.forEach((bit, i) => { ctx.fillStyle = bit ? 'white' : 'black'; ctx.fillRect(15 + i * 14, 20, 14, 30); });
			ctx.fillStyle = '#ffaa44';
			ctx.fillRect(counter * 9 % 600, 180, 20, 20);
			canvasTrack.requestFrame();
		}
		try {
			draw();
			timer = window.setInterval(draw, 1000 / 24);
			if (sender && receiver) {
				const pendingSender: RTCIceCandidate[] = [], pendingReceiver: RTCIceCandidate[] = [];
				sender.onicecandidate = ({ candidate }) => {
					if (!candidate) return;
					if (receiver.remoteDescription) receiver.addIceCandidate(candidate).catch(console.error);
					else pendingSender.push(candidate);
				};
				receiver.onicecandidate = ({ candidate }) => {
					if (!candidate) return;
					if (sender.remoteDescription) sender.addIceCandidate(candidate).catch(console.error);
					else pendingReceiver.push(candidate);
				};
				sender.addTrack(stream.getVideoTracks()[0], stream);
				receiver.ontrack = (event) => { video.srcObject = new MediaStream([event.track]); };
				await sender.setLocalDescription(await sender.createOffer());
				await receiver.setRemoteDescription(sender.localDescription!);
				for (const candidate of pendingSender) await receiver.addIceCandidate(candidate);
				await receiver.setLocalDescription(await receiver.createAnswer());
				await sender.setRemoteDescription(receiver.localDescription!);
				for (const candidate of pendingReceiver) await sender.addIceCandidate(candidate);
			} else video.srcObject = stream;
			for (let i = 0; i < 200 && !video.videoWidth; i++) await sleep(50);
			if (!video.videoWidth) throw Error('No decoded video (local peer connectivity unavailable?)');
			const track = receiver?.getReceivers().find(end => end.track.kind === 'video');
			const host = window as any;
			dispose = attachReceiverQoe(video, () => track ? track.getStats() : Promise.resolve(undefined));
			const api = host.aerogelReceiverQoe;
			const initial = await api.sample();
			// Off by default, even when the actual video is playing.
			api.setMarker(22 / 640, (22 + 29 * 14) / 640, 35 / 360);
			await sleep(300);
			await api.sample();
			await sleep(2200);
			const motion = await api.sample();
			// Change non-marker pixels while the synthetic marker remains fixed;
			// this separates real compositor frames from unique source stamps.
			mode = 'repeat'; stamp = 10000;
			await sleep(300); await api.sample();
			await sleep(1400);
			const repeat = await api.sample();
			clearInterval(timer);
			stamp = 10001; draw();
			await sleep(1000);
			const staticA = await api.sample();
			stamp = 10002; draw();
			await sleep(1000);
			const staticB = await api.sample();
			// Replacement track invalidates calibration without sampling it.
			video.srcObject = canvas.captureStream(0);
			await sleep(100);
			try { await api.sample(); } catch { /* expected possible revision change */ }
			const replacement = await api.sample();
			(video.srcObject as MediaStream)?.getTracks().forEach(t => t.stop());
			dispose(); dispose = undefined;
			let detached = false;
			try { await api.sample(); } catch { detached = true; }
			return { initial, motion, repeat, staticA, staticB, replacement, detached, globalRemoved: !host.aerogelReceiverQoe };
		} finally {
			if (dispose) dispose();
			clearInterval(timer);
			stream.getTracks().forEach(t => t.stop());
			sender?.close(); receiver?.close();
		}
	}, { moduleUrl, direct });
	console.log(JSON.stringify(result));
	assert.equal(result.initial.markerEnabled, false);
	if (direct) assert.equal(result.motion.rtp, undefined);
	else assert(result.motion.rtp.decodedFps > 5, 'real receiver decoded cadence');
	assert(result.motion.presentation.compositorFps > 5, 'compositor cadence');
	assert(result.motion.presentation.observedMarkerFps > 5, 'unique source marker cadence');
	assert(result.motion.presentation.markerCoverage > 0.8, 'fixture decoding coverage');
	assert(result.repeat.presentation.compositorFps > 5, 'repeated marker still presented');
	assert.equal(result.repeat.presentation.observedMarkerFps, 0);
	assert(result.repeat.presentation.repeatedMarkers > 5);
	assert.equal(result.staticA.videoSnapshotMarker, 10001);
	assert.equal(result.staticB.videoSnapshotMarker, 10002);
	assert.equal(result.replacement.markerEnabled, false);
	assert(result.detached && result.globalRemoved);
	process.stdout.write(`receiver QoE browser test passed (${direct ? 'direct synthetic video, no RTC stats' : 'local peer-to-peer RTC'})\n`);
} finally {
	await browser.close();
}
