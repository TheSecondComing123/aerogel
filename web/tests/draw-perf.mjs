// Run with node tests/draw-perf.mjs. Measures path creation only, not browser rendering.
import assert from 'node:assert/strict';
import { shape, shapeCache } from '../src/lib/draw.ts';

const look = { tool: 'pen', color: 0, thick: false, keep: true };
const points = (seed, count) => Array.from({ length: count }, (_, i) => [
	((i * 13 + seed * 31) % 10001) / 10000,
	((i * 71 + seed * 47) % 10001) / 10000
]);

function measure(strokes, perStroke, activePoints) {
	const fixed = Array.from({ length: strokes }, (_, i) => points(i, perStroke));
	const active = points(99, activePoints);
	const cached = shapeCache();
	for (const line of fixed) cached(look, line, 1080, 720);
	const samples = { before: [], after: [] };
	for (let i = 0; i < 14; i++) {
		const lines = [...fixed, [...active, [i / 100, 0.3]]];
		const run = (key, draw) => {
			const start = performance.now();
			const result = lines.map((line) => draw(look, line, 1080, 720));
			if (i >= 2) samples[key].push(performance.now() - start);
			return result;
		};
		let before, after;
		if (i % 2) { after = run('after', cached); before = run('before', shape); }
		else { before = run('before', shape); after = run('after', cached); }
		assert.deepEqual(after, before);
	}
	const median = (values) => values.sort((a, b) => a - b)[Math.floor(values.length / 2)];
	return { strokes, perStroke, activePoints: activePoints + 1,
		medianMs: { before: median(samples.before), after: median(samples.after) } };
}
console.log(JSON.stringify({ node: process.version, samples: 12, warmup: 2,
	results: [measure(12, 250, 100), measure(20, 1000, 250), measure(30, 5000, 500)] }, null, 2));
