import assert from 'node:assert/strict';
import { test } from 'node:test';
import { event } from './calendar.ts';
import { describe, type Look, read, shape, understand, write } from './draw.ts';
import { scene } from './land/film.ts';
import { beside, forward, people, withShare } from './layout.ts';
import { address, keyIn } from './link.ts';
import { pieces } from './math.ts';
import { Patience } from './patience.ts';
import { ago, names } from './recent.ts';
import { rank, read as readSign, write as writeSign } from './sign.ts';
import { add, end, type Line, pages, read as readWords, sweep } from './words.ts';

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

test('the call on the front page is of whoever talks', () => {
	const wide = (t: number, grid?: boolean) => Object.fromEntries(scene(t, 1000, 625, grid).people.map((p) => [p.who, p.w]));
	assert.equal(new Set(Object.values(wide(1))).size, 1, 'it starts as a grid');
	assert.deepEqual(wide(5), { ana: 1001, ben: 76, priya: 76, you: 76 }, 'whoever talks alone gets all of it');
	const { ben, priya } = wide(12);
	assert.deepEqual([ben, priya], [501, 501], 'two who answer each other share it');
	const everyone = scene(20, 1000, 625).people.filter((p) => !p.small);
	assert.ok(everyone.length === 3 && everyone.every((p) => p.w >= 400), 'never thin strips');
	assert.ok(scene(25, 1000, 625).shared && scene(25, 1000, 625).people.every((p) => p.small));
	assert.equal(new Set(Object.values(wide(12, true))).size, 1, 'or a grid again, when asked');
});

test('reads what a Mac wrote down, and nothing else', () => {
	assert.deepEqual(readWords('{"text":"can you hear me"}'), { text: 'can you hear me', unsure: [], late: false });
	assert.deepEqual(readWords('{"text":"a b","unsure":[1,"x"],"late":true}'), { text: 'a b', unsure: [1], late: true });
	for (const bad of ['', 'hi', '[]', '3', 'null', '{"text":""}', '{"text":4}', JSON.stringify({ text: 'a '.repeat(81) })])
		assert.equal(readWords(bad), undefined, bad);
});

test('words stay as long as it takes to read them', () => {
	const line = (id: string, text: string, at: number): Line => ({ id, phrase: { text, unsure: [], late: false }, at });
	const two = add(add([], line('ana', 'one two', 0)), line('ana', 'a b c d e f g h i j', 1000));
	assert.equal(end(two, 'ana'), 1000 + 1000 + 3300, 'all of it goes with the last of it');
	assert.equal(sweep(two, 5299).length, 2);
	assert.equal(sweep(two, 5300).length, 0);
	assert.deepEqual(add(two, line('ana', 'new', 2000)).map(({ phrase }) => phrase.text), ['new'], 'a third starts over');
	const three = [line('ana', 'x', 0), line('ben', 'y', 1), line('cay', 'z', 2)];
	assert.deepEqual(pages(three, 2).map(({ id }) => id), ['ben', 'cay']);
	assert.deepEqual(pages(three, 1).map(({ id }) => id), ['cay']);
});

// The same cases as in crates/call/src/sign.rs.
test('hands and reactions over the wire', () => {
	assert.deepEqual(readSign('up 1798035005000'), { up: 1798035005000 });
	assert.deepEqual(readSign('up 0'), { up: 0 });
	for (const sign of ['down', 'ask', 'yes', 'heart', 'laugh'] as const) assert.equal(readSign(writeSign(sign)), sign);
	assert.equal(writeSign({ up: 5 }), 'up 5');
	for (const bad of ['', 'up', 'up ', 'up -1', 'up 1.5', 'up 1234567890123456', ' up 1', 'up 1 ', 'up 1\n', 'UP 1', 'hand', 'yes ', 'down\n', '👍'])
		assert.equal(readSign(bad), undefined, bad);
	assert.deepEqual([...rank(new Map([['ben', 7], ['cay', 3], ['ana', 7]]))], [['cay', 1], ['ana', 2], ['ben', 3]]);
});

// The same cases as in crates/app/src/calendar.rs.
test('a call as an event', () => {
	const link = 'https://call.example.com/r/2bb80d537b1da3e38bd3#abcdefghijklmnopqrst-_';
	assert.equal(
		event(link, 1798035005000),
		`BEGIN:VCALENDAR\r\nVERSION:2.0\r\nPRODID:-//aerogel//call//EN\r\nBEGIN:VEVENT\r\nUID:1798035005000@call.example.com\r\nDTSTAMP:20261223T141005Z\r\nDTSTART:20261223T150000Z\r\nDTEND:20261223T153000Z\r\nSUMMARY:aerogel call\r\nLOCATION:${link}\r\nURL:${link}\r\nDESCRIPTION:${link}\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n`
	);
	assert.match(event(link, 1798759800000), /DTSTART:20270101T000000Z/);
});

test('sound with gaps is waited for, until a while after the last', () => {
	const patience = new Patience();
	assert.equal(patience.next({ missing: 9000, all: 48000 }, 50, 0), null, 'what was before we looked');
	assert.equal(patience.next({ missing: 9400, all: 96000 }, 50, 4000), null, 'a click is no gap');
	assert.equal(patience.next({ missing: 12000, all: 144000 }, 50, 8000), 200);
	assert.equal(patience.next({ missing: 12000, all: 192000 }, 900, 12000), 400, 'but not forever');
	assert.equal(patience.next({ missing: 12000, all: 240000 }, 50, 128_000), null);
	assert.equal(patience.next({ missing: 12000, all: 240000 }, 50, 132_000), null, 'nobody spoke');
});
