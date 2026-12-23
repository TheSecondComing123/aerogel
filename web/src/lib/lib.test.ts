import assert from 'node:assert/strict';
import { test } from 'node:test';
import { describe, type Look, read, shape, understand, write } from './draw.ts';
import { scene } from './land/film.ts';
import { beside, forward, people, withShare } from './layout.ts';
import { address, keyIn } from './link.ts';
import { pieces } from './math.ts';
import { ago, names } from './recent.ts';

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

test('whoever talks gets a place, and nobody else moves', () => {
	const heard = new Map([['a', 3], ['c', 2], ['e', 4]]);
	assert.deepEqual(forward(['a', 'b', 'c', 'd', 'e'], ['a', 'e'], heard, 3), ['a', 'e', 'c', 'd', 'b']);
	assert.deepEqual(forward(['a', 'b'], ['b'], heard, 3), ['a', 'b']);
	assert.deepEqual(forward(['b', 'd', 'e'], ['e'], heard, 2), ['b', 'e', 'd'], 'the latest of those who never did');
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
	const plain = ["it's $5 and $10", '$5-$10', '$5 (not $3)', '\\$x$', '$', '$$', '$$$$', '$ x $', '$x', '\\(x', '\\', 'é', 'cp $HOME/$USER .', '$A:$B', 'PATH=$PATH:${HOME}/bin', '"${A}" "${B}"', '$FOO$BAR'];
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
});

test('takes only what it knows about drawing', () => {
	const look: Look = { tool: 'arrow', color: 5, thick: true, keep: false };
	const good = describe({ on: 'ana', line: 7, look });
	assert.deepEqual(understand(good, 'ben'), { on: 'ana', line: 7, look });
	for (const [key, value] of [['tool', 'gun'], ['color', '6'], ['color', '-1'], ['line', 'x'], ['on', '']]) {
		assert.equal(understand({ ...good, [key]: value }, 'ben'), undefined, `${key} ${value}`);
		const { [key]: _, ...without } = good;
		assert.equal(understand(without, 'ben'), undefined, `no ${key}`);
	}
	assert.deepEqual(understand({ on: 'ana', cut: '12' }, 'ben'), { on: 'ana', cut: 12 });
	assert.deepEqual(understand({ on: 'ana', cut: 'mine' }, 'ben'), { on: 'ana', cut: 'mine' });
	assert.deepEqual(understand({ on: 'ana', cut: 'all' }, 'ana'), { on: 'ana', cut: 'all' });
	assert.equal(understand({ on: 'ana', cut: 'all' }, 'ben'), undefined);
	assert.equal(understand({ on: 'ana', cut: '' }, 'ana'), undefined);
});

test('draws dots, curves, boxes and arrows', () => {
	const look = (tool: Look['tool']): Look => ({ tool, color: 0, thick: false, keep: false });
	assert.equal(shape(look('pen'), [], 100, 100), '');
	assert.equal(shape(look('arrow'), [[0, 1]], 100, 50), 'M0,50L0,50');
	assert.equal(shape(look('box'), [[0, 0], [1, 1]], 100, 50), 'M0,0H100V50H0Z');
	assert.equal(shape(look('pen'), [[0, 0], [0.5, 0], [1, 1]], 100, 50), 'M0,0Q50,0 75,25L100,50');
	const arrow = shape(look('arrow'), [[0, 0], [1, 0]], 100, 50);
	// The same as in crates/app/src/draw.rs.
	assert.equal(arrow.replace(/[\d.-]+/g, (n) => String(Math.round(Number(n)))), 'M0,0L100,0M79,-11L100,0L79,11');
	assert.equal(shape(look('arrow'), [[0, 0], [0, 0]], 100, 50), 'M0,0L0,0');
});

// The same cases as in crates/app/src/recent.rs.
test('says who was in a call and when', () => {
	const who = ['Ana', 'Ben', 'Eve', 'Kai'];
	assert.deepEqual([1, 2, 3, 4].map((n) => names(who.slice(0, n))), ['Ana', 'Ana and Ben', 'Ana, Ben and 1 other', 'Ana, Ben and 2 others']);
	assert.equal(names(['דנה', 'Ben']), '\u2068דנה\u2069 and Ben');
	const cases = { 59: 'just now', 60: '1 minute ago', 3599: '59 minutes ago', 7200: '2 hours ago', 86400: '1 day ago', 259200: '3 days ago' };
	for (const [seconds, want] of Object.entries(cases)) assert.equal(ago(Number(seconds) * 1000), want);
});

test('the picture follows the conversation, and a grid does not', () => {
	const wide = (view: 'grid' | 'film', t: number) => Object.fromEntries(scene(view, t, false).people.map((p) => [p.who, p.w]));
	assert.deepEqual(wide('film', 12), { ana: 1001, ben: 74.88, priya: 74.88, you: 76 }, 'whoever talks alone gets all of it');
	assert.equal(new Set(Object.values(wide('grid', 12))).size, 1);
	const { ben, priya } = wide('film', 24);
	assert.deepEqual([ben, priya], [501, 501], 'two who answer each other share it');
	const laugh = scene('film', 39, false).people.filter((p) => !p.small);
	assert.ok(laugh.length === 3 && laugh.every((p) => p.w >= 400), 'never thin strips');
	assert.ok(scene('film', 50, false).shared && scene('film', 50, false).people.every((p) => p.small));
});

test('a sentence is written once it has been said', () => {
	const lines = (t: number) => scene('film', t, false).lines.map((l) => l.text);
	assert.deepEqual(lines(14.5), []);
	assert.deepEqual(lines(15), ['ok so the demo is friday. the jump feels good now, but people keep falling off level three.']);
	assert.deepEqual(scene('grid', 15, false).lines, []);
});
