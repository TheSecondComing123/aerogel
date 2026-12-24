import assert from 'node:assert/strict';
import { test } from 'node:test';
import { decodeMarker, emptyPresentation, inbound, markerCrc, observeMarker, presentationDelta, receiverQoeEnabled, rtpDelta } from './receiver-qoe.ts';

const levels = (stamp: number) => {
	const payload = (stamp << 4) | markerCrc(stamp);
	return [0, 1, 0, 1, ...Array.from({ length: 24 }, (_, i) => (payload >> (23 - i)) & 1), 1, 0].map(x => x ? 240 : 12);
};

test('only explicit loopback URLs opt in', () => {
	for (const host of ['localhost', '127.0.0.1', '[::1]'])
		assert(receiverQoeEnabled({ hostname: host, search: '?receiver-qoe=1' }));
	for (const host of ['aerogel.app', 'localhost.evil', '192.168.0.5'])
		assert(!receiverQoeEnabled({ hostname: host, search: '?receiver-qoe=1' }));
	assert(!receiverQoeEnabled({ hostname: 'localhost', search: '' }));
	assert(!receiverQoeEnabled({ hostname: 'localhost', search: '?receiver-qoe=0' }));
});

test('fixture marker checks anchors, contrast, CRC and all single bit corruptions', () => {
	for (const stamp of [0, 1, 17, 94523, (1 << 20) - 1]) {
		assert.equal(decodeMarker(levels(stamp)), stamp);
		for (let i = 0; i < 30; i++) {
			const corrupted = levels(stamp);
			corrupted[i] = corrupted[i] === 240 ? 12 : 240;
			assert.equal(decodeMarker(corrupted), undefined);
		}
	}
	assert.equal(decodeMarker(Array(30).fill(100)), undefined);
	assert.equal(decodeMarker([]), undefined);
});

test('marker transitions handle repeats, invalid frames, wrap and older IDs independently', () => {
	const p = emptyPresentation();
	for (const stamp of [(1 << 20) - 1, (1 << 20) - 1, undefined, 0, (1 << 20) - 1, 10, 10]) observeMarker(p, stamp);
	assert.deepEqual(p, { callbacks: 0, valid: 6, advanced: 2, repeated: 2, older: 1, invalid: 1, lastMarker: 10 });
	const result = presentationDelta({ at: 0, hidden: false, picture: { ...emptyPresentation(), frames: 50 } },
		{ at: 1000, hidden: true, picture: { ...p, frames: 56, callbacks: 7 } });
	assert.equal(result.compositorFps, 6);
	assert.equal(result.callbackFps, 7);
	assert.equal(result.observedMarkerFps, 2);
	assert.equal(result.visibleThroughout, false);
	assert.equal(result.markerCoverage, 6 / 7);
});

const report = (id = 'private-track', timestamp = 500, framesDecoded = 100, bytesReceived = 5000, additional: unknown[] = []) =>
	new Map<string, unknown>([
		[id, { id, timestamp, kind: 'video', type: 'inbound-rtp', codecId: 'c', framesDecoded, bytesReceived, totalDecodeTime: framesDecoded / 100, privateAddress: 'must-not-leak' }],
		['c', { id: 'c', type: 'codec', mimeType: 'video/H264' }],
		...additional.map((value, i) => ['additional-' + i, value] as const)
	]) as unknown as RTCStatsReport;

test('only exact video inbound stats and allowlisted outputs; ambiguous reports rejected', () => {
	const first = inbound(report()), last = inbound(report('private-track', 1500, 155, 105000));
	assert(first && last);
	const delta = rtpDelta(first, last);
	assert.equal(delta?.decodedFps, 55);
	assert.equal(delta?.kbps, 800);
	assert(Math.abs((delta?.decodeMsPerFrame ?? 0) - 10) < 1e-9);
	assert.equal(delta?.receivedFps, undefined);
	assert(!JSON.stringify(delta).includes('private'));
	assert(!inbound(report('private-track', 500, 100, 5000, [{ type: 'inbound-rtp', kind: 'video', framesDecoded: 3 }])));
});

test('new report, RTC clock reset, counters reset and missing stats never invent rates', () => {
	const first = inbound(report()), changed = inbound(report('different', 1000, 120, 5500)), reset = inbound(report('private-track', 1500, 0, 100));
	assert.equal(rtpDelta(first, changed)?.decodedFps, undefined);
	assert.equal(rtpDelta(first, reset)?.decodedFps, undefined);
	assert.equal(rtpDelta(first, reset)?.kbps, undefined);
	assert.equal(rtpDelta(first, first)?.decodedFps, undefined);
	assert.equal(rtpDelta(first)?.decodedFps, undefined);
});


test('repair counters are per exact stream and missing or reset fields are unknown', () => {
	const first = report(), last = report('private-track', 1500, 155, 105000);
	const a = first.get('private-track'), b = last.get('private-track');
	Object.assign(a, { packetsReceived: 200, nackCount: 8, pliCount: 2, firCount: 0,
		keyFramesDecoded: 4, fecPacketsReceived: 10, fecPacketsDiscarded: 1, fecBytesReceived: 12000,
		retransmittedPacketsReceived: 5, retransmittedBytesReceived: 6000,
		jitterBufferTargetDelay: 1, jitterBufferEmittedCount: 100 });
	Object.assign(b, { packetsReceived: 300, nackCount: 12, pliCount: 1, firCount: 0,
		keyFramesDecoded: 5, fecPacketsReceived: 14, fecPacketsDiscarded: 2, fecBytesReceived: 16800,
		retransmittedPacketsReceived: 7, retransmittedBytesReceived: 8400,
		jitterBufferTargetDelay: 2.5, jitterBufferEmittedCount: 150 });
	const delta = rtpDelta(inbound(first), inbound(last));
	assert.equal(delta?.packetsReceived, 100);
	assert.equal(delta?.nackCount, 4);
	assert.equal(delta?.pliCount, undefined); // reset, not negative or zero
	assert.equal(delta?.firCount, 0); // present, unchanged
	assert.equal(delta?.keyFramesDecoded, 1);
	assert.equal(delta?.fecPacketsReceived, 4);
	assert.equal(delta?.fecPacketsDiscarded, 1);
	assert.equal(delta?.fecBytesReceived, 4800);
	assert.equal(delta?.retransmittedPacketsReceived, 2);
	assert.equal(delta?.retransmittedBytesReceived, 2400);
	assert.equal(delta?.jitterBufferTargetMsPerFrame, 30);
	assert.equal(rtpDelta(inbound(report()), inbound(last))?.fecPacketsReceived, undefined);
	assert(!JSON.stringify(delta).includes('private'));
});
