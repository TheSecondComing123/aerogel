/** Compares what went in on one side with what came out on the other. `node judge.mjs` checks itself. */
const RATE = 8000;
export const median = (all) => { const s = all.filter(Number.isFinite).sort((a, b) => a - b); return s.length ? (s[(s.length - 1) >> 1] + s[s.length >> 1]) / 2 : NaN; };

/** Each fourth of the samples is enough to find where we are. */
const thin = (x) => Float32Array.from({ length: x.length >> 2 }, (_, i) => (x[4 * i] + x[4 * i + 1] + x[4 * i + 2] + x[4 * i + 3]) / 4);
function alike(a, i, b, j, n) {
	let ab = 0, aa = 0, bb = 0;
	for (let k = 0; k < n; k++) { const x = a[i + k], y = b[j + k]; ab += x * y; aa += x * x; bb += y * y; }
	return aa && bb ? ab / Math.sqrt(aa * bb) : 0;
}

/**
 * Speech in tenths of a second, as `[time it was said, how late, whether it came through]`.
 * What a call makes up for a gap doesn't look like what was said, so it counts as missing.
 */
export function voice(said, heard, from, to) {
	const [a, b] = [said.pcm, heard.pcm], [a4, b4] = [thin(a), thin(b)];
	const head = said.at - heard.at;
	const out = [], STEP = RATE / 10, SPAN = 2 * RATE;
	const loud = a.reduce((most, x) => Math.max(most, Math.abs(x)), 0) * 0.05;
	let lag;
	// Some time before, to know how late it was when it started.
	for (let t = from - 5000; t + 2000 <= to; t += 1000) {
		const i = Math.round(((t - said.at) * RATE) / 1000);
		if (i < 0 || i + SPAN > a.length) continue;
		// How late this is, from 0 to 3 seconds. Unsure, it stays as it was.
		let best = 0.35, found;
		for (let late = 0; late < 3 * RATE; late += 8) {
			const j = i + Math.round((head * RATE) / 1000) + late;
			if (j < 0 || j + SPAN > b.length) continue;
			const now = alike(a4, i >> 2, b4, j >> 2, SPAN >> 2);
			if (now > best) [best, found] = [now, late];
		}
		lag = found ?? lag;
		for (let k = i; k < i + RATE; k += STEP) {
			let sum = 0;
			for (let n = k; n < k + STEP; n++) sum += Math.abs(a[n]);
			if (t < from || sum / STEP < loud) continue;
			let hit = 0, at = 0;
			// It is played a little faster or slower to catch up.
			if (lag !== undefined) for (let late = Math.max(0, lag - RATE / 5); late <= lag + RATE / 5; late += 1) {
				const j = k + Math.round((head * RATE) / 1000) + late;
				if (j < 0 || j + STEP > b.length) continue;
				const now = alike(a, k, b, j, STEP);
				if (now > hit) [hit, at] = [now, late];
			}
			out.push([said.at + (k * 1000) / RATE, (at * 1000) / RATE, hit > 0.6]);
		}
	}
	return out;
}

/** How alike two gray pictures are, 1 is the same (SSIM, in squares of 8). The rows with the number don't count. */
export function sharp(a, b, width = 640, height = 360, rows = 32) {
	let sum = 0, n = 0;
	for (let y = rows; y + 8 <= height - rows; y += 8) for (let x = 0; x + 8 <= width; x += 8) {
		let sa = 0, sb = 0, saa = 0, sbb = 0, sab = 0;
		for (let j = 0; j < 8; j++) for (let i = 0; i < 8; i++) { const p = a[(y + j) * width + x + i], q = b[(y + j) * width + x + i]; sa += p; sb += q; saa += p * p; sbb += q * q; sab += p * q; }
		const [ma, mb] = [sa / 64, sb / 64], va = saa / 64 - ma * ma, vb = sbb / 64 - mb * mb, cov = sab / 64 - ma * mb;
		sum += ((2 * ma * mb + 6.5) * (2 * cov + 58.5)) / ((ma * ma + mb * mb + 6.5) * (va + vb + 58.5));
		n++;
	}
	return sum / n;
}

/** Everything about one direction between two times. `frames` has the pictures of the clip. */
export function judge(from, into, start, end, frames) {
	const said = voice(from.mic, into.heard, start, end);
	const gone = said.filter(([, , ok]) => !ok).length;
	// Clean once five seconds have at most one tenth missing in each twenty.
	let clean = NaN;
	for (let t = start; t + 5000 <= end; t += 500) {
		const part = said.filter(([at]) => at >= t && at < t + 5000);
		if (part.length && part.filter(([, , ok]) => !ok).length <= part.length / 20) { clean = (t - start) / 1000; break; }
	}
	const shown = into.shown.filter(([at]) => at >= start && at < end);
	const fresh = shown.filter(([, n], i) => !i || n !== shown[i - 1][1]);
	let freeze = 0, before = start;
	for (const [at] of [...fresh, [end]]) { freeze = Math.max(freeze, at - before); before = at; }
	const late = fresh.map(([at, n]) => { const was = from.sent.findLast(([t, m]) => m === n && t <= at); return was ? at - was[0] : NaN; });
	const stills = into.stills.filter(([at]) => at >= start && at < end).map(([, n, gray]) => sharp(frames(n), gray));
	const s = (end - start) / 1000;
	return { missing: said.length ? (100 * gone) / said.length : NaN, clean, voiceLate: median(said.filter(([, , ok]) => ok).map(([, ms]) => ms)), fps: fresh.length / s, freeze: freeze / 1000, pictureLate: median(late), sharp: median(stills), width: median(shown.map(([, , width]) => width)) };
}

if (process.argv[1] === new URL(import.meta.url).pathname) {
	const { default: assert } = await import('node:assert/strict');
	// Something like speech: noise that comes and goes, with hills between.
	let last = 0, seed = 7;
	const random = () => ((seed = (seed * 16807) % 2147483647) / 2147483647) * 2 - 1;
	const pcm = Float32Array.from({ length: 20 * RATE }, (_, i) => (last = 0.8 * last + random()) * (Math.sin(i / 1500) > -0.5 ? 3000 : 0));
	const late = new Float32Array(pcm.length + RATE);
	for (let i = 0; i < pcm.length; i++) late[i + 0.24 * RATE] = 0.4 * pcm[i];
	const [said, heard] = [{ at: 1000, pcm }, { at: 1000, pcm: late }];
	let got = voice(said, heard, 1000, 20000);
	assert.equal(got.filter(([, , ok]) => !ok).length, 0);
	assert.ok(Math.abs(median(got.map(([, ms]) => ms)) - 240) < 1);
	// A second is lost, and one is made up.
	for (let i = 5 * RATE; i < 6 * RATE; i++) late[i] = 0;
	for (let i = 9 * RATE; i < 10 * RATE; i++) late[i] = 1500 * random();
	got = voice(said, heard, 1000, 20000);
	const share = got.filter(([, , ok]) => !ok).length / got.length;
	assert.ok(share > 0.08 && share < 0.16, `${share} missing`);
	const picture = Uint8Array.from({ length: 640 * 360 }, () => 128 + 100 * random());
	assert.ok(sharp(picture, picture) > 0.999);
	assert.ok(sharp(picture, picture.map((p, i) => (p + picture[i ^ 1]) / 2)) < 0.8);
	console.log('ok');
}
