import assert from 'node:assert/strict';
import { test } from 'node:test';
import { crowd, readDoor, waits } from './door.ts';
import { due, hosts, refusal, roomOf } from './entry.ts';
import { limiter, network } from './limit.ts';
import { find, fresh, keyIn, ROOM } from './link.ts';
import { answer, hear, knock, turnOf, waiting } from './queue.ts';

test('a secret names one room, the same as in the app', () => {
	assert.match(roomOf('secret'), ROOM);
	assert.equal(roomOf('secret'), '2bb80d537b1da3e38bd3');
	assert.notEqual(roomOf('a'), roomOf('b'));
});

test('a locked call takes back its own people and nobody new', () => {
	const door = { ...readDoor(), locked: true, removed: ['mallory'], inside: ['maya', 'mallory'] };
	assert.equal(refusal('call', door, undefined, false)?.status, 423);
	assert.equal(refusal('call', door, 'maya', false), undefined);
	// A token asked for before the lock and never used.
	assert.equal(refusal('call', door, 'spare', false)?.status, 423);
	assert.equal(refusal('call', door, 'mallory', false)?.status, 403);
	assert.equal(refusal('call', door, undefined, true), undefined);
	assert.equal(refusal('call', readDoor(''), undefined, false), undefined);
});

test('a locked call is rid of whoever has no place in it, and opens when nobody can open it', () => {
	const door = { ...readDoor(), locked: true, inside: ['maya', 'mallory'] };
	const who = (identity: string, host = '') => ({ identity, attributes: { host } });
	const here = [who('maya'), who('spare'), who('ana', 'yes')];
	assert.deepEqual(due('call', door, here, 0), { out: ['spare'], stuck: false });
	assert.equal(due('call', door, [who('maya')], 29_000).stuck, false, 'they may only load the page again');
	assert.equal(due('call', door, [who('maya')], 30_000).stuck, true);
	const removed = { ...door, removed: ['mallory'] };
	assert.deepEqual(due('call', removed, [who('maya'), who('mallory')], 60_000), { out: ['mallory'], stuck: false });
	assert.deepEqual(due('call', { ...removed, locked: false }, [who('mallory'), who('new')], 0).out, ['mallory']);
});

test('a room named w waits, unless the host says otherwise', () => {
	const door = readDoor();
	assert.equal(waits('wabc', door), true);
	assert.equal(waits('abc', door), false);
	assert.equal(waits('wabc', { ...door, waits: false }), false);
	assert.equal(waits('abc', { ...door, waits: true }), true);
	assert.match(`w${roomOf('secret')}`, ROOM);
});

test('a secret hosts both its rooms and no other', () => {
	const room = roomOf('secret');
	assert.deepEqual([room, `w${room}`, `ww${room}`, roomOf('other')].map((room) => hosts('secret', room)), [true, true, false, false]);
	assert.equal(hosts(undefined, room), false);
});

test('only those let in come back without asking', () => {
	const door = { ...readDoor(), admitted: ['maya'] };
	assert.equal(refusal('wcall', door, undefined, false)?.status, 202);
	assert.equal(refusal('wcall', door, 'spare', false)?.status, 202);
	assert.equal(refusal('wcall', door, 'maya', false), undefined);
	assert.equal(refusal('wcall', door, undefined, true), undefined);
	assert.equal(refusal('wcall', { ...door, locked: true }, undefined, false)?.status, 423);
	assert.equal(refusal('wcall', { ...door, removed: ['maya'] }, 'maya', false)?.status, 403);
});

