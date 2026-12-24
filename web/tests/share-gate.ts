/** A negotiated RID is not evidence of delivery. A run needs decoded and visibly
 * presented frames at the requested dimensions in the same real time intervals. */
export type Picture = {
	picture?: number[];
	stats: Record<string, unknown>[];
	presentation?: { generation: number; at: number; counts: Record<string, number>; mediaTime: number };
} | null;
export type Pair = [Picture, Picture];
export type Dimensions = [number, number];
export type Window = { start: number; end: number; decoded: number; presented: number };
const MIN_OVERLAP_MS = 750;
const MAX_INTERVAL_MS = 2500;
const MIN_FRAMES = 3;
export const HIGH: Dimensions = [2560, 1440];
export const LOW: Dimensions = [1280, 720];
export const BASE: Dimensions = [640, 360];

function sameSize(size: number[] | undefined, [w, h]: Dimensions) {
	return size?.[0] === w && size[1] === h;
}

function advancement(a: Picture, b: Picture, size: Dimensions, codec: string): Window | undefined {
	if (!a || !b || !sameSize(a.picture, size) || !sameSize(b.picture, size)) return;
	const ap = a.presentation, bp = b.presentation;
	if (!ap || !bp || ap.generation !== bp.generation || !(bp.mediaTime > ap.mediaTime)) return;
	const delta = bp.at - ap.at;
	if (!(delta >= MIN_OVERLAP_MS && delta <= MAX_INTERVAL_MS)) return;
	const key = size.join('x');
	const presented = (bp.counts[key] ?? 0) - (ap.counts[key] ?? 0);
	if (!(presented >= MIN_FRAMES)) return;
	// A layer change between samples is not stable delivery at the intended size.
	for (const k of new Set([...Object.keys(ap.counts), ...Object.keys(bp.counts)])) {
		const n = (bp.counts[k] ?? 0) - (ap.counts[k] ?? 0);
		if (!Number.isFinite(n) || n < 0 || (k !== key && n !== 0)) return;
	}
	const after = b.stats.find(s => s.type === 'inbound-rtp' && String(s.codec).toLowerCase() === codec.toLowerCase() && s.frameWidth === size[0] && s.frameHeight === size[1]);
	const before = a.stats.find(s => s.id === after?.id && s.type === 'inbound-rtp' && String(s.codec).toLowerCase() === codec.toLowerCase());
	if (!before || !after || before.frameWidth !== size[0] || before.frameHeight !== size[1]) return;
	const decoded = Number(after.framesDecoded) - Number(before.framesDecoded);
	const start = Math.max(Number(before.timestamp), ap.at), end = Math.min(Number(after.timestamp), bp.at);
	if (!(decoded >= MIN_FRAMES && Number.isFinite(decoded) && end - start >= MIN_OVERLAP_MS)) return;
	return { start, end, decoded, presented };
}

export function concurrentRuns(pairs: Pair[], expected: [Dimensions, Dimensions], codec = 'video/H264') {
	const intervals: { from: number; to: number; overlapMs: number; fast?: Window; slow?: Window; pass: boolean }[] = [];
	const runs: { from: number; to: number; intervals: number }[] = [];
	let running: { from: number; to: number; intervals: number } | undefined;
	for (let i = 1; i < pairs.length; i++) {
		const fast = advancement(pairs[i - 1][0], pairs[i][0], expected[0], codec);
		const slow = advancement(pairs[i - 1][1], pairs[i][1], expected[1], codec);
		const overlapMs = fast && slow ? Math.max(0, Math.min(fast.end, slow.end) - Math.max(fast.start, slow.start)) : 0;
		const pass = overlapMs >= MIN_OVERLAP_MS;
		intervals.push({ from: i - 1, to: i, overlapMs, fast, slow, pass });
		if (pass) {
			if (running) { running.to = i; running.intervals++; }
			else { running = { from: i - 1, to: i, intervals: 1 }; runs.push(running); }
		} else running = undefined;
	}
	return { intervals, runs, longest: Math.max(0, ...runs.map(run => run.intervals)) };
}
