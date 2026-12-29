import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import type { TextStreamReader } from 'livekit-client';
import { read as drawPoints, hear, hits, letters, SIZES, understand, width } from './draw.ts';
import { hearing, Patience } from './patience.ts';
import { ink, label, load, wheel } from './rules.ts';
import { clock, Consent, extras, list, read as readRec, write as writeRec } from './rec.ts';
import { read as readSign, write as writeSign } from './sign.ts';
import { read as readWords } from './words.ts';
import { CHAT, WORDS, maxText, validSize, validText, readText } from './wire.ts';

const cases = JSON.parse(readFileSync(new URL('../../../contracts/call.json', import.meta.url), 'utf8'));

test('shared hand and reaction contract', () => {
	for (const [text, want] of cases.signs) {
		const sign = readSign(text);
		assert.equal(sign === undefined ? null : writeSign(sign), want, JSON.stringify(text));
	}
});

test('shared recording contract', () => {
	for (const [text, want] of cases.rec) {
		const word = readRec(text);
		assert.equal(word === undefined ? null : writeRec(word), want, JSON.stringify(text));
	}
	for (const steps of cases.recAsked) {
		const ben = new Consent('ben');
		for (const [from, said, sent, sees] of steps) {
			const back =
				from === 'ben' ? ben.answer(said === 'yes') : from === 'away' ? ben.away() : from === 'left' ? ben.left(said) : ben.hear(from, from === 'maya', readRec(said)!);
			assert.equal(back ? writeRec(back) : null, sent, `${from} ${said}`);
			const rec = ben.rec && `${ben.rec.at.replace(/^./, (x) => x.toUpperCase())} ${ben.rec.ms} ${ben.rec.yes}`;
			assert.equal(rec ?? null, sees, `${from} ${said}`);
		}
	}
});

test('a yes is for one recorder', () => {
	const ben = new Consent('ben');
	ben.hear('maya', true, readRec('ask 5 c')!);
	ben.answer(true);
	ben.away();
	assert.equal(ben.hear('theo', true, readRec('ask 5 c')!), undefined);
	assert.deepEqual(ben.rec?.yes, ['theo']);
});

test('shared drawing point contract', () => {
	for (const [text, want] of cases.drawPoints)
		assert.deepEqual(drawPoints(text).map(([x, y]) => [Math.round(x * 10000), Math.round(y * 10000)]), want, JSON.stringify(text));
});

test('shared drawing metadata contract', async () => {
	assert.equal(understand({ on: 'ana', line: '7', tool: 'text', color: '1', text: 'early' }, 'ben'), undefined, 'no text before the rules say what it may be');
	await load(readFileSync(new URL('./rules.wasm', import.meta.url)));
	for (const [said, by, want] of cases.drawMetadata)
		assert.deepEqual(understand(said, by) ?? null, want, JSON.stringify(said));
	for (const [text, want] of cases.drawLabels) assert.equal(label(text), want, JSON.stringify(text));
	// One wheel for all of them, so each case is long after the last.
	cases.drawWheel.forEach(([turns, want]: [[number, boolean, number][], number[]], i: number) =>
		assert.deepEqual(turns.map(([up, notch, now]) => wheel(up, notch, now + i * 1e4)), want, JSON.stringify(turns)));
});

test('the sizes are those of the rules, and the old two are among them', async () => {
	await load(readFileSync(new URL('./rules.wasm', import.meta.url)));
	for (let size = 1; size <= SIZES; size++) {
		assert.equal(width({ tool: 'pen', size }), ink(0, size));
		assert.equal(width({ tool: 'marker', size }), ink(1, size));
		for (const h of [300, 720, 1080]) assert.ok(Math.abs(letters(size, h) - ink(2, size, h)!) < 1e-3);
	}
	assert.deepEqual([3, 5].flatMap((size) => [width({ tool: 'box', size }), width({ tool: 'marker', size })]), [4, 14, 8, 24]);
});

test('the eraser finds a mark where it is drawn', () => {
	const mark = (tool: 'pen' | 'arrow' | 'box' | 'text', points: [number, number][], text?: string) => ({ look: { tool, color: 0, size: 3, keep: true }, points, text });
	const at = (mark: Parameters<typeof hits>[0], x: number, y: number) => hits(mark, [x, y], 1000, 500);
	const pen = mark('pen', [[0.1, 0.1], [0.5, 0.1], [0.5, 0.5]]);
	assert.deepEqual([at(pen, 300, 55), at(pen, 300, 70), at(pen, 505, 200), at(pen, 300, 200)], [true, false, true, false]);
	assert.ok(at(mark('pen', [[0.2, 0.2]]), 203, 103), 'a dot');
	const box = mark('box', [[0.1, 0.1], [0.5, 0.5]]);
	assert.deepEqual([at(box, 100, 150), at(box, 300, 250), at(box, 300, 175)], [true, true, false], 'its sides, not what is in it');
	const arrow = mark('arrow', [[0.1, 0.1], [0.3, 0.3], [0.5, 0.1]]);
	assert.deepEqual([at(arrow, 300, 50), at(arrow, 300, 150)], [true, false], 'from end to end');
	const text = mark('text', [[0.5, 0.5]], 'here');
	assert.deepEqual([at(text, 520, 250), at(text, 520, 290), at(text, 480, 250), at(text, 700, 250)], [true, false, false, false]);
	assert.ok(!at(mark('pen', []), 0, 0));
});

