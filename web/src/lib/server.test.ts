import assert from 'node:assert/strict';
import { test } from 'node:test';
import { crowd, readDoor } from './door.ts';
import { due, refusal, roomOf } from './entry.ts';
import { limiter, network } from './limit.ts';
import { find, fresh, keyIn, ROOM } from './link.ts';

test('a secret names one room, the same as in the app', () => {
	assert.match(roomOf('secret'), ROOM);
	assert.equal(roomOf('secret'), '2bb80d537b1da3e38bd3');
	assert.notEqual(roomOf('a'), roomOf('b'));
});

test('a locked call takes back its own people and nobody new', () => {
	const door = { locked: true, removed: ['mallory'], inside: ['maya', 'mallory'] };
	assert.equal(refusal(door, undefined, false)?.status, 423);
	assert.equal(refusal(door, 'maya', false), undefined);
	// A token asked for before the lock and never used.
	assert.equal(refusal(door, 'spare', false)?.status, 423);
	assert.equal(refusal(door, 'mallory', false)?.status, 403);
	assert.equal(refusal(door, undefined, true), undefined);
	assert.equal(refusal(readDoor(''), undefined, false), undefined);
});

test('a locked call is rid of whoever has no place in it, and opens when nobody can open it', () => {
	const door = { locked: true, removed: [] as string[], inside: ['maya', 'mallory'] };
	const who = (identity: string, host = '') => ({ identity, attributes: { host } });
	const here = [who('maya'), who('spare'), who('ana', 'yes')];
	assert.deepEqual(due(door, here, 0), { out: ['spare'], stuck: false });
	assert.equal(due(door, [who('maya')], 29_000).stuck, false, 'they may only load the page again');
	assert.equal(due(door, [who('maya')], 30_000).stuck, true);
	const removed = { ...door, removed: ['mallory'] };
	assert.deepEqual(due(removed, [who('maya'), who('mallory')], 60_000), { out: ['mallory'], stuck: false });
	assert.deepEqual(due({ ...removed, locked: false }, [who('mallory'), who('new')], 0).out, ['mallory']);
});

test('nonsense in the metadata is an open door', () => {
	assert.deepEqual(readDoor('{'), { locked: false, removed: [], inside: [] });
	assert.deepEqual(readDoor('{"locked":1,"removed":3}'), { locked: false, removed: [], inside: [] });
});

test('an IPv6 connection counts as one, whichever of its addresses it uses', () => {
	assert.equal(network('2001:db8:1:2:3:4:5:6'), '2001:db8:1:2');
	assert.equal(network('2001:db8::6'), '2001:db8:0:0');
	assert.equal(network('::1'), '0:0:0:0');
	assert.equal(network('::ffff:192.0.2.1'), '::ffff:192.0.2.1');
	assert.equal(network('192.0.2.1'), '192.0.2.1');
});

test('too many from one address, until they are old', () => {
	const limit = limiter(2, 1000);
	assert.deepEqual([limit('a', 1), limit('a', 2), limit('a', 3), limit('b', 3)], [false, false, true, false]);
	assert.equal(limit('a', 1500), false);
});

test('says who is there', () => {
	assert.equal(crowd({ here: 0, locked: false, full: false }), "nobody's here yet");
	assert.equal(crowd({ here: 1, locked: false, full: false }), '1 person is here');
	assert.equal(crowd({ here: 3, locked: false, full: false }), '3 people are here');
	assert.equal(crowd({ here: 3, locked: true, full: false }), 'this call is locked');
	assert.equal(crowd({ here: 3, locked: true, full: false }, true), '3 people are here');
	assert.equal(crowd({ here: 3, locked: false, full: true }, true), 'this call is full');
});

test('a call made in the browser is ours to the server', async () => {
	const { room, key, secret } = await fresh();
	assert.equal(roomOf(secret), room);
	assert.match(room, ROOM);
	assert.equal(keyIn(`#${key}`), key);
});

test('finds the call in what someone pasted', () => {
	const site = 'http://localhost:5173';
	const end = `/r/abcdefgh12#${'k'.repeat(22)}`;
	const at = (text: string) => find(text, site);
	assert.deepEqual(at(`join me: https://call.example.com${end} ok?`), { url: `https://call.example.com${end}` });
	assert.deepEqual(at(`aerogel://localhost:5173${end}`), { url: site + end });
	assert.deepEqual(at(`aerogel://call.example.com${end}`), { url: `https://call.example.com${end}` });
	assert.match((at('https://call.example.com/r/abcdefgh12') as { problem: string }).problem, /end of that link/);
	for (const text of ['', 'hello', 'https://example.com', 'javascript://x/r/abcdefgh12#k', 'https://a.com/r/NO#k'])
		assert.match((at(text) as { problem: string }).problem, /isn't a call link/);
});
