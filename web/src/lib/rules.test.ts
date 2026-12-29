import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { readFile } from 'node:fs/promises';
import { test } from 'node:test';
import { anew, load, spaceFile, spare } from './rules.ts';

test('a bad call says nothing about the next one', async () => {
	await load(await readFile(new URL('./rules.wasm', import.meta.url)));
	let [now, lost, all] = [0, 0, 0];
	const holds = (bad: boolean) => {
		now += 500;
		all += 1000;
		if (bad) lost += 600;
		return spare(now, [['sound', 'us', lost, all, 0, all / 40], ['picture', 'camera', 'us', 0, 0, 0, 0, 0]], true).some((ids) => ids.size);
	};
	for (let i = 0; i < 20; i++) holds(i > 5);
	assert.ok(holds(true));
	anew();
	assert.ok(!holds(false));
});

test('shared space file contract', async () => {
	await load(await readFile(new URL('./rules.wasm', import.meta.url)));
	const cases = JSON.parse(readFileSync(new URL('../../../contracts/call.json', import.meta.url), 'utf8'));
	for (const [text, want] of cases.spaceFile) assert.equal(spaceFile(text) || null, want, JSON.stringify(text));
});
