/** What people do in a call, in the order they do it. Needs the two servers in ../README.md and Chrome. */
import assert from 'node:assert/strict';
import { createHash, randomBytes } from 'node:crypto';
import { after, before, test } from 'node:test';
import { type Browser, chromium, type Page } from 'playwright-core';

const SITE = process.env.SITE ?? 'http://localhost:5173';
const KEY = 'k'.repeat(22);
const FORMULA = '$$\\frac{\\frac{a}{b}}{\\frac{c}{d}}$$';
let browser: Browser;
const errors: string[] = [];

before(async () => {
	const args = ['--mute-audio', '--use-fake-device-for-media-stream', '--use-fake-ui-for-media-stream'];
	browser = await chromium.launch({ channel: 'chrome', args });
});
after(async () => {
	await browser.close();
	assert.deepEqual(errors, []);
});

const link = (room = randomBytes(8).toString('hex')) => `${SITE}/r/${room}#${KEY}`;

async function open(url: string, height = 600) {
	const context = await browser.newContext({ viewport: { width: 1100, height }, permissions: ['camera', 'microphone'] });
	const page = await context.newPage();
	page.setDefaultTimeout(9000);
	page.on('pageerror', (e) => errors.push(String(e)));
	await page.goto(url);
	await page.locator('.word', { hasText: 'mute' }).waitFor();
	return page;
}

async function join(url: string, name: string, height?: number) {
	const page = await open(url, height);
	await page.fill('#name', name);
	await page.keyboard.press('Enter');
	await page.locator('.bar').waitFor();
	return page;
}

const click = (page: Page, name: string) => page.locator('button', { hasText: name }).click();
const word = (page: Page) => page.locator('.word').innerText();
const says = (page: Page, text: string) => page.locator('.word', { hasText: new RegExp(`^\\s*${text}\\s*$`) }).waitFor();
const draft = (page: Page) => page.inputValue('aside input');

/** Whether the mic was on at any time while they typed. */
async function type(page: Page, text: string) {
	let live = false;
	for (const letter of text) {
		await page.keyboard.down(letter);
		live ||= (await word(page)).includes('talking');
		await page.keyboard.up(letter);
	}
	return live;
}

test('the chat takes the keyboard every time it is opened', async () => {
	const page = await join(link(), 'Ana');
	await says(page, 'mute');
	await click(page, 'mute');
	for (let i = 0; i < 2; i++) {
		await click(page, 'chat');
		assert.equal(await type(page, 'a b'), false);
		assert.equal(await draft(page), 'a b');
		await click(page, 'chat');
		await click(page, 'chat');
		assert.equal(await draft(page), 'a b', 'kept while it was closed');
		await click(page, 'leave');
		await click(page, 'rejoin');
		await says(page, 'mute');
		await page.keyboard.press('Enter');
		await page.locator('.bar').waitFor();
		await says(page, 'mute');
		await click(page, 'mute');
	}
	await page.context().close();
});

test('clicking a button leaves the message alone', async () => {
	const page = await join(link(), 'Ana');
	await says(page, 'mute');
	await click(page, 'chat');
	await type(page, 'see you');
	await click(page, 'mute');
	assert.equal(await type(page, ' at noon'), false);
	await click(page, 'stop camera');
	await type(page, ' ok');
	assert.equal(await draft(page), 'see you at noon ok');
	await page.keyboard.press('Enter');
	await page.keyboard.down('Space');
	await says(page, 'talking');
	await page.keyboard.up('Space');
	await says(page, 'unmute');
	await page.context().close();
});

test('space talks after clicking mute or a link', async () => {
	const page = await join(link(), 'Ana');
	await says(page, 'mute');
	await click(page, 'chat');
	await page.keyboard.type(`${SITE}/`);
	await page.keyboard.press('Enter');
	const [other] = await Promise.all([page.context().waitForEvent('page'), page.locator('aside a').click()]);
	await other.close();
	await click(page, 'mute');
	await says(page, 'unmute');
	for (let i = 0; i < 2; i++) {
		await page.keyboard.down('Space');
		await says(page, 'talking');
		await page.keyboard.up('Space');
		await says(page, 'unmute');
	}
	await page.context().close();
});

