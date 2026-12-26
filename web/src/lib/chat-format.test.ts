import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import { test } from 'node:test';
import { chatBlocks, editLink, editList, editMark, markActive, safeChatLink } from './chat-format.ts';
import { load } from './rules.ts';

test('a message is as it was written until the rules are here', async () => {
	assert.deepEqual(chatBlocks('**hi**'), [{ kind: 'text', runs: [{ kind: 'text', text: '**hi**' }] }]);
	await load(await readFile(new URL('./rules.wasm', import.meta.url)));
});

test('plain messages, inline marks and contiguous list items keep their text', () => {
	assert.deepEqual(chatBlocks('a **bold** and *italic*\n`code`\n- [site](https://example.com)\n- second\nend'), [
		{ kind: 'text', runs: [{ kind: 'text', text: 'a ' }, { kind: 'bold', text: 'bold' }, { kind: 'text', text: ' and ' }, { kind: 'italic', text: 'italic' }, { kind: 'text', text: '\n' }, { kind: 'code', text: 'code' }] },
		{ kind: 'list', items: [[{ kind: 'link', text: 'site', href: 'https://example.com/' }], [{ kind: 'text', text: 'second' }]] },
		{ kind: 'text', runs: [{ kind: 'text', text: 'end' }] }
	]);
});

test('unsafe and malformed links stay literal, html is just text', () => {
	for (const href of ['javascript:alert(1)', 'data:text/html,x', '//example.com', 'https://user:pass@example.com', 'https://a\n.com', 'https://']) assert.equal(safeChatLink(href), undefined);
	const text = '[x](javascript:evil) <img onerror=evil> **unfinished';
	assert.equal(chatBlocks(text).flatMap((block) => block.kind === 'text' ? block.runs : []).map((run) => run.text).join(''), text);
	for (const sum of ['2*3*4', '2**3**4', 'a * b * c', '5 *3*2']) assert.deepEqual(chatBlocks(sum), [{ kind: 'text', runs: [{ kind: 'text', text: sum }] }]);
	assert.equal(safeChatLink('http://localhost:8080/path'), 'http://localhost:8080/path');
});

test('formatting edits preserve selection, can be toggled and insert a link destination', () => {
	const bold = editMark('hi there', 3, 8, '**');
	assert.deepEqual(bold, { text: 'hi **there**', start: 5, end: 10 });
	assert.equal(markActive(bold.text, bold.start, bold.end, '**'), true);
	assert.deepEqual(editMark(bold.text, bold.start, bold.end, '**'), { text: 'hi there', start: 3, end: 8 });
	const list = editList('one\ntwo', 0, 7);
	assert.equal(list.text, '- one\n- two');
	assert.equal(editList(list.text, list.start, list.end).text, 'one\ntwo');
	assert.deepEqual(editLink('go', 0, 2), { text: '[go](https://)', start: 5, end: 13 });
});