test('people wait in turn until they hear, and are forgotten once they left', async () => {
	const now = Date.now();
	const maya = knock('q', 'Maya', 'home', now)!;
	const theo = knock('q', 'Theo', 'home', now)!;
	const [first, second] = waiting('q', now);
	assert.deepEqual([first.name, second.name], ['Maya', 'Theo']);
	assert.ok(![maya, theo].some((ticket) => ticket === first.id), 'what the host sees lets nobody in');
	assert.deepEqual(await hear('q', maya, 1), { id: first.id, answer: undefined });
	const turn = turnOf('q');
	const heard = hear('q', maya, 5000);
	answer('q', first.id, 'in');
	assert.deepEqual(await heard, { id: first.id, answer: 'in' });
	assert.notEqual(turnOf('q'), turn);
	assert.deepEqual(waiting('q').map(({ name }) => name), ['Theo']);
	assert.equal(await hear('q', 'nonsense', 1), undefined);
	// Hangs on no longer than their line.
	assert.ok(await hear('cut', knock('cut', 'Cy', 'home')!, 60_000, AbortSignal.timeout(1)));
	assert.deepEqual(waiting('q', now + 60_000), []);
	for (let i = 0; i < 11; i++) assert.ok(knock('full', 'x', 'school'));
	const pupils = waiting('full');
	assert.equal(knock('full', 'x', 'school'), undefined, 'one address keeps nobody else out');
	for (let i = 0; i < 9; i++) assert.ok(knock('full', 'y', `home ${i}`));
	assert.equal(knock('full', 'y', 'late'), undefined);
	assert.deepEqual(waiting('full').slice(0, 11), pupils, 'and nobody who waits loses their place');
});

test('nonsense in the metadata is an open door', () => {
	const open = { locked: false, removed: [], inside: [], admitted: [], knocks: 0 };
	assert.deepEqual(readDoor('{'), open);
	assert.deepEqual(readDoor('{"locked":1,"removed":3,"waits":"no","admitted":{},"knocks":"x"}'), open);
});

test('an IPv6 connection counts as one, whichever of its addresses it uses', () => {
	assert.equal(network('2001:db8:1:2:3:4:5:6'), '2001:db8:1:2');
	assert.equal(network('2001:db8::6'), '2001:db8:0:0');
	assert.equal(network('::1'), '0:0:0:0');
	assert.equal(network('::ffff:192.0.2.1'), '192.0.2.1');
	assert.equal(network('::FFFF:c000:201'), '192.0.2.1');
	assert.equal(network('2001:0DB8:0001:0002:3:4:5:6'), '2001:db8:1:2');
	assert.equal(network('192.0.2.1'), '192.0.2.1');
});

test('too many from one address, until they are old', () => {
	const limit = limiter(2, 1000);
	assert.deepEqual([limit('a', 1), limit('a', 2), limit('a', 3), limit('b', 3)], [false, false, true, false]);
	assert.equal(limit('a', 1500), false);
});

test('says who is there', () => {
	assert.equal(crowd({ here: 0, full: false }), "nobody's here yet");
	assert.equal(crowd({ here: 1, full: false }), '1 person is here');
	assert.equal(crowd({ here: 3, full: false }), '3 people are here');
	assert.equal(crowd({ here: 3, full: true }), 'this call is full');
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
	const link = `https://call.example.com${end}`;
	for (const text of [`aerogel\n${link}\nat 5`, `加入${link}`, `<${link}>`, `(${link}).`, `${link}。`, link.replace('https', 'HTTPS')]) assert.deepEqual(at(text), { url: link }, text);
	assert.match((at(`${link}&x=1`) as { problem: string }).problem, /end of that link/);
	assert.match((at(`x${link}`) as { problem: string }).problem, /isn't a call link/);
	assert.deepEqual(at(`aerogel://localhost:5173${end}`), { url: site + end });
	assert.deepEqual(at(`aerogel://call.example.com${end}`), { url: `https://call.example.com${end}` });
	assert.match((at('https://call.example.com/r/abcdefgh12') as { problem: string }).problem, /end of that link/);
	for (const text of ['', 'hello', 'https://example.com', 'javascript://x/r/abcdefgh12#k', 'https://a.com/r/NO#k'])
		assert.match((at(text) as { problem: string }).problem, /isn't a call link/);
});