test('talking ends with the call', async () => {
	const page = await join(link(), 'Ana');
	await says(page, 'mute');
	await click(page, 'mute');
	await page.keyboard.down('Space');
	await says(page, 'talking');
	await click(page, 'leave');
	// Still held, and the button that has the keyboard now must not take it.
	await page.locator('button', { hasText: 'rejoin' }).waitFor();
	await page.keyboard.down('Space');
	await page.keyboard.up('Space');
	await click(page, 'rejoin');
	await says(page, 'mute');
	await page.keyboard.press('Enter');
	await page.locator('.bar').waitFor();
	await page.keyboard.press('Space');
	await says(page, 'mute');
	await page.context().close();
});

test('enter joins after clicking a switch', async () => {
	const page = await open(link());
	await page.keyboard.type('Ana');
	await click(page, 'stop camera');
	await page.keyboard.press('Enter');
	await page.locator('.bar').waitFor();
	await page.context().close();
});

test('the chat stays at its end when formulas arrive', async () => {
	const url = link();
	const [ana, ben] = await Promise.all([join(url, 'Ana', 420), join(url, 'Ben')]);
	await ana.locator('.place .name', { hasText: 'Ben' }).waitFor();
	await Promise.all([click(ana, 'chat'), click(ben, 'chat')]);
	const short = () => ana.locator('.list').evaluate((list) => list.scrollHeight - list.clientHeight - list.scrollTop);
	const send = async (n: number) => {
		for (let i = 0; i < n; i++) {
			await ben.keyboard.type(FORMULA);
			await ben.keyboard.press('Enter');
		}
	};
	await send(12);
	await ana.locator('.katex-display').nth(11).waitFor();
	await ana.waitForTimeout(300);
	assert.ok((await short()) < 2, `${await short()} px short`);
	await click(ana, 'chat');
	await click(ana, 'chat');
	await ana.waitForTimeout(300);
	assert.ok((await short()) < 2, `${await short()} px short when opened again`);
	await ana.locator('.list').hover();
	await ana.mouse.wheel(0, -200);
	await ana.waitForTimeout(300);
	const back = await short();
	await send(1);
	await ana.locator('.katex-display').nth(12).waitFor();
	await ana.waitForTimeout(300);
	assert.ok((await short()) > back, `whoever reads back stays there: ${back}, ${await short()}`);
	await Promise.all([ana.context().close(), ben.context().close()]);
});

test('the buttons hold still', async () => {
	const secret = randomBytes(16).toString('hex');
	const url = link(createHash('sha256').update(secret).digest('hex').slice(0, 20));
	const [ana, ben] = await Promise.all([join(url, 'Ana'), join(url, 'Ben')]);
	await ana.locator('.place .name', { hasText: 'Ben' }).waitFor();
	await says(ana, 'mute');
	const places = () => ana.locator('.buttons button').evaluateAll((all) => all.map((one) => one.getBoundingClientRect().x));
	const was = await places();
	const locked = await fetch(`${SITE}/api/host`, {
		method: 'POST',
		headers: { 'content-type': 'application/json' },
		body: JSON.stringify({ host: secret, locked: true })
	});
	assert.ok(locked.ok, `lock: ${locked.status}`);
	await ana.locator('.note', { hasText: 'locked' }).waitFor();
	assert.deepEqual(await places(), was);
	// A drawing, not the real screen.
	await ben.evaluate(() => {
		const canvas = document.createElement('canvas');
		canvas.getContext('2d')!.fillRect(0, 0, 9, 9);
		navigator.mediaDevices.getDisplayMedia = async () => canvas.captureStream(5);
	});
	await click(ben, 'share');
	await ana.locator('.note', { hasText: 'Ben is sharing' }).waitFor();
	assert.deepEqual(await places(), was);
	await Promise.all([ana.context().close(), ben.context().close()]);
});
