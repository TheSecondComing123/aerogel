import assert from 'node:assert/strict';
import { test } from 'node:test';
import { curve, read, write } from './draw.ts';
import { beside, people, withShare } from './layout.ts';
import { address, keyIn } from './link.ts';
import { pieces } from './math.ts';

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

// The same cases as in crates/app/src/math.rs.
test('finds formulas', () => {
	const [m, d] = [false, true].map((display) => (math: string) => ({ math, display }));
	const t = (text: string) => ({ text });
	assert.deepEqual(pieces('so $x^2$, right'), [t('so '), m('x^2'), t(', right')]);
	assert.deepEqual(pieces('$$\\int x$$'), [d('\\int x')]);
	assert.deepEqual(pieces('\\(a\\) \\[b\\]'), [m('a'), t(' '), d('b')]);
	assert.deepEqual(pieces('$$ $$ $$x$$'), [t('$$ $$ '), d('x')]);
	assert.deepEqual(pieces('$n$th'), [m('n'), t('th')]);
	assert.deepEqual(pieces('$\\text{\\$5}$'), [m('\\text{\\$5}')]);
	assert.deepEqual(pieces('é $é$ é'), [t('é '), m('é'), t(' é')]);
	const plain = ["it's $5 and $10", '$5-$10', '$5 (not $3)', '\\$x$', '$', '$$', '$$$$', '$ x $', '$x', '\\(x', '\\', 'é'];
	for (const text of plain) assert.deepEqual(pieces(text), [t(text)]);
});

test('only a whole address is a link', () => {
	assert.equal(address(' https://example.com/a?b '), 'https://example.com/a?b');
	assert.equal(address('see https://example.com'), undefined);
	assert.equal(address('https://example.com and'), undefined);
	assert.equal(address('javascript:alert(1)'), undefined);
});

test('a shared screen leaves a column for people, as in the app', () => {
	assert.deepEqual(withShare(2, 960, 520, 1), [
		{ x: 0, y: 0, w: 767, h: 520 },
		{ x: 768, y: 151.5, w: 192, h: 108 },
		{ x: 768, y: 260.5, w: 192, h: 108 }
	]);
	assert.equal(new Set(withShare(3, 390, 700, 1).slice(1).map((b) => b.y)).size, 1);
});

test('people beside a screen stay readable, as in the app', () => {
	assert.equal(beside(960, 520, 1), 9);
	assert.equal(beside(600, 364, 1), 6);
	assert.equal(beside(390, 600, 1), 4);
	assert.equal(beside(0, 0, 1), 1);
});

test('a tall phone stacks people', () => {
	assert.equal(new Set(people(2, 390, 700, 1).map((b) => b.x)).size, 1);
});

test('a link without its whole key has none', () => {
	assert.equal(keyIn('#' + 'a'.repeat(22)), 'a'.repeat(22));
	assert.equal(keyIn('#abc'), undefined);
	assert.equal(keyIn(''), undefined);
});

// The same cases as in crates/call/src/draw.rs.
test('reads the strokes it writes', () => {
	assert.equal(write([[0, 1], [0.25, 2]]), '0,10000 2500,10000 ');
	assert.deepEqual(read('0,10000 2500,99999 '), [[0, 1], [0.25, 1]]);
	assert.deepEqual(read('1 a,2 -1,5 ,  7,NaN'), []);
	assert.equal(curve([[0, 1]]), 'M0,1L0,1');
});