test('a recording is told in words', () => {
	assert.deepEqual([0, 7000, 724_900, 3_753_000].map(clock), ['0:00', '0:07', '12:04', '1:02:33']);
	assert.deepEqual(['cwd', 'c', '-'].map((keep) => list(extras(keep))), ['the chat, the captions and what people draw', 'the chat', '']);
});

test('shared loss recovery contract', () => {
	for (const run of cases.patience) {
		const patience = new Patience();
		for (const [missing, all, trip, at, want] of run)
			assert.equal(patience.next({ missing, all }, trip, at), want, JSON.stringify([missing, all, trip, at]));
	}
});

test('shared caption contract', () => {
	for (const [text, want] of cases.captions)
		assert.deepEqual(readWords(text) ?? null, want, text);
	const text = JSON.stringify({ text: '漢'.repeat(500) });
	assert.ok(Buffer.byteLength(text) > 3 * maxText(CHAT));
	assert.ok(validSize(WORDS, Buffer.byteLength(text)));
	assert.equal(readWords(text)?.text, '漢'.repeat(500));
	assert.equal(readWords(JSON.stringify({ text: 'a '.repeat(81) })), undefined);
	assert.equal(readWords('{"text":"\\uD800"}'), undefined);
});

test('shared text bounds', () => {
	for (const [topic, count, unit, want] of cases.textBounds) {
		const raw = unit.repeat(count);
		assert.equal(validText(topic, topic === WORDS ? JSON.stringify({ text: raw }) : raw), want, JSON.stringify([topic, count, unit]));
	}
	for (const topic of [CHAT, WORDS, 'sign', 'rec']) {
		const max = 3 * maxText(topic);
		assert.ok(validSize(topic, max));
		for (const bytes of [max + 1, 0, undefined, NaN, Infinity, 1.5, -1])
			assert.ok(!validSize(topic, bytes), String(bytes));
	}
	assert.ok(!validSize('unknown', 1));
});

function stream(parts: string[], size: number | undefined, encryptionType = 1, attributes?: Record<string, string>) {
	let read = 0, returned = false, signal: AbortSignal | undefined;
	const reader = {
		info: { encryptionType, size, attributes },
		withAbortSignal(value: AbortSignal) {
			signal = value;
			return this;
		},
		[Symbol.asyncIterator]() {
			return {
				async next() {
					if (signal?.aborted) throw signal.reason;
					const part = parts[read++];
					return part === undefined ? { done: true } : { done: false, value: part };
				},
				async return() {
					returned = true;
					return { done: true };
				}
			};
		}
	};
	return { reader: reader as unknown as TextStreamReader, read: () => read, returned: () => returned };
}

test('short reader rejects unknown, excess and unsealed sizes before consuming body', async () => {
	for (const source of [stream(['a'], undefined), stream(['a'], 0), stream(['a'], 1501), stream(['a'], 1, 0)]) {
		assert.equal(await readText(source.reader, CHAT), undefined);
		assert.equal(source.read(), 0);
		assert.ok(source.returned());
	}
});

test('short reader limits the actual body even if the claimed size is small', async () => {
	const source = stream(['a'.repeat(499), 'bb', 'more'], 1);
	assert.equal(await readText(source.reader, CHAT), undefined);
	assert.equal(source.read(), 2);
	assert.ok(source.returned(), 'cancel unread body');
	assert.equal(await readText(stream(['漢'.repeat(255), '漢'.repeat(245)], 1500).reader, CHAT), '漢'.repeat(500));
	const abort = new AbortController();
	abort.abort();
	assert.equal(await readText(stream(['a'], 1).reader, CHAT, abort.signal), undefined);
});

test('drawing receiver cancels a giant malformed chunk rather than counting it as one point', async () => {
	const source = stream(['x'.repeat(100001), '1,2'], undefined, 1, { on: 'ana', line: '7', tool: 'pen', color: '0' });
	let points = 0;
	await hear(source.reader, 'ben', () => (newPoints) => { points += newPoints.length; });
	assert.equal(source.read(), 1);
	assert.equal(points, 0);
	assert.ok(source.returned());
});

test('audio recovery ignores missing stats and measures the selected ICE pair', () => {
	const audio = { type: 'inbound-rtp', kind: 'audio', id: 'audio', transportId: 'transport', concealedSamples: 9000, silentConcealedSamples: 7000, totalSamplesReceived: 48000 };
	const stats = new Map<string, any>([
		['audio', audio],
		['transport', { selectedCandidatePairId: 'active' }],
		['active', { type: 'candidate-pair', nominated: true, currentRoundTripTime: 0.05 }],
		['old', { type: 'candidate-pair', nominated: true, currentRoundTripTime: 0.9 }]
	]);
	const report = stats as unknown as RTCStatsReport;
	assert.deepEqual(hearing(report), { id: 'audio', heard: { missing: 2000, all: 48000 }, trip: 50 });
	stats.set('audio', { ...audio, silentConcealedSamples: undefined });
	assert.equal(hearing(report), undefined);
});

test('counter resets and replaced RTP streams do not look like missing speech', () => {
	const patience = new Patience();
	assert.equal(patience.next({ missing: 300, all: 10000 }, 50, 1, 'old'), null);
	assert.equal(patience.next({ missing: 2000, all: 48000 }, 50, 4001, 'new'), null);
	assert.equal(patience.next({ missing: 3000, all: 48000 }, 50, 8001, 'new'), null);
	assert.equal(patience.next({ missing: 5000, all: 96000 }, 50, 12001, 'new'), 200);
	assert.equal(patience.next(undefined, 0, 16001), 200);
	assert.equal(patience.next(undefined, 0, 132001), null);
});
