/** Summarize the two matched, benchmark-only experimental branches without hiding failed gates. */
import assert from 'node:assert/strict';
import { readdir, readFile, writeFile } from 'node:fs/promises';
import { join } from 'node:path';

const root = process.argv[2];
assert(root, 'pass the matched experiment output directory');
const expected = (process.env.SHARE_CASES ?? 'scroll:450:60:1 coherent:500:60:0').split(/\s+/).filter(Boolean).flatMap(spec => {
	const tag = spec.replaceAll(':', '-');
	return [`control-${tag}`, `shaped-${tag}`];
});
const profiles = ['baseline', 'progressive'] as const;
let comparable = true;
const results: Record<string, unknown> = {};
const netemModes: string[] = [];
const cleanupStates: string[] = [];
for (const profile of profiles) {
	const dir = join(root, profile), files = await readdir(dir).catch(() => [] as string[]);
	netemModes.push(await readFile(join(dir, 'netem-mode.txt'), 'utf8').then(value => value.trim()).catch(() => 'missing'));
	cleanupStates.push(await readFile(join(dir, 'cleanup-status.txt'), 'utf8').then(value => value.trim()).catch(() => 'missing'));
	const cases = [];
	for (const tag of expected) {
		const file = `${tag}.jsonl`;
		if (!files.includes(file)) { comparable = false; cases.push({ tag, missing: true }); continue; }
		const rows = (await readFile(join(dir, file), 'utf8')).trim().split('\n').flatMap(line => {
			try { return [JSON.parse(line)]; } catch { return []; }
		});
		const startup = rows.filter(row => row.startup === true).map(({ last, ...first }) => first);
		let status: number | null = null;
		try { status = Number((await readFile(join(dir, `${tag}.exit`), 'utf8')).trim()); } catch { /* missing run status */ }
		const mode = rows.find(row => row.mode === 'livekit');
		const encodings = rows.find(row => row.negotiatedEncodings);
		const failures = rows.filter(row => row.encodingFailure || row.joinFailedAt || row.shapedInconclusive || row.firstPictureFailed || row.phase === 'shaped-inconclusive');
		// A genuine timeout is comparable. Missing peers, wrong variant/config, or missing records is not.
		const setup = !!mode && mode.profile === profile && startup.length === 2 && !!encodings && !rows.some(row => row.encodingFailure) && status !== null && Number.isInteger(status);
		comparable &&= setup;
		cases.push({ tag, setup, exit: status, mode, startup, encodings,
			gates: rows.filter(row => row.preflight === 'overlapping-presented-resolution').map(({ intervals, ...gate }) => gate),
			rates: rows.filter(row => ['rtp-observed', 'concurrent-rtp-and-resolution'].includes(row.preflight)), failures });
	}
	results[profile] = cases;
}
comparable &&= netemModes[0] !== 'missing' && netemModes[0] === netemModes[1];
comparable &&= cleanupStates.every(state => state === 'passed');
const summary = { comparable, netemModes, cleanupStates, results };
await writeFile(join(root, 'comparison.json'), JSON.stringify(summary, null, 2));
console.log(JSON.stringify(summary));
if (!comparable) process.exitCode = 1;
