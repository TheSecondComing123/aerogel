import assert from 'node:assert/strict';
import { test } from 'node:test';
import { readDoor } from './door.ts';
import { refusal, roomOf } from './entry.ts';
import { limiter } from './limit.ts';
import { ROOM } from './link.ts';

test('a secret names one room, the same as in the app', () => {
	assert.match(roomOf('secret'), ROOM);
	assert.equal(roomOf('secret'), '2bb80d537b1da3e38bd3');
	assert.notEqual(roomOf('a'), roomOf('b'));
});

test('a locked call takes back its own people and nobody new', () => {
	const door = { locked: true, removed: ['mallory'] };
	assert.equal(refusal(door, undefined, false)?.status, 423);
	assert.equal(refusal(door, 'maya', false), undefined);
	assert.equal(refusal(door, 'mallory', false)?.status, 403);
	assert.equal(refusal(door, undefined, true), undefined);
	assert.equal(refusal(readDoor(''), undefined, false), undefined);
});

test('nonsense in the metadata is an open door', () => {
	assert.deepEqual(readDoor('{'), { locked: false, removed: [] });
	assert.deepEqual(readDoor('{"locked":1,"removed":3}'), { locked: false, removed: [] });
});

test('too many from one address, until they are old', () => {
	const limit = limiter(2, 1000);
	assert.deepEqual([limit('a', 1), limit('a', 2), limit('a', 3), limit('b', 3)], [false, false, true, false]);
	assert.equal(limit('a', 1500), false);
});
