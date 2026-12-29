import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import type { When } from './calendar.ts';
import { secretOf } from './link.ts';
import { load, spaceFile } from './rules.ts';
import { change, file, LARGEST, linkOf, make, read, remove, renew, roomOf, spaces, take } from './space.ts';

const kept = new Map<string, string>();
Object.defineProperty(globalThis, 'localStorage', {
	value: { getItem: (name: string) => kept.get(name) ?? null, setItem: (name: string, value: string) => void kept.set(name, value) }
});
const rules = load(readFileSync(new URL('./rules.wasm', import.meta.url)));
const HOST = 'call.example.com';

test('a space is kept, found again as its host, renamed, given another link and forgotten', async () => {
	kept.clear();
	const space = await make('chess club', HOST);
	assert.deepEqual(spaces(), [space]);
	assert.equal(secretOf(space.room), space.secret);
	assert.equal(secretOf(`w${space.room}`), undefined, 'nobody waits there');
	assert.equal(linkOf(space, `https://${HOST}`), `https://${HOST}/r/${space.room}#${space.key}`);
	assert.ok(!linkOf(space, `https://${HOST}`).includes(space.secret));
	assert.equal(change(space.id, { name: 'chess' })[0].name, 'chess');
	const [waits] = await renew(space.id, true);
	assert.ok(waits.id === space.id && waits.name === 'chess' && waits.secret !== space.secret && waits.key !== space.key);
	assert.equal(roomOf(waits), `w${waits.room}`);
	assert.equal(secretOf(roomOf(waits)), waits.secret);
	assert.equal(secretOf(space.room), undefined, 'the old link is nobody\'s');
	assert.deepEqual(remove(space.id), []);
	kept.set('spaces', '[{"id":"x"},7,{"id":"a","name":"n","host":"h","secret":"s","room":"../../etc","key":"k"}]');
	assert.deepEqual(spaces(), []);
	kept.set('spaces', 'not json');
	assert.deepEqual(spaces(), []);
});

test('a saved space opens as the same space, and only where it lives', async () => {
	await rules;
	kept.clear();
	const when: When = { day: 20_800, minute: 960, lasts: 45, repeat: 'weekly', until: 20_863, zone: 'America/New_York' };
	const [space] = change((await make('Ana\'s "good" lessons', HOST)).id, { waits: true, when });
	const text = file(space);
	assert.equal(spaceFile(text), text, 'as the rules write it');
	assert.ok(text.length < LARGEST);
	kept.clear();
	const opened = await read(text, HOST);
	assert.ok('space' in opened);
	assert.deepEqual(opened.space, space);
	take(opened.space);
	assert.equal(secretOf(roomOf(space)), space.secret, 'whoever opens it is its host');
	// A copy from before its link was replaced comes over ours, and what went to a calendar still counts.
	change(space.id, { sent: 3, name: 'renamed' });
	assert.deepEqual(take(opened.space), [{ ...space, sent: 3 }]);
	const plain = file({ ...space, waits: false, when: undefined });
	assert.deepEqual(await read(plain, HOST), { space: { ...space, waits: false, when: undefined } });
	assert.deepEqual(await read(text, 'other.example.com'), { problem: `that space is on ${HOST}. open it there.` });
	for (const bad of ['', '{}', text.replace('aerogel space 1', 'aerogel space 9'), text + ' '.repeat(LARGEST), text.replace(/secret \w+/, 'secret short')])
		assert.deepEqual(await read(bad, HOST), { problem: "that isn't a saved space, or it is damaged." });
});
