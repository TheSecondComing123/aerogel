import assert from 'node:assert/strict';
import { test } from 'node:test';
import { concurrentRuns, HIGH, LOW, BASE, type Dimensions, type Picture, type Pair } from './share-gate.ts';

function frame(size: Dimensions, sec: number, config: { id?: string; generation?: number; frames?: number; presented?: number; at?: number; mediaTime?: number; mixed?: number } = {}): Picture {
	const at = config.at ?? 10_000 + sec * 1000;
	return {
		picture: [...size],
		stats: [{ id: config.id ?? 'ssrc', type: 'inbound-rtp', codec: 'video/H264', timestamp: at - 5,
			frameWidth: size[0], frameHeight: size[1], framesDecoded: config.frames ?? sec * 10 }],
		presentation: { generation: config.generation ?? 1, at, mediaTime: config.mediaTime ?? sec,
			counts: { [size.join('x')]: config.presented ?? sec * 10, ...(config.mixed === undefined ? {} : { '640x360': config.mixed }) } }
	};
}
const clean = (n = 4): Pair[] => Array.from({ length: n }, (_, i) => [frame(HIGH, i), frame(LOW, i)]);
const expected = [HIGH, LOW] as [Dimensions, Dimensions];
const length = (pairs: Pair[]) => concurrentRuns(pairs, expected).longest;

test('counts three consecutive real, overlapping 1440p/720p intervals', () => {
	const result = concurrentRuns(clean(), expected);
	assert.equal(result.longest, 3);
	assert.deepEqual(result.runs, [{ from: 0, to: 3, intervals: 3 }]);
	assert(result.intervals.every(i => i.overlapMs === 995 && i.fast?.decoded === 10 && i.slow?.presented === 10));
});

test('wrong layer or frozen picture cannot qualify', () => {
	const wrong = clean(); wrong[1][1] = frame(HIGH, 1);
	assert.equal(length(wrong), 1);
	const stale = clean(); stale[1][1] = frame(LOW, 1, { frames: 0 });
	assert.equal(length(stale), 2);
	const unrendered = clean(); unrendered[1][1] = frame(LOW, 1, { presented: 0 });
	assert.equal(length(unrendered), 2);
	const clock = clean(); clock[1][1] = frame(LOW, 1, { mediaTime: 0 });
	assert.equal(length(clock), 2);
});

test('does not accept different time windows or forged stale stats', () => {
	const disjoint = clean().map(([a, _], i) => [a, frame(LOW, i, { at: 10_900 + i * 1000 })] as Pair);
	assert.equal(length(disjoint), 0);
	const missing = clean(); missing[1][1] = null;
	assert.equal(length(missing), 1);
	const old = clean(); old[1][1]!.stats[0].timestamp = 10000;
	assert(length(old) < 3);
});

test('counter resets, replacement tracks and mixed sizes break the streak', () => {
	const reset = clean(); reset[1][1] = frame(LOW, 1, { id: 'other' });
	assert.equal(length(reset), 1);
	const replaced = clean(); replaced[1][1] = frame(LOW, 1, { generation: 2 });
	assert.equal(length(replaced), 1);
	const mixed = clean(); mixed[1][1] = frame(LOW, 1, { mixed: 1 });
	assert.equal(length(mixed), 1);
	const decreasing = clean(); decreasing[2][1] = frame(LOW, 2, { presented: 1 });
	assert.equal(length(decreasing), 1);
});

test('unshaped/recovery expects both full-size layers', () => {
	const bothHigh: Pair[] = Array.from({ length: 4 }, (_, i) => [frame(HIGH, i), frame(HIGH, i)]);
	assert.equal(concurrentRuns(bothHigh, [HIGH, HIGH]).longest, 3);
	assert.equal(length(bothHigh), 0);
});

// Progressive does not silently accept mid-size delivery as sufficient at its severe cap.
test('progressive requires simultaneous exact 360p/1440p delivery', () => {
	const pairs: Pair[] = Array.from({ length: 4 }, (_, i) => [frame(HIGH, i), frame(BASE, i)]);
	assert.equal(concurrentRuns(pairs, [HIGH, BASE]).longest, 3);
	assert.equal(concurrentRuns(clean(), [HIGH, BASE]).longest, 0);
});

// Browser-only diagnostic alternatives must pass the same actual decode/presentation gate.
test('alternate codec must match explicitly; ordinary calls still require H.264', () => {
	const pairs: Pair[] = Array.from({ length: 4 }, (_, i) => [frame(HIGH, i), frame(HIGH, i)]);
	for (const pair of pairs) for (const picture of pair) picture!.stats[0].codec = 'video/VP9';
	assert.equal(concurrentRuns(pairs, [HIGH, HIGH], 'video/vp9').longest, 3);
	assert.equal(concurrentRuns(pairs, [HIGH, HIGH]).longest, 0);
});
