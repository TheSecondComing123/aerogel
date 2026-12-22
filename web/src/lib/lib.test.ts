import assert from 'node:assert/strict';
import { test } from 'node:test';
import { people } from './layout.ts';
import { keyIn } from './link.ts';

test('one other person fills the stage with us in the corner', () => {
	assert.deepEqual(people(1, 960, 520, 1), [
		{ x: 0, y: 0, w: 960, h: 520 },
		{ x: 788, y: 418, w: 160, h: 90 }
	]);
});

test('five tiles sit three over two, the short row centered', () => {
	const boxes = people(4, 1002, 501, 1);
	assert.equal(new Set(boxes.map((b) => b.y)).size, 2);
	assert.equal(boxes[3].x, 1002 - boxes[4].x - boxes[4].w);
});

test('a tall phone stacks people', () => {
	assert.equal(new Set(people(2, 390, 700, 1).map((b) => b.x)).size, 1);
});

test('a link without its whole key has none', () => {
	assert.equal(keyIn('#' + 'a'.repeat(22)), 'a'.repeat(22));
	assert.equal(keyIn('#abc'), undefined);
	assert.equal(keyIn(''), undefined);
});
