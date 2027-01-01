/** What people do in a call, in the order they do it. Needs the two servers in ../CONTRIBUTING.md and Chrome. */
import assert from 'node:assert/strict';
import { spawn, spawnSync } from 'node:child_process';
import { createHash, randomBytes } from 'node:crypto';
import { existsSync } from 'node:fs';
import { mkdtemp, readdir, readFile, writeFile } from 'node:fs/promises';
import { stripTypeScriptTypes } from 'node:module';
import { connect, createServer, type Socket } from 'node:net';
import { tmpdir } from 'node:os';
import path from 'node:path';
import { after, before, test } from 'node:test';
import { AccessToken, RoomServiceClient, TrackSource } from 'livekit-server-sdk';
import { type Browser, chromium, type Page } from 'playwright-core';

const SITE = process.env.SITE ?? 'http://localhost:5173';
const KEY = 'k'.repeat(22);
/** The server that --dev starts. */
const rooms = new RoomServiceClient('http://localhost:7880', 'devkey', 'secret');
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
	const context = await browser.newContext({ viewport: { width: 1100, height }, permissions: ['camera', 'microphone', 'clipboard-read', 'clipboard-write'] });
	const page = await context.newPage();
	page.setDefaultTimeout(9000);
	page.on('pageerror', (e) => errors.push(String(e)));
	await page.addInitScript(tracePeers);
	await page.goto(url);
	await page.locator('.mic', { hasText: 'mute' }).waitFor();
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
const word = (page: Page) => page.locator('.mic > button:first-child').innerText();
const says = (page: Page, text: string) => page.locator('.mic > button:first-child', { hasText: new RegExp(`^\\s*${text}\\s*$`) }).waitFor();
const draft = (page: Page) => page.inputValue('aside textarea');

/** Shares a wide picture, not the real screen. */
async function share(page: Page, sound = false) {
	await page.evaluate(() => {
		const canvas = Object.assign(document.createElement('canvas'), { width: 1600, height: 500 });
		const paint = canvas.getContext('2d')!;
		setInterval(() => {
			paint.fillStyle = '#ccc';
			paint.fillRect(0, 0, 1600, 500);
			paint.fillStyle = document.body.dataset.shade ?? '#333';
			paint.fillRect(800, 250, 800, 250);
		}, 100);
		navigator.mediaDevices.getDisplayMedia = async (asked) => {
			// For a test that has two picking at once.
			await Reflect.get(window, 'picking');
			const stream = canvas.captureStream(5);
			if (asked?.audio) {
				const context = new AudioContext();
				const [tone, out] = [context.createOscillator(), context.createMediaStreamDestination()];
				tone.connect(out);
				tone.start();
				stream.addTrack(out.stream.getAudioTracks()[0]);
			}
			return stream;
		};
	});
	await click(page, 'share');
	if (sound) await page.locator('.menu:popover-open').getByLabel('send its sound too').check();
	await click(page, 'choose what to show');
}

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
	for (const all of ['a b', 'a ba b']) {
		await click(page, 'chat');
		assert.equal(await type(page, 'a b'), false);
		assert.equal(await draft(page), all, 'kept while we were away');
		await click(page, 'chat');
		await click(page, 'chat');
		assert.equal(await draft(page), all, 'kept while it was closed');
		await click(page, 'leave');
		await click(page, 'rejoin');
		await page.locator('.bar').waitFor();
		await says(page, 'unmute');
	}
	await click(page, 'chat');
	await page.keyboard.press('Enter');
	await page.locator('aside', { hasText: 'a ba b' }).waitFor();
	await click(page, 'leave');
	await click(page, 'rejoin');
	await page.locator('.bar').waitFor();
	await click(page, 'chat');
	await page.locator('aside', { hasText: 'a ba b' }).waitFor();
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

test('chat formatting, multiline input and explicit safe links', async () => {
	const url = link();
	const [ana, ben] = await Promise.all([join(url, 'Ana'), join(url, 'Ben')]);
	try {
		await Promise.all([click(ana, 'chat'), click(ben, 'chat')]);
		const field = ana.locator('aside textarea');
		await field.fill('bold');
		await field.evaluate((element) => (element as HTMLTextAreaElement).select());
		await ana.keyboard.press('Control+b');
		assert.equal(await field.inputValue(), '**bold**');
		await field.evaluate((element) => { const text = element as HTMLTextAreaElement; text.setSelectionRange(text.value.length, text.value.length); });
		await ana.keyboard.press('Shift+Enter');
		await ana.keyboard.type('- item');
		await ana.keyboard.press('Shift+Enter');
		await ana.keyboard.type('[site](https://example.com) [unsafe](javascript:evil)');
		await ana.keyboard.press('Enter');
		await ben.locator('aside .text strong', { hasText: 'bold' }).waitFor();
		await ben.locator('aside .text li', { hasText: 'item' }).waitFor();
		assert.equal(await ben.locator('aside .text a', { hasText: 'site' }).getAttribute('href'), 'https://example.com/');
		assert.equal(await ben.locator('aside .text a', { hasText: 'unsafe' }).count(), 0);
		await ben.locator('aside .text', { hasText: '[unsafe](javascript:evil)' }).waitFor();
	} finally {
		await Promise.all([ana, ben].map((page) => page.context().close()));
	}
});

test('a picture stays up while others mute', async () => {
	const url = link();
	const [ana, ben] = await Promise.all([join(url, 'Ana'), join(url, 'Ben')]);
	const pictures = ana.locator('.place video');
	await pictures.nth(1).waitFor();
	await ana.waitForFunction(() => [...document.querySelectorAll('video')].every((video) => video.videoWidth));
	await pictures.evaluateAll((videos) => {
		for (const video of videos) video.addEventListener('emptied', () => (document.body.dataset.gone = 'yes'));
	});
	for (const [press, muted] of [['mute', 1], ['unmute', 0]] as const) {
		await click(ben, press);
		await ana.waitForFunction((n) => document.querySelectorAll('.place .name .hidden').length === n, muted);
	}
	assert.equal(await ana.evaluate(() => document.body.dataset.gone), undefined);
	await Promise.all([ana, ben].map((page) => page.context().close()));
});

test('a picture that stops says so, and makes way once that takes long', async () => {
	const url = link();
	const [ana, ben] = await Promise.all([join(url, 'Ana'), join(url, 'Ben')]);
	const his = ana.locator('.tile', { hasText: 'Ben' });
	await ana.waitForFunction(() => [...document.querySelectorAll('video')].filter((video) => video.videoWidth).length === 2);
	const send = (active: boolean) => ben.evaluate(async (active) => {
		const senders = (Reflect.get(window, 'testPeers') as RTCPeerConnection[]).flatMap((peer) => peer.getSenders());
		for (const sender of senders.filter(({ track }) => track?.kind === 'video')) {
			const how = sender.getParameters();
			for (const size of how.encodings) size.active = active;
			await sender.setParameters(how);
		}
	}, active);
	await send(false);
	await his.getByText('picture paused').waitFor();
	const from = Date.now();
	assert.equal(await his.locator('video').evaluate((video) => getComputedStyle(video).opacity), '1');
	await ana.screenshot({ path: process.env.LOOK && `${process.env.LOOK}/short.png` });
	await ana.locator('.gone').waitFor({ timeout: 15000 });
	assert.ok(Date.now() - from > 8000);
	assert.ok(await his.getByText('picture paused').isVisible());
	await ana.waitForFunction(() => getComputedStyle(document.querySelector('.gone video')!).opacity === '0');
	await ana.screenshot({ path: process.env.LOOK && `${process.env.LOOK}/long.png` });
	await send(true);
	await his.getByText('picture paused').waitFor({ state: 'detached' });
	await ana.waitForFunction(() => [...document.querySelectorAll('video')].every((video) => getComputedStyle(video).opacity === '1'));
	await Promise.all([ana, ben].map((page) => page.context().close()));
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
		assert.equal(await draft(page), '', 'push-to-talk does not insert space');
	}
	assert.equal(await type(page, 'hello world'), false, 'a populated composer keeps typing spaces');
	assert.equal(await draft(page), 'hello world');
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
	await page.locator('.bar').waitFor();
	await says(page, 'unmute');
	await page.keyboard.press('Space');
	await says(page, 'unmute');
	await page.context().close();
});

test('the chat says when links are different, and only then', async () => {
	const url = link();
	const [ana, ben] = await Promise.all([join(url, 'Ana'), join(url, 'Ben')]);
	await ana.waitForTimeout(3000);
	assert.equal(await ana.getByText('different link').count(), 0);
	const eve = await join(url.replace(/#.*/, `#${'x'.repeat(22)}`), 'Eve');
	await ana.locator('.note', { hasText: 'Eve joined with a different link' }).waitFor();
	await Promise.all([ana, ben, eve].map((page) => page.context().close()));
});

test('with a different link, what arrives stays unreadable', async () => {
	const url = link();
	const [ana, ben, eve] = await Promise.all([join(url, 'Ana'), join(url, 'Ben'), join(url.replace(/#.*/, `#${'x'.repeat(22)}`), 'Eve')]);
	await share(ana);
	/** Packets and pictures of everything seen since they joined. */
	const got = (page: Page) =>
		page.evaluate(async () => {
			const peers = Reflect.get(window, 'testPeers') as RTCPeerConnection[];
			const video = (await Promise.all(peers.map((peer) => peer.getStats()))).flatMap((all) => [...all.values()].filter((s) => s.type === 'inbound-rtp' && s.kind === 'video'));
			return { packets: video.reduce((sum, s) => sum + s.packetsReceived, 0), pictures: video.reduce((sum, s) => sum + s.framesDecoded, 0) };
		});
	await ben.waitForFunction(() => document.querySelector<HTMLVideoElement>('.tile.screen video')?.videoWidth);
	const before = await got(eve);
	for (const page of [ana, ben, eve]) await click(page, 'chat');
	await ana.fill('aside textarea', 'only for ben');
	await ana.keyboard.press('Enter');
	await ben.getByText('only for ben', { exact: true }).waitFor();
	await eve.waitForTimeout(3000);
	const after = await got(eve);
	assert.ok((await got(ben)).pictures > 0);
	assert.ok(after.packets > before.packets, 'the call server does send it to her');
	assert.equal(after.pictures, 0);
	assert.equal(await eve.getByText('only for ben').count(), 0);
	await Promise.all([ana, ben, eve].map((page) => page.context().close()));
});

test('the buttons ask again for a camera or mic that was blocked', async () => {
	const context = await browser.newContext({ viewport: { width: 1100, height: 600 } });
	const page = await context.newPage();
	page.setDefaultTimeout(9000);
	page.on('pageerror', (e) => errors.push(String(e)));
	await page.addInitScript(() => {
		const real = navigator.mediaDevices.getUserMedia.bind(navigator.mediaDevices);
		navigator.mediaDevices.getUserMedia = async (what) => {
			if (!sessionStorage.allowed) throw new DOMException('no', 'NotAllowedError');
			return real(what);
		};
	});
	await page.goto(link());
	await page.getByText('camera and mic blocked. allow them').waitFor();
	await page.fill('#name', 'Ana');
	await page.keyboard.press('Enter');
	await page.locator('.note', { hasText: 'blocked' }).waitFor();
	if (process.env.SHOTS) await page.screenshot({ path: `${process.env.SHOTS}/blocked.png` });
	await page.evaluate(() => (sessionStorage.allowed = 'yes'));
	await click(page, 'no mic');
	await says(page, 'mute');
	await page.locator('.note', { hasText: 'blocked' }).waitFor({ state: 'detached' });
	await page.locator('.place video').waitFor();
	await context.close();
});

test('inside another app a blocked camera says to open the link in a browser, and a working one says nothing', async () => {
	for (const works of [false, true]) {
		const context = await browser.newContext({ userAgent: 'Mozilla/5.0 (iPhone) AppleWebKit/605.1.15 Mobile/15E148 Instagram 350.0', permissions: ['camera', 'microphone'] });
		const page = await context.newPage();
		page.setDefaultTimeout(9000);
		page.on('pageerror', (e) => errors.push(String(e)));
		if (!works) await page.addInitScript(() => (navigator.mediaDevices.getUserMedia = async () => { throw new DOMException('no', 'NotAllowedError'); }));
		await page.goto(link());
		if (works) await says(page, 'mute');
		else await page.getByText("camera and mic blocked. you're inside another app, so open the link in your own browser").waitFor();
		assert.equal(await page.getByText('inside another app').count(), works ? 0 : 1);
		assert.equal(await page.getByText('beside the address').count(), 0);
		await context.close();
	}
});

test('a mic that was blocked and then allowed is not called blocked once it is unplugged', async () => {
	const context = await browser.newContext({ viewport: { width: 1100, height: 600 } });
	const page = await context.newPage();
	page.setDefaultTimeout(9000);
	page.on('pageerror', (e) => errors.push(String(e)));
	await page.addInitScript(() => {
		const real = navigator.mediaDevices.getUserMedia.bind(navigator.mediaDevices);
		let allowed = false;
		const mics: MediaStreamTrack[] = [];
		navigator.mediaDevices.getUserMedia = async (what) => {
			if (!allowed) throw new DOMException('no', 'NotAllowedError');
			const stream = await real(what);
			mics.push(...stream.getAudioTracks());
			return stream;
		};
		Reflect.set(window, 'allow', () => (allowed = true));
		// A page can't end a track the way a cable does.
		Reflect.set(window, 'unplug', () => mics.forEach((track) => (track.stop(), track.dispatchEvent(new Event('ended')))));
	});
	await page.goto(link());
	await page.getByText('camera and mic blocked. allow them').waitFor();
	await page.evaluate(() => Reflect.get(window, 'allow')());
	await click(page, 'no mic');
	await says(page, 'mute');
	await page.evaluate(() => Reflect.get(window, 'unplug')());
	await page.getByText('no mic found').waitFor({ timeout: 3000 });
	assert.equal(await page.getByText('blocked').count(), 0);
	await context.close();
});

test('a camera or mic that is unplugged goes on once there is another', async () => {
	const context = await browser.newContext({ viewport: { width: 1100, height: 600 }, permissions: ['camera', 'microphone'] });
	const page = await context.newPage();
	page.setDefaultTimeout(9000);
	page.on('pageerror', (e) => errors.push(String(e)));
	await page.addInitScript(() => {
		const media = navigator.mediaDevices;
		const [list, get] = [media.enumerateDevices.bind(media), media.getUserMedia.bind(media)];
		const made: MediaStreamTrack[] = [];
		let gone = false;
		media.enumerateDevices = async () => (gone ? [] : list());
		media.getUserMedia = async (wants) => {
			if (gone) throw new DOMException('', 'NotFoundError');
			const stream = await get(wants);
			made.push(...stream.getTracks());
			return stream;
		};
		Reflect.set(window, 'live', () => made.filter((track) => track.readyState === 'live').length);
		Reflect.set(window, 'plug', (there: boolean) => {
			gone = !there;
			// A page can't end a track the way a cable does.
			for (const track of there ? [] : made.splice(0)) {
				track.stop();
				track.dispatchEvent(new Event('ended'));
			}
			media.dispatchEvent(new Event('devicechange'));
		});
	});
	const plug = (there: boolean) => page.evaluate((there) => Reflect.get(window, 'plug')(there), there);
	await page.goto(link());
	await says(page, 'mute');
	await page.fill('#name', 'Ana');
	await page.keyboard.press('Enter');
	await page.locator('.bar').waitFor();
	// Both sent, or it is not the SDK that hears of it.
	await page.waitForTimeout(1500);
	await plug(false);
	await says(page, 'unmute');
	await page.locator('.bar button', { hasText: 'start camera' }).waitFor();
	await page.locator('.note', { hasText: 'is gone' }).waitFor();
	if (process.env.SHOTS) await page.screenshot({ path: `${process.env.SHOTS}/unplugged.png` });
	await plug(true);
	await says(page, 'mute');
	await page.locator('.bar button', { hasText: 'stop camera' }).waitFor();
	await page.locator('.note', { hasText: 'is gone' }).waitFor({ state: 'detached' });
	await plug(false);
	await page.locator('.note', { hasText: 'is gone' }).waitFor();
	await page.getByRole('button', { name: 'leave' }).click();
	await page.getByText('you left').waitFor();
	await plug(true);
	await page.waitForTimeout(500);
	assert.equal(await page.evaluate(() => Reflect.get(window, 'live')()), 0, 'nothing turns on after leaving');
	await context.close();
});

/** As if the way were gone. The browser says so soon, and that it failed only after 15 seconds. */
const lose = (page: Page, now: boolean) =>
	page.evaluate((now) => {
		for (const peer of Reflect.get(window, 'testPeers') as RTCPeerConnection[]) {
			if (now) for (const state of ['connectionState', 'iceConnectionState']) Object.defineProperty(peer, state, { value: 'disconnected', configurable: true });
			else for (const state of ['connectionState', 'iceConnectionState']) Reflect.deleteProperty(peer, state);
			peer.dispatchEvent(new Event('connectionstatechange'));
		}
	}, now);

test('a connection that is lost for two seconds is made again', async () => {
	const url = link();
	const [ana, ben] = await Promise.all([join(url, 'Ana'), join(url, 'Ben')]);
	await ana.locator('.place .name', { hasText: 'Ben' }).waitFor();
	await ana.waitForTimeout(1500);
	const lost = (now: boolean) => lose(ana, now);
	await lost(true);
	const note = ana.locator('.note', { hasText: 'reconnecting' });
	await note.waitFor({ timeout: 5000 });
	await lost(false);
	await note.waitFor({ state: 'detached' });
	await ana.locator('.place .name', { hasText: 'Ben' }).waitFor();
	await Promise.all([ana, ben].map((page) => page.context().close()));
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
	const places = () => ana.locator('.buttons button').evaluateAll((all) => all.map((one) => one.getBoundingClientRect()).filter((box) => box.width).map((box) => box.x));
	const was = await places();
	const locked = await fetch(`${SITE}/api/host`, {
		method: 'POST',
		headers: { 'content-type': 'application/json' },
		body: JSON.stringify({ host: secret, locked: true })
	});
	assert.ok(locked.ok, `lock: ${locked.status}`);
	await ana.locator('.bar button', { hasText: 'locked' }).waitFor();
	assert.deepEqual(await places(), was);
	await share(ben);
	await ana.locator('.note', { hasText: 'Ben is sharing' }).waitFor({ state: 'attached' });
	assert.deepEqual(await places(), was);
	await Promise.all([ana.context().close(), ben.context().close()]);
});

test('mute and leave keep to their ends of the bar', async () => {
	const url = link();
	const [ana, ben] = await Promise.all([join(url, 'Ana'), join(url, 'Ben')]);
	await ana.locator('.place .name', { hasText: 'Ben' }).waitFor();
	await says(ana, 'mute');
	const check = async (what: string) => {
		for (const width of [1280, 1100, 1001, 820, 390]) {
			await ana.setViewportSize({ width, height: 700 });
			await ana.waitForTimeout(150);
			if (process.env.SHOTS) await ana.screenshot({ path: `${process.env.SHOTS}/bar-${what}-${width}.png` });
			const boxes = await ana.locator('.bar button:not(.arrow, [popover] *), .note').evaluateAll((all) => all.filter((one) => getComputedStyle(one).position !== 'absolute').map((one) => one.getBoundingClientRect()).filter((box) => box.width).map(({ left, right, top, bottom }) => ({ left, right, top, bottom })));
			for (const [i, a] of boxes.entries()) {
				assert.ok(a.left >= 0 && a.right <= width, `${what}, ${width}: all of it is in the window`);
				for (const b of boxes.slice(i + 1)) assert.ok(a.right <= b.left + 1 || b.right <= a.left + 1 || a.bottom <= b.top + 1 || b.bottom <= a.top + 1, `${what}, ${width}: nothing overlaps`);
			}
			if (await ana.locator('.folds').count()) continue;
			const mute = await ana.locator('.mic > button:first-child').boundingBox();
			const leave = await ana.locator('.bar .end').boundingBox();
			assert.equal(mute!.x, 8, `${what}, ${width}: mute`);
			assert.equal(leave!.x + leave!.width, width - 8, `${what}, ${width}: leave`);
		}
		await ana.setViewportSize({ width: 1100, height: 700 });
	};
	await check('talking');
	await click(ana, 'mute');
	await check('muted');
	await share(ben);
	await ana.locator('.note', { hasText: 'Ben is sharing' }).waitFor({ state: 'attached' });
	await check('watching');
	await click(ben, 'stop sharing');
	await ana.locator('.note', { hasText: 'Ben is sharing' }).waitFor({ state: 'detached' });
	await share(ana, true);
	await click(ana, 'pause');
	await check('sharing');
	await Promise.all([ana.context().close(), ben.context().close()]);
});

test('the video chip is woken at the door', async () => {
	const ana = await open(link());
	await ana.addInitScript(() => {
		VideoEncoder.prototype.encode = () => (document.body.dataset.woken = 'yes');
	});
	await ana.reload();
	await ana.locator('body[data-woken]').waitFor();
	await ana.context().close();
});

test('a paused share stays as it was', async () => {
	const url = link();
	const [ana, ben] = await Promise.all([join(url, 'Ana'), join(url, 'Ben')]);
	await share(ben);
	/** How light the lower right of the screen is, as Ana sees it. */
	const shade = (page = ana) =>
		page.locator('.over').evaluate((over) => {
			const video = [...document.querySelectorAll('video')].find((video) => video.videoWidth > video.videoHeight * 3)!;
			const paint = Object.assign(document.createElement('canvas'), { width: 100, height: 100 }).getContext('2d')!;
			paint.drawImage(video, 0, 0, 100, 100);
			return paint.getImageData(75, 75, 1, 1).data[0];
		});
	const shows = async (light: boolean, page = ana) => {
		for (let i = 0; i < 100; i++) {
			if (await shade(page).then((at) => at > 150 === light, () => false)) return;
			await ana.waitForTimeout(100);
		}
		assert.fail(`never ${light ? 'light' : 'dark'}`);
	};
	await shows(false);
	await click(ben, 'pause');
	await ben.locator('.note', { hasText: 'paused' }).waitFor();
	await ben.evaluate(() => (document.body.dataset.shade = '#fff'));
	await ana.waitForTimeout(2000);
	assert.ok((await shade()) < 100, 'the last picture stays');
	const cleo = await join(url, 'Cleo');
	await shows(false, cleo);
	await click(ben, 'go on');
	await Promise.all([shows(true), shows(true, cleo)]);
	await Promise.all([ana, ben, cleo].map((page) => page.context().close()));
});

test('whoever joins sees the others move at once, not stand still after the first picture', async () => {
	const url = link();
	const ben = await join(url, 'Ben');
	// Ben's own sending has to be up first, that's another wait.
	await ben.waitForTimeout(2000);
	const took: number[] = [];
	// Without their decryption in time the first picture came a second late, or stood still for one.
	for (let i = 0; i < 5; i++) {
		const ana = await open(url);
		await ana.fill('#name', 'Ana');
		took.push(await ana.evaluate(() => new Promise<number>((done) => {
			const began = Date.now();
			const look = setInterval(() => {
				const theirs = [...document.querySelectorAll<HTMLVideoElement>('.tile video:not(.mirrored)')];
				if (!theirs.some((video) => video.getVideoPlaybackQuality().totalVideoFrames >= 5)) return;
				clearInterval(look);
				done(Date.now() - began);
			}, 10);
			document.querySelector<HTMLFormElement>('form')!.requestSubmit();
		})));
		await ana.context().close();
	}
	// Compared with each other, as a busy machine is slower at all of them.
	assert.ok(Math.max(...took) - Math.min(...took) < 400, `${took}`);
	await ben.context().close();
});

test('when a line is back, the pictures we watch are asked for anew at once', async () => {
	const url = link();
	const [ana, ben] = [await join(url, 'Ana'), await open(url)];
	const lines: { close(): unknown }[] = [];
	await ben.routeWebSocket(/\/rtc/, (socket) => {
		socket.connectToServer();
		lines.push(socket);
	});
	await ben.fill('#name', 'Ben');
	await ben.keyboard.press('Enter');
	await ben.locator('.bar').waitFor();
	/** How many whole pictures Ana's camera has made. */
	const whole = () => ana.evaluate(async () => {
		const peers = Reflect.get(window, 'testPeers') as RTCPeerConnection[];
		const sent = (await Promise.all(peers.map((peer) => peer.getStats()))).flatMap((all) => [...all.values()].filter((s) => s.type === 'outbound-rtp' && s.kind === 'video'));
		return sent.reduce((sum, s) => sum + (s.keyFramesEncoded ?? 0), 0);
	});
	// Those that a join asks for are made by then.
	await ben.waitForTimeout(4000);
	const before = await whole();
	await ben.waitForTimeout(2000);
	assert.equal(await whole(), before, 'none is made without a reason');
	lines[0].close();
	while (lines.length < 2) await ben.waitForTimeout(20);
	// On its own a browser asks after seconds without a picture, if at all.
	await ana.waitForTimeout(1500);
	assert.ok((await whole()) > before, 'a whole picture is made for whoever is back');
	await Promise.all([ana, ben].map((page) => page.context().close()));
});

test('a line that has to start over keeps a paused share paused, and the files', async () => {
	const url = link();
	const [ana, ben] = [await join(url, 'Ana'), await open(url)];
	// The same call can't go on, so everything is sent anew.
	let line: { close(): unknown } | undefined;
	await ben.routeWebSocket(/\/rtc/, async (socket) => {
		if (/reconnect=1/.test(socket.url())) return void socket.close();
		// Not at once, or it is over before anyone sees it.
		if (line) await new Promise((r) => setTimeout(r, 500));
		socket.connectToServer();
		line = socket;
	});
	await ben.fill('#name', 'Ben');
	await ben.keyboard.press('Enter');
	await ben.locator('.bar').waitFor();
	await share(ben);
	/** The lightest the lower right of the screen has been, as Ana sees it. */
	await ana.evaluate(() => {
		const paint = Object.assign(document.createElement('canvas'), { width: 100, height: 100 }).getContext('2d', { willReadFrequently: true })!;
		setInterval(() => {
			const video = [...document.querySelectorAll('video')].find((video) => video.videoWidth > video.videoHeight * 3);
			if (!video) return;
			paint.drawImage(video, 0, 0, 100, 100);
			const at = paint.getImageData(75, 75, 1, 1).data[0];
			Object.assign(window, { looks: (Reflect.get(window, 'looks') ?? 0) + 1, lightest: Math.max(at, Reflect.get(window, 'lightest') ?? 0) });
		}, 20);
	});
	await ana.waitForFunction(() => Reflect.get(window, 'looks') > 5);
	for (const page of [ana, ben]) await click(page, 'chat');
	await ana.locator('aside input[type=file]').setInputFiles({ name: 'notes.txt', mimeType: 'text/plain', buffer: Buffer.from('notes') });
	await click(ana, 'send');
	await ben.locator('aside').getByText('notes.txt', { exact: true }).waitFor();
	await click(ben, 'pause');
	await ben.locator('.note', { hasText: 'paused' }).waitFor();
	await ben.evaluate(() => (document.body.dataset.shade = '#fff'));
	line!.close();
	await ben.locator('.note', { hasText: 'reconnecting' }).waitFor();
	await ben.locator('.note', { hasText: 'paused' }).waitFor({ timeout: 30_000 });
	await ana.evaluate(() => Object.assign(window, { looks: 0 }));
	await ana.waitForFunction(() => Reflect.get(window, 'looks') > 100);
	assert.ok((await ana.evaluate(() => Reflect.get(window, 'lightest'))) < 100, 'the screen never shows');
	await ben.locator('aside').getByRole('button', { name: /download/ }).waitFor();
	await click(ben, 'go on');
	await ana.waitForFunction(() => Reflect.get(window, 'lightest') > 150);
	await Promise.all([ana, ben].map((page) => page.context().close()));
});

test('a line that goes silent is left for another before the browser gives up on it', async () => {
	const url = link();
	const [ana, ben] = [await join(url, 'Ana'), await join(url, 'Ben')];
	/** What the server is known by. It changes when the way there is looked for anew. */
	const way = () => ben.evaluate(() => (Reflect.get(window, 'testPeers') as RTCPeerConnection[])
		.filter((peer) => peer.connectionState === 'connected')
		.map((peer) => peer.remoteDescription?.sdp.match(/ice-ufrag:(\S+)/)?.[1]).join());
	await ben.waitForFunction(() => (Reflect.get(window, 'testPeers') as RTCPeerConnection[]).every((peer) => peer.connectionState === 'connected'));
	const before = await way();
	await ben.waitForTimeout(4000);
	assert.equal(await way(), before, 'a line that works stays');
	// As if nothing came anymore. The browser itself sees no fault.
	await ben.evaluate(() => {
		const all = RTCPeerConnection.prototype.getStats, last = new WeakMap<RTCPeerConnection, Promise<RTCStatsReport>>();
		RTCPeerConnection.prototype.getStats = function (this: RTCPeerConnection) {
			if (!last.has(this)) last.set(this, all.call(this));
			return last.get(this)!;
		} as typeof all;
	});
	const from = Date.now();
	while ((await way()) === before) {
		assert.ok(Date.now() - from < 6000, 'it still waits');
		await ben.waitForTimeout(100);
	}
	await Promise.all([ana, ben].map((page) => page.context().close()));
});

test('a weak line does not turn on camera sizes that nobody watches', async () => {
	const url = link();
	const [ana, ben] = [await join(url, 'Ana'), await join(url, 'Ben')];
	await ben.setViewportSize({ width: 320, height: 312 });
	const sizes = () => ana.evaluate(() => (Reflect.get(window, 'testPeers') as RTCPeerConnection[])
		.flatMap((peer) => peer.getSenders()).filter(({ track }) => track?.kind === 'video')
		.map((sender) => sender.getParameters().encodings.map(({ active }) => +active!).join('')).join());
	const until = async (how: (now: string) => boolean, ms: number) => {
		for (const from = Date.now(); !how(await sizes()); await ana.waitForTimeout(100)) assert.ok(Date.now() - from < ms, await sizes());
	};
	await until((now) => now === '110', 20000);
	await ana.evaluate(() => {
		const all = RTCRtpSender.prototype.getStats, set = RTCRtpSender.prototype.setParameters, seen: string[] = [];
		Object.assign(window, { seen, lost: 0.2 });
		RTCRtpSender.prototype.setParameters = function (how) {
			seen.push(how.encodings.map(({ active }) => +active!).join(''));
			return set.call(this, how);
		};
		RTCRtpSender.prototype.getStats = async function () {
			const stats = new Map<string, Record<string, unknown>>(await all.call(this) as unknown as Map<string, Record<string, unknown>>);
			for (const [id, stat] of stats) if (stat.type === 'remote-inbound-rtp') stats.set(id, { ...stat, fractionLost: Reflect.get(window, 'lost'), timestamp: Date.now() });
			return stats as unknown as RTCStatsReport;
		};
	});
	await ana.waitForTimeout(4000);
	await ana.evaluate(() => Reflect.set(window, 'lost', 0));
	await ana.waitForTimeout(50000);
	const seen = await ana.evaluate(() => Reflect.get(window, 'seen') as string[]);
	assert.ok(seen.length > 1, 'it held back and let go');
	assert.deepEqual(seen.filter((now) => now.endsWith('1')), []);
	await Promise.all([ana, ben].map((page) => page.context().close()));
});

const tool = (page: Page, name: string) => page.getByRole('button', { name, exact: true });

/** Draws from one place in the picture to another, and lets go. */
async function stroke(page: Page, [x, y, tx, ty]: number[]) {
	const box = (await page.locator('.over').boundingBox())!;
	await page.mouse.move(box.x + x * box.width, box.y + y * box.height);
	await page.mouse.down();
	await page.mouse.move(box.x + tx * box.width, box.y + ty * box.height, { steps: 8 });
	await page.mouse.up();
}

/** Waits until this many lines are left. */
const lines = (page: Page, n: number) =>
	page.waitForFunction((n) => document.querySelectorAll('.over g').length === n, n);

test('what we draw with can be picked, and lines can stay', async () => {
	const url = link();
	const [ana, ben] = await Promise.all([join(url, 'Ana'), join(url, 'Ben')]);
	await Promise.all([ana, ben].map((page) => page.locator('.place .name').nth(1).waitFor()));
	assert.equal(await ana.locator('button', { hasText: 'draw' }).count(), 0, 'nothing to draw on');
	await share(ben);
	await Promise.all([ana, ben].map((page) => page.locator('.over svg[role=presentation]').waitFor()));

	await ana.locator('.over').click({ position: { x: 30, y: 30 } });
	assert.equal(await ana.locator('.over g').count(), 0, 'a click with the tools away leaves no dot');
	const leave = await ana.locator('.end').boundingBox();
	await click(ana, 'draw');
	assert.deepEqual(await ana.locator('.end').boundingBox(), leave);
	await click(ana, 'chat');
	await ana.keyboard.type('hi');
	if (process.env.SHOTS) await ana.screenshot({ path: `${process.env.SHOTS}/tools-wide.png` });
	const wide = ana.viewportSize()!;
	await ana.setViewportSize({ width: 800, height: wide.height });
	await ana.waitForTimeout(500);
	await tool(ana, 'arrow').click();
	await tool(ana, 'color and thickness').click();
	if (process.env.SHOTS) await ana.screenshot({ path: `${process.env.SHOTS}/tools-inks.png` });
	// Only closes them.
	await ana.locator('.over').click({ position: { x: 30, y: 30 }, force: true });
	assert.ok(await ana.locator('.inks').isHidden());
	assert.equal(await ana.locator('.over g').count(), 0);
	await tool(ana, 'color and thickness').click();
	await tool(ana, 'green').click();
	await ana.setViewportSize(wide);
	await ana.keyboard.type(' there');
	assert.equal(await draft(ana), 'hi there', 'the message keeps the keyboard');
	await stroke(ana, [0.1, 0.2, 0.4, 0.7]);
	// The message no longer has the keyboard.
	await ana.evaluate(() => (document.activeElement as HTMLElement).blur());
	await ana.keyboard.press('r');
	await stroke(ana, [0.5, 0.2, 0.9, 0.7]);
	await tool(ana, 'laser').click();
	await stroke(ana, [0.1, 0.9, 0.4, 0.9]);
	await lines(ben, 3);
	const green = await ben.locator('.over g path[stroke]').evaluateAll((all) => all.map((path) => path.getAttribute('stroke')));
	assert.deepEqual(green, ['#40a02b', '#40a02b', '#40a02b']);
	if (process.env.SHOTS) await ben.screenshot({ path: `${process.env.SHOTS}/tools-ben.png` });
	await ana.waitForTimeout(4200);
	await Promise.all([lines(ana, 2), lines(ben, 2)]);

	const cleo = await join(url, 'Cleo');
	await lines(cleo, 2);
	const paths = (page: Page) => page.locator('.over .arrow').getAttribute('d');
	assert.match((await paths(cleo))!, /^M.*L.*M.*L.*L/, 'the arrow with its head');
	// A slow computer stands still for a moment when someone comes in, and takes no mouse.
	await cleo.locator('.over').hover();
	// Drawing brings the tools.
	await stroke(cleo, [0.5, 0.1, 0.6, 0.1]);
	await Promise.all([ana, ben, cleo].map((page) => lines(page, 3)));

	await tool(cleo, 'done').click();
	assert.equal(await cleo.locator('.tools').count(), 0);
	await ana.keyboard.press('ControlOrMeta+z');
	await Promise.all([ana, ben, cleo].map((page) => lines(page, 2)));
	assert.equal(await ben.locator('.over .box').count(), 0);
	await tool(ana, 'clear my lines').click();
	await Promise.all([ana, ben, cleo].map((page) => lines(page, 1)));
	await stroke(ana, [0.1, 0.2, 0.4, 0.7]);
	await click(ben, 'draw');
	assert.ok(await tool(ben, 'undo').isDisabled(), "he can't undo what isn't his");
	await tool(ben, 'clear everything').click();
	await Promise.all([ana, ben, cleo].map((page) => lines(page, 0)));

	await stroke(cleo, [0.5, 0.1, 0.6, 0.1]);
	await lines(ben, 1);
	await click(cleo, 'leave');
	await Promise.all([lines(ana, 0), lines(ben, 0)]);

	await ana.setViewportSize({ width: 360, height: 640 });
	await click(ana, 'chat');
	await ana.waitForTimeout(300);
	const [tools, place] = await Promise.all(
		['.tools', '.bar'].map(async (at) => (await ana.locator(at).boundingBox())!)
	);
	assert.ok(tools.x >= place.x && tools.x + tools.width <= place.x + place.width, 'they fit a phone');
	await tool(ana, 'pen').click();
	await stroke(ana, [0.1, 0.2, 0.4, 0.7]);
	await tool(ana, 'color and thickness').click();
	const inks = (await ana.locator('.inks').boundingBox())!;
	assert.ok(inks.x >= 0 && inks.x + inks.width <= 360, 'so do the colors');
	if (process.env.SHOTS) await ana.screenshot({ path: `${process.env.SHOTS}/tools-small.png` });
	await ana.keyboard.press('Escape');
	await ana.reload();
	const sizes = { pen: 3, marker: 5, arrow: 3, box: 3, text: 3 };
	assert.deepEqual(await ana.evaluate(() => JSON.parse(localStorage.draw)), { tool: 'pen', sizes, color: 2 });
	await Promise.all([ana, ben, cleo].map((page) => page.context().close()));
});

test('scrolling makes the pen thicker, words stand where they are put, and the eraser takes what undo brings back', async () => {
	const url = link();
	const [ana, ben] = await Promise.all([join(url, 'Ana'), join(url, 'Ben')]);
	const both = [ana, ben];
	await Promise.all(both.map((page) => page.locator('.place .name').nth(1).waitFor()));
	await share(ben);
	await Promise.all(both.map((page) => page.locator('.over svg[role=presentation]').waitFor()));
	let box = (await ana.locator('.over').boundingBox())!;
	const at = (x: number, y: number) => [box.x + x * box.width, box.y + y * box.height] as const;
	const widths = (page: Page) =>
		page.locator('.over g path[stroke]').evaluateAll((all) => all.map((path) => Number(path.getAttribute('stroke-width'))));
	/** A trackpad: many small steps, 10 ms apart. */
	const roll = async (by: number, times = 1) => {
		for (let i = 0; i < times; i++) {
			await ana.mouse.wheel(0, by);
			await ana.waitForTimeout(10);
		}
	};
	const shot = (name: string) => process.env.SHOTS && ana.screenshot({ path: `${process.env.SHOTS}/${name}.png` });

	await ana.mouse.move(...at(0.5, 0.5));
	await roll(-100, 3);
	await click(ana, 'draw');
	// They take a row from it.
	await ana.waitForTimeout(200);
	box = (await ana.locator('.over').boundingBox())!;
	await stroke(ana, [0.1, 0.2, 0.4, 0.2]);
	assert.deepEqual(await widths(ana), [4], 'scrolling with the tools away changed nothing');

	await ana.mouse.move(...at(0.5, 0.5));
	await roll(-100);
	await ana.locator('.over circle.ring').first().waitFor();
	await ana.waitForTimeout(80);
	await roll(-100);
	assert.equal(await ana.locator('.over circle.ring[stroke]').getAttribute('r'), '4', 'a ring as big as the line will be');
	await shot('size-ring');
	// It keeps rolling after the fingers lift, and stops at the thickest.
	await roll(-30, 60);
	assert.equal(await ana.locator('.over circle.ring[stroke]').getAttribute('r'), '10');
	await ana.mouse.down();
	assert.equal(await ana.locator('.over circle.ring').count(), 0, 'the ring goes when the line starts');
	await ana.mouse.move(...at(0.8, 0.5), { steps: 4 });
	await roll(300, 3);
	await ana.mouse.up();
	await Promise.all(both.map((page) => lines(page, 2)));
	assert.deepEqual([await widths(ana), await widths(ben)], [[4, 20], [4, 20]]);
	assert.equal(await ana.evaluate(() => JSON.parse(localStorage.draw).sizes.pen), 8, 'not while a line is drawn');
	await ana.keyboard.press('[');
	await ana.keyboard.press('h');
	assert.equal(await ana.evaluate(() => JSON.stringify(JSON.parse(localStorage.draw).sizes)), '{"pen":7,"marker":5,"arrow":3,"box":3,"text":3}', 'each tool has its own');

	await ana.keyboard.press('t');
	await ana.mouse.click(...at(0.3, 0.7));
	await ana.keyboard.type('gone');
	await shot('text-typing');
	await ana.keyboard.press('Escape');
	assert.deepEqual([await ana.locator('.over input').count(), await ana.locator('.tools').count()], [0, 1], 'escape closes the words first');
	await ana.mouse.click(...at(0.3, 0.7));
	await ana.keyboard.type('  <b>here</b>');
	await ana.keyboard.press('Enter');
	await Promise.all(both.map((page) => lines(page, 3)));
	for (const page of both) {
		assert.equal(await page.locator('.over text').textContent(), '<b>here</b>');
		assert.equal(await page.locator('.over text b').count(), 0, 'as text, never as a page');
	}
	const where = await ben.locator('.over text').evaluate((text) => {
		const [box, picture] = [text.getBoundingClientRect(), text.closest('svg')!.getBoundingClientRect()];
		return [(box.x - picture.x) / picture.width, (box.y + box.height / 2 - picture.y) / picture.height, box.height / picture.height];
	});
	assert.ok(Math.abs(where[0] - 0.3) < 0.01 && Math.abs(where[1] - 0.7) < 0.02, `${where} is where it was put`);
	await shot('text-put');

	await ana.keyboard.press('e');
	await stroke(ana, [0.2, 0.1, 0.2, 0.3]);
	await Promise.all(both.map((page) => lines(page, 2)));
	assert.deepEqual(await widths(ben), [20], 'only what the eraser crossed');
	await ana.mouse.click(...at(0.32, 0.7));
	await Promise.all(both.map((page) => lines(page, 1)));
	await shot('erased');
	await ana.keyboard.press('ControlOrMeta+z');
	await Promise.all(both.map((page) => lines(page, 2)));
	assert.equal(await ben.locator('.over text').textContent(), '<b>here</b>', 'undo brings back what was erased last');
	await ana.keyboard.press('ControlOrMeta+z');
	await Promise.all(both.map((page) => lines(page, 3)));
	assert.deepEqual((await widths(ben)).sort((a, b) => a - b), [4, 20]);
	await ana.keyboard.press('ControlOrMeta+z');
	await Promise.all(both.map((page) => lines(page, 2)));
	assert.equal(await ben.locator('.over text').count(), 0, 'and then what was put there last');
	await shot('undone');

	await Promise.all(both.map((page) => page.context().close()));
});

test('everyone can draw on a shared screen', async () => {
	const url = link();
	const [ana, ben, cleo] = await Promise.all([join(url, 'Ana'), join(url, 'Ben'), join(url, 'Cleo')]);
	const all = [ana, ben, cleo];
	await Promise.all(all.map((page) => page.locator('.place .name').nth(2).waitFor()));
	await share(ben);
	await Promise.all(all.map((page) => page.locator('.over svg[role=presentation]').waitFor()));
	const wide = (await ana.locator('.over').boundingBox())!.width;
	await click(ana, 'chat');
	await ana.waitForFunction((wide) => document.querySelector('.over')!.clientWidth < wide - 50, wide);
	/** Where a stroke starts and ends in the picture. */
	const ends = (page: Page, n: number) =>
		page.locator('.over g').nth(n).evaluate((g) => {
			const path = g.querySelector('path')!;
			const box = g.closest('svg')!.getBoundingClientRect();
			return [path.getPointAtLength(0), path.getPointAtLength(path.getTotalLength())].flatMap((p) => {
				const at = p.matrixTransform(path.getScreenCTM()!);
				return [(at.x - box.x) / box.width, (at.y - box.y) / box.height];
			});
		});
	const near = (got: number[], want: number[]) =>
		assert.ok(got.every((side, i) => Math.abs(side - want[i]) < 0.01), `${got} is not ${want}`);
	await Promise.all([ana, cleo].map(async (page) => (await click(page, 'draw'), tool(page, 'laser').click())));
	const drag = async (page: Page, [x, y, tx, ty]: number[]) => {
		const box = (await page.locator('.over').boundingBox())!;
		assert.ok(Math.abs(box.width / box.height - 3.2) < 0.02, 'only the picture is drawn on');
		await page.mouse.move(box.x + x * box.width, box.y + y * box.height);
		await page.mouse.down();
		await page.mouse.move(box.x + tx * box.width, box.y + ty * box.height, { steps: 12 });
	};
	await drag(ana, [0.1, 0.2, 0.5, 0.5]);
	// Still held, and everyone sees it.
	await Promise.all(all.map((page) => page.locator('.over g').waitFor({ state: 'attached' })));
	await ana.waitForTimeout(4000);
	for (const page of all) near(await ends(page, 0), [0.1, 0.2, 0.5, 0.5]);
	await ana.mouse.up();
	await drag(cleo, [0.9, 0.1, 0.6, 0.4]);
	await cleo.mouse.up();
	await Promise.all(all.map((page) => page.locator('.over g').nth(1).waitFor({ state: 'attached' })));
	await cleo.waitForTimeout(300);
	for (const page of all) near(await ends(page, 1), [0.9, 0.1, 0.6, 0.4]);
	const colors = await ben.locator('.over path[stroke]').evaluateAll((all) => all.map((path) => path.getAttribute('stroke')));
	assert.equal(new Set(colors).size, 2);
	if (process.env.SHOTS) for (const [i, page] of all.entries()) await page.screenshot({ path: `${process.env.SHOTS}/draw-${i}.png` });
	await ana.keyboard.type('hi');
	assert.equal(await draft(ana), 'hi', 'the message keeps the keyboard');
	await Promise.all(all.map((page) => page.locator('.over g').first().waitFor({ state: 'detached' })));
	await Promise.all(all.map((page) => page.context().close()));
});

for (const sharer of [false, true])
	test(`lines that stay are still there after the line of ${sharer ? 'the sharer' : 'who drew them'} started over`, async () => {
		const url = link();
		const [ana, ben] = sharer ? [await open(url), await join(url, 'Ben')] : [await join(url, 'Ana'), await open(url)];
		/** Whose line starts over, and who draws. */
		const its = sharer ? ana : ben;
		let line: { close(): unknown } | undefined;
		await its.routeWebSocket(/\/rtc/, async (socket) => {
			if (/reconnect=1/.test(socket.url())) return void socket.close();
			if (line) await new Promise((r) => setTimeout(r, 500));
			socket.connectToServer();
			line = socket;
		});
		await its.fill('#name', sharer ? 'Ana' : 'Ben');
		await its.keyboard.press('Enter');
		await its.locator('.bar').waitFor();
		await share(ana);
		await Promise.all([ana, ben].map((page) => page.locator('.over svg[role=presentation]').waitFor()));
		await click(its, 'draw');
		await tool(its, 'pen').click();
		await stroke(its, [0.1, 0.2, 0.4, 0.7]);
		await Promise.all([lines(ana, 1), lines(ben, 1)]);
		// On a screen whose sharer goes, the others' lines are theirs to keep too.
		const drawn = sharer ? 2 : 1;
		if (sharer) {
			await click(ben, 'draw');
			await tool(ben, 'pen').click();
			await stroke(ben, [0.6, 0.2, 0.8, 0.7]);
			await Promise.all([lines(ana, 2), lines(ben, 2)]);
		}
		// Longer than a line that fades.
		await its.waitForTimeout(4200);
		await Promise.all([lines(ana, drawn), lines(ben, drawn)]);
		line!.close();
		await its.locator('.note', { hasText: 'reconnecting' }).waitFor();
		await its.locator('.note', { hasText: 'reconnecting' }).waitFor({ state: 'detached', timeout: 30_000 });
		await Promise.all([ana, ben].map((page) => page.locator('.over svg[role=presentation]').waitFor()));
		await its.waitForTimeout(1500);
		assert.equal(await its.locator('.over g').count(), drawn, 'whoever drew still has the lines');
		assert.equal(await (sharer ? ben : ana).locator('.over g').count(), drawn, 'and so does the other');
		// Gone for real, the sharer takes the lines along, also for another screen soon after.
		await click(ana, 'leave');
		await ben.locator('.over').waitFor({ state: 'detached' });
		await click(ana, 'rejoin');
		await ana.locator('.bar').waitFor();
		await share(ana);
		await ben.locator('.over svg[role=presentation]').waitFor();
		await ben.waitForTimeout(1000);
		assert.equal(await ben.locator('.over g').count(), 0);
		await Promise.all([ana, ben].map((page) => page.context().close()));
	});

test('lines that stay are still seen after our line was lost twice in a row', async () => {
	const url = link();
	const [ana, ben] = await Promise.all([join(url, 'Ana'), join(url, 'Ben')]);
	await share(ana);
	await Promise.all([ana, ben].map((page) => page.locator('.over svg[role=presentation]').waitFor()));
	await click(ana, 'draw');
	await tool(ana, 'pen').click();
	await stroke(ana, [0.1, 0.2, 0.4, 0.7]);
	await Promise.all([lines(ana, 1), lines(ben, 1)]);
	// So that the first loss gets an answer, and only the second comes too soon after one.
	await ben.waitForTimeout(5500);
	const note = ben.locator('.note', { hasText: 'reconnecting' });
	for (let i = 0; i < 2; i++) {
		await lose(ben, true);
		await note.waitFor();
		await lose(ben, false);
		await note.waitFor({ state: 'detached' });
	}
	// Longer than anyone makes us wait for an answer.
	await ben.waitForTimeout(7000);
	assert.equal(await ben.locator('.over g').count(), 1);
	await Promise.all([ana, ben].map((page) => page.context().close()));
});

test('what was wiped while someone was cut off does not come back with them', async () => {
	const url = link();
	const [ana, ben] = [await join(url, 'Ana'), await open(url)];
	let line: { close(): unknown } | undefined;
	await ben.routeWebSocket(/\/rtc/, async (socket) => {
		if (/reconnect=1/.test(socket.url())) return void socket.close();
		// Long enough to wipe the screen meanwhile.
		if (line) await new Promise((r) => setTimeout(r, 3000));
		socket.connectToServer();
		line = socket;
	});
	await ben.fill('#name', 'Ben');
	await ben.keyboard.press('Enter');
	await ben.locator('.bar').waitFor();
	await share(ana);
	await Promise.all([ana, ben].map((page) => page.locator('.over svg[role=presentation]').waitFor()));
	for (const page of [ana, ben]) {
		await click(page, 'draw');
		await tool(page, 'pen').click();
	}
	await stroke(ben, [0.1, 0.2, 0.4, 0.7]);
	await stroke(ana, [0.6, 0.2, 0.8, 0.7]);
	await Promise.all([lines(ana, 2), lines(ben, 2)]);
	line!.close();
	const note = ben.locator('.note', { hasText: 'reconnecting' });
	await note.waitFor();
	await tool(ana, 'clear everything').click();
	await lines(ana, 0);
	await note.waitFor({ state: 'detached', timeout: 30_000 });
	await ben.locator('.over svg[role=presentation]').waitFor();
	// Longer than anyone makes us wait for an answer.
	await ben.waitForTimeout(7000);
	assert.equal(await ana.locator('.over g').count(), 0, 'nothing on the sharer');
	assert.equal(await ben.locator('.over g').count(), 0, 'nor on whoever was away');
	await Promise.all([ana, ben].map((page) => page.context().close()));
});

test('two who start to share at once can both stop, and one of the shares ends by itself', async () => {
	const url = link();
	const pages = await Promise.all([join(url, 'Ana'), join(url, 'Ben')]);
	for (const page of pages) {
		await page.evaluate(() => Object.assign(window, { picking: new Promise((picked) => Object.assign(window, { picked })) }));
		await share(page);
	}
	await Promise.all(pages.map((page) => page.evaluate(() => Reflect.get(window, 'picked')())));
	const stop = (page: Page) => page.getByRole('button', { name: 'stop sharing' });
	// Each has the other's screen, so this is when they have crossed.
	await Promise.all(pages.map((page) => page.locator('button[title="draw on the screen"]').waitFor()));
	for (const page of pages) assert.ok(await stop(page).isVisible(), 'who shares can stop');
	const left = async () => (await Promise.all(pages.map((page) => stop(page).count()))).reduce((a, b) => a + b);
	for (let i = 0; i < 50 && (await left()) > 1; i++) await pages[0].waitForTimeout(100);
	await pages[0].waitForTimeout(2000);
	assert.equal(await left(), 1, 'one of them is left');
	const [winner, loser] = (await stop(pages[0]).count()) ? pages : [pages[1], pages[0]];
	await loser.locator('.note', { hasText: "is sharing already, so yours didn't start." }).waitFor();
	await stop(winner).click();
	await Promise.all(pages.map((page) => page.locator('.over').waitFor({ state: 'detached' })));
	await Promise.all(pages.map((page) => page.context().close()));
});

test('who leaves and comes right back gets the lines and hands again', async () => {
	const url = link();
	const [ana, ben] = [await join(url, 'Ana'), await open(url)];
	await share(ana);
	await ana.locator('.signs button', { hasText: 'hand' }).click();
	await click(ana, 'draw');
	await tool(ana, 'pen').click();
	await stroke(ana, [0.1, 0.2, 0.4, 0.7]);
	const sees = async () => {
		await lines(ben, 1);
		await ben.locator('.place .name', { hasText: 'Ana' }).getByText('hand up').waitFor({ timeout: 3000 });
	};
	await ben.fill('#name', 'Ben');
	await ben.keyboard.press('Enter');
	await sees();
	await click(ben, 'leave');
	await click(ben, 'rejoin');
	await ben.locator('.bar').waitFor();
	await sees();
	await Promise.all([ana, ben].map((page) => page.context().close()));
});

test('alone there is a link to send', async () => {
	const url = link();
	const ana = await join(url, 'Ana');
	const alone = (text: string) => ana.locator('.alone', { hasText: text }).waitFor();
	await alone("you're the only one here");
	await ana.locator('.alone').getByLabel('copy link').click();
	await ana.locator('.alone').getByLabel('copied').waitFor();
	assert.equal(await ana.evaluate(() => navigator.clipboard.readText()), url);
	await ana.setViewportSize({ width: 360, height: 640 });
	await ana.waitForTimeout(700);
	const box = (await ana.locator('.alone').boundingBox())!;
	assert.ok(box.x >= 0 && box.x + box.width <= 360, 'it fits a phone');
	if (process.env.SHOTS) await ana.screenshot({ path: `${process.env.SHOTS}/alone-small.png` });
	await ana.setViewportSize({ width: 1100, height: 600 });
	if (process.env.SHOTS) await ana.screenshot({ path: `${process.env.SHOTS}/alone.png` });
	const ben = await join(url, 'Ben');
	await ana.locator('.alone').waitFor({ state: 'detached' });
	assert.equal(await ben.locator('.alone').count(), 0);
	await click(ben, 'leave');
	await alone('everyone left');
	await ana.locator('.alone').getByLabel('close').click();
	await ana.locator('.alone').waitFor({ state: 'detached' });
	await Promise.all([ana.context().close(), ben.context().close()]);
});

test('a pasted link has a preview that says nothing about the call', async () => {
	const room = randomBytes(8).toString('hex');
	const page = await (await fetch(`${SITE}/r/${room}`)).text();
	const tags = page.match(/<meta (property="og|name="twitter)[^>]*>/g)!;
	assert.ok(tags.length > 4);
	assert.ok(!tags.join().includes(room));
	const picture = await fetch(/og:image" content="([^"]*)"/.exec(page)![1]);
	assert.equal(picture.headers.get('content-type'), 'image/png');
});

test('the page may show the stills of a shared screen', async () => {
	const ana = await open(link());
	const shows = await ana.evaluate(async () => {
		const canvas = document.createElement('canvas');
		const still = await new Promise<Blob | null>((done) => canvas.toBlob(done));
		const picture = Object.assign(new Image(), { src: URL.createObjectURL(still!) });
		return picture.decode().then(() => true, () => false);
	});
	assert.ok(shows);
	await ana.context().close();
});

test('the door hears us', async () => {
	const page = await open(link());
	// Chrome's own microphone beeps once a second.
	await page.getByText('we can hear you').waitFor();
	// A beep is shorter than the time between two looks of waitFor.
	await page.waitForFunction(() => document.querySelector('.meter .lit'));
	if (process.env.SHOTS) await page.screenshot({ path: `${process.env.SHOTS}/check.png` });
	await page.setViewportSize({ width: 375, height: 700 });
	if (process.env.SHOTS) await page.screenshot({ path: `${process.env.SHOTS}/check-phone.png` });
	assert.equal(await page.evaluate(() => document.documentElement.scrollWidth), 375);
	await page.getByRole('button', { name: 'mute', exact: true }).click();
	await page.getByText("you're muted").waitFor();
	assert.equal(await page.locator('.meter').count(), 0);
});

/** A microphone that hums all the time, as if someone never stopped talking. */
const hum = () => {
	navigator.mediaDevices.getUserMedia = async () => {
		const context = new AudioContext();
		const tone = context.createOscillator();
		const out = context.createMediaStreamDestination();
		tone.connect(out);
		tone.start();
		// Chrome may keep it silent until something is pressed.
		addEventListener('keydown', () => context.resume());
		return out.stream;
	};
};

test('talking while muted is said, but only while muted', async () => {
	const page = await open(link());
	await page.addInitScript(hum);
	await page.reload();
	await page.fill('#name', 'ana');
	await page.keyboard.press('Enter');
	await page.locator('.bar').waitFor();
	await page.waitForTimeout(2000);
	assert.equal(await page.getByText("you're muted").count(), 0);
	await click(page, 'mute');
	await page.getByText("you're muted").waitFor();
	if (process.env.SHOTS) await page.screenshot({ path: `${process.env.SHOTS}/unheard.png` });
	await click(page, 'unmute');
	await page.getByText("you're muted").waitFor({ state: 'detached' });
});

test('a message shows above the closed chat, and escape closes one thing at a time', async () => {
	const url = link();
	const [ana, ben] = await Promise.all([join(url, 'ana'), join(url, 'ben')]);
	await click(ben, 'chat');
	await ben.locator('textarea').fill('**lunch** at noon?\nor later');
	await ben.keyboard.press('Enter');
	const plate = ana.locator('.plate');
	await plate.waitFor();
	assert.equal((await plate.innerText()).replace(/\s+/g, ' '), 'ben lunch at noon?');
	assert.equal(await ana.title(), '(1) aerogel');
	if (process.env.SHOTS) await ana.screenshot({ path: `${process.env.SHOTS}/news.png` });
	await ana.setViewportSize({ width: 375, height: 700 });
	if (process.env.SHOTS) await ana.screenshot({ path: `${process.env.SHOTS}/news-phone.png` });
	await ana.waitForFunction(() => document.documentElement.scrollWidth === 375, undefined, { timeout: 2000 });
	await ana.setViewportSize({ width: 1280, height: 720 });
	await plate.waitFor({ state: 'detached' });

	await ben.getByRole('button', { name: 'react' }).click();
	await ben.keyboard.press('Escape');
	assert.equal(await ben.locator('textarea').count(), 1);
	await ben.keyboard.press('Escape');
	await ben.locator('textarea').waitFor({ state: 'detached' });
});

test('original sound changes nothing about the microphone', async () => {
	const url = link();
	const ana = await join(url, 'Ana');
	const ben = await join(url, 'Ben');
	const sent = () =>
		ana.evaluate(() => {
			const peers = Reflect.get(window, 'testPeers') as RTCPeerConnection[];
			const [track] = peers.flatMap((peer) => peer.getSenders()).flatMap(({ track }) => (track?.kind === 'audio' ? [track] : []));
			const { echoCancellation, noiseSuppression, autoGainControl } = track.getSettings();
			return [echoCancellation, noiseSuppression, autoGainControl];
		});
	/** Which sound arrives, once more of it has than `before`. */
	const heard = (before = '') =>
		ben.evaluate(async (before) => {
			for (let tries = 0; tries < 80; tries++) {
				const peers = Reflect.get(window, 'testPeers') as RTCPeerConnection[];
				const stats = (await Promise.all(peers.map((peer) => peer.getStats()))).flatMap((all) => [...all.values()]);
				const sound = stats.find((s) => s.type === 'inbound-rtp' && s.kind === 'audio' && s.packetsReceived > 20 && String(s.ssrc) !== before);
				if (sound) return String(sound.ssrc);
				await new Promise((done) => setTimeout(done, 100));
			}
			throw new Error('nothing heard');
		}, before);
	const voice = await heard();
	assert.deepEqual(await sent(), [true, true, true]);

	const menu = ana.getByLabel('choose microphone and speaker');
	await menu.click();
	if (process.env.SHOTS) await ana.screenshot({ path: `${process.env.SHOTS}/sound-web.png` });
	await ana.locator('.sound', { hasText: 'original sound' }).click();
	await heard(voice);
	assert.deepEqual(await sent(), [false, false, false]);
	await says(ana, 'mute');
	await menu.click();
	await ana.locator('.sound[aria-pressed=true]', { hasText: 'original sound' }).waitFor();
});

test('the door says who is there', async () => {
	const secret = randomBytes(16).toString('hex');
	const url = link(createHash('sha256').update(secret).digest('hex').slice(0, 20));
	const ben = await open(url);
	const says = async (text: string) => {
		// Coming back to the tab looks again.
		await ben.evaluate(() => dispatchEvent(new Event('focus')));
		await ben.locator('.door .inside p', { hasText: text }).waitFor();
	};
	await says("nobody's here yet");
	const top = (await ben.locator('.mirror').boundingBox())!.y;
	const ana = await join(url, 'Ana');
	await ben.waitForTimeout(300);
	await says('1 person is here');
	if (process.env.SHOTS) await ben.screenshot({ path: `${process.env.SHOTS}/door.png` });
	const answer = await fetch(`${SITE}/api/room/${/r\/(\w+)/.exec(url)![1]}`);
	assert.deepEqual(await answer.json(), { here: 1, locked: false, full: false }, 'and nothing else');
	await fetch(`${SITE}/api/host`, {
		method: 'POST',
		headers: { 'content-type': 'application/json' },
		body: JSON.stringify({ host: secret, locked: true })
	});
	await ben.evaluate(() => dispatchEvent(new Event('focus')));
	await ben.locator('.problem', { hasText: 'this call is locked. ask' }).waitFor();
	assert.equal((await ben.locator('.mirror').boundingBox())!.y, top, 'nothing moved');
	await Promise.all([ana.context().close(), ben.context().close()]);
});

test('a full call says so, and takes back who was in it', async () => {
	const room = randomBytes(8).toString('hex');
	await rooms.createRoom({ name: room, maxParticipants: 1 });
	const ana = await join(link(room), 'Ana');
	const ben = await open(link(room));
	await ben.getByText('this call is full').waitFor();
	await ben.fill('#name', 'Ben');
	await ben.keyboard.press('Enter');
	await ben.getByText('try again once someone leaves').waitFor();
	await ana.reload();
	await ana.locator('.mic', { hasText: 'mute' }).waitFor();
	await ana.keyboard.press('Enter');
	await ana.locator('.bar').waitFor();
	await click(ana, 'leave');
	await ben.waitForTimeout(500);
	await ben.keyboard.press('Enter');
	await ben.locator('.bar').waitFor();
	for (const page of [ana, ben]) await page.context().close();
});

test('a space made in the browser is found on the front page, hosted, and opened from its file by a second host', async () => {
	const fresh = async (path: string) => {
		const context = await browser.newContext({ viewport: { width: 1100, height: 700 }, permissions: ['camera', 'microphone', 'clipboard-read', 'clipboard-write'] });
		const page = await context.newPage();
		page.setDefaultTimeout(9000);
		page.on('pageerror', (e) => errors.push(String(e)));
		page.on('dialog', (dialog) => dialog.accept());
		await page.goto(`${SITE}${path}`);
		return page;
	};
	const shot = (page: Page, name: string) => process.env.SHOTS && page.screenshot({ path: `${process.env.SHOTS}/${name}.png` });
	const ask = async (url: string, name: string) => {
		const page = await open(url);
		await page.fill('#name', name);
		await page.locator('button', { hasText: 'ask to join' }).click();
		await page.locator('h1', { hasText: 'waiting to be let in' }).waitFor();
		return page;
	};
	const enter = async (page: Page, name: string) => {
		await page.locator('.mic', { hasText: 'mute' }).waitFor();
		await page.fill('#name', name);
		await page.keyboard.press('Enter');
		await page.locator('.bar').waitFor();
	};

	const ana = await fresh('/');
	await ana.locator('.land.js').waitFor();
	assert.equal(await ana.locator('.yours').count(), 0, 'nobody is bothered who has none');
	await ana.goto(`${SITE}/space`);
	await ana.getByLabel('new space').fill('  chess club ');
	await click(ana, 'make it');
	await ana.locator('input.name').waitFor();
	assert.equal(await ana.inputValue('input.name'), 'chess club');
	// Waiting takes another link, which is asked first.
	await ana.getByLabel('people wait until you let them in').click();
	await ana.locator('input.tick:checked').waitFor();
	await ana.fill('input.name', 'chess');
	await ana.keyboard.press('Enter');
	await ana.getByLabel('copy link').click();
	const url = await ana.evaluate(() => navigator.clipboard.readText());
	const [kept] = await ana.evaluate(() => JSON.parse(localStorage.spaces));
	assert.match(url, /\/r\/w[0-9a-f]{20}#[\w-]{22}$/);
	assert.equal(kept.name, 'chess');
	assert.ok(!url.includes(kept.secret) && !(await ana.title()).includes(kept.secret) && !ana.url().includes(kept.secret));

	// Next week, on the front page: it is there, says who waits, and one press opens it as its host.
	const ben = await ask(url, 'Ben');
	await ana.goto(SITE);
	const row = ana.locator('.yours li', { hasText: 'chess' });
	await row.getByText('1 person waiting').waitFor();
	await shot(ana, 'space-front');
	await row.locator('a.start').click();
	await enter(ana, 'Ana');
	await ana.locator('.note', { hasText: 'Ben is waiting' }).waitFor();
	await click(ana, 'invite');
	await ana.getByLabel('let Ben in', { exact: true }).click();
	await ben.locator('.bar').waitFor();
	await ana.keyboard.press('Escape');

	// Its file says what it is before it is saved, and opens as the same space somewhere else.
	const desk = await ana.context().newPage();
	desk.on('dialog', (dialog) => dialog.accept());
	await desk.goto(`${SITE}/space#${kept.id}`);
	await click(desk, 'save a copy');
	await desk.getByText('whoever has the file can open this room and is its host').waitFor();
	await shot(desk, 'space-save');
	const saved = desk.waitForEvent('download');
	await click(desk, 'save the file');
	const file = await saved;
	assert.equal(file.suggestedFilename(), 'chess.aerogel');
	const text = await readFile(await file.path(), 'utf8');
	const eve = await fresh('/space');
	await eve.locator('input[type=file]').setInputFiles({ name: 'notes.txt', mimeType: 'text/plain', buffer: Buffer.from(text.replace('waits yes', 'waits perhaps')) });
	await eve.locator('.problem', { hasText: "that isn't a saved space" }).waitFor();
	await eve.locator('input[type=file]').setInputFiles({ name: 'big.aerogel', mimeType: 'text/plain', buffer: Buffer.alloc(5_000_000, 'a') });
	await eve.locator('.problem', { hasText: "that isn't a saved space" }).waitFor();
	assert.equal(await eve.evaluate(() => localStorage.spaces), undefined);
	await eve.locator('input[type=file]').setInputFiles({ name: 'chess.aerogel', mimeType: 'application/octet-stream', buffer: Buffer.from(text) });
	await eve.locator('input.name').waitFor();
	assert.equal(await eve.inputValue('input.name'), 'chess');
	await eve.getByLabel('copy link').click();
	assert.equal(await eve.evaluate(() => navigator.clipboard.readText()), url, 'the same link');
	await click(eve, 'start');
	await enter(eve, 'Eve');

	// Two hosts at once: both hear the door, either opens it.
	const dan = await ask(url, 'Dan');
	await ana.locator('.note', { hasText: 'Dan is waiting' }).waitFor();
	await eve.locator('.note', { hasText: 'Dan is waiting' }).waitFor();
	await click(eve, 'invite');
	await eve.getByLabel('let Dan in', { exact: true }).click();
	await dan.locator('.bar').waitFor();
	await ana.locator('.note', { hasText: 'Dan is waiting' }).waitFor({ state: 'detached' });
	// What one locks, the other opens.
	await eve.locator('.rows button', { hasText: 'lock the call' }).click();
	await ana.locator('.bar button', { hasText: 'locked' }).click();
	await click(ana, 'let new people in');
	await ana.keyboard.press('Escape');
	await eve.locator('.bar button', { hasText: 'locked' }).waitFor({ state: 'detached' });
	// Whoever leaves doesn't take the other's lock along.
	await eve.locator('.rows button', { hasText: 'lock the call' }).click();
	await ben.locator('.bar button', { hasText: 'locked' }).waitFor();
	await click(ana, 'leave');
	await ana.locator('h1', { hasText: 'you left' }).waitFor();
	await ben.waitForTimeout(1500);
	assert.equal(await ben.locator('.bar button', { hasText: 'locked' }).count(), 1);
	await click(ana, 'rejoin');
	await ana.locator('.bar').waitFor();
	await click(eve, 'let new people in');
	await ben.locator('.bar button', { hasText: 'locked' }).waitFor({ state: 'detached' });
	await eve.keyboard.press('Escape');
	// Neither makes the other what they already are, and neither keeps the other out.
	await eve.locator('button.name', { hasText: 'Ana' }).click();
	assert.equal(await eve.locator('.menu:popover-open button', { hasText: 'co-host' }).count(), 0);
	await shot(eve, 'space-two-hosts');
	await eve.locator('.menu:popover-open button', { hasText: 'remove Ana' }).click();
	await ana.locator('h1', { hasText: 'you were removed' }).waitFor();
	await ana.getByText("it's your space too").waitFor();
	await click(ana, 'rejoin');
	await ana.locator('.bar button', { hasText: 'locked' }).waitFor();
	await eve.locator('button.name', { hasText: 'Ana' }).waitFor();
	assert.equal(await ana.locator('button.name').count(), 3, 'Ben, Dan and Eve are still in');

	// A file that says it is this space but leads somewhere else is asked about first.
	const fay = await (await browser.newContext()).newPage();
	let asked = '';
	fay.on('dialog', (dialog) => {
		asked = dialog.message();
		void dialog.dismiss();
	});
	await fay.goto(`${SITE}/space`);
	await fay.locator('input[type=file]').setInputFiles({ name: 'chess.aerogel', mimeType: 'text/plain', buffer: Buffer.from(text) });
	await fay.locator('input.name').waitFor();
	await fay.locator('a.back').click();
	await fay.locator('input[type=file]').setInputFiles({ name: 'chess.aerogel', mimeType: 'text/plain', buffer: Buffer.from(text.replace(/secret \w+/, `secret ${'a'.repeat(32)}`)) });
	while (!asked) await fay.waitForTimeout(50);
	assert.match(asked, /^replace chess\?/);
	assert.equal(await fay.evaluate(() => JSON.parse(localStorage.spaces)[0].secret), kept.secret);
	await fay.context().close();

	// Forgotten here, it is still there for whoever has the file.
	await desk.reload();
	await click(desk, 'remove this space');
	await desk.locator('h1', { hasText: 'your spaces' }).waitFor();
	assert.equal(await desk.evaluate(() => localStorage.spaces), '[]');
	await desk.goto(SITE);
	await desk.locator('.land.js').waitFor();
	assert.equal(await desk.locator('.yours').count(), 0);
	await Promise.all([ana, ben, eve, dan].map((page) => page.context().close()));
});

test('the front page leads back to a call, until it is forgotten', async () => {
	const url = link();
	const [ana, ben] = await Promise.all([join(url, 'Ana'), join(url, 'Ben')]);
	await ana.locator('.name', { hasText: 'Ben' }).first().waitFor();
	await click(ana, 'leave');
	await ana.locator('header a').click();
	await ana.locator('summary', { hasText: 'your calls' }).click();
	const back = ana.locator('a', { hasText: 'Ben' });
	await back.getByText('1 person there now').waitFor();
	if (process.env.SHOTS) await ana.screenshot({ path: `${process.env.SHOTS}/recent.png` });
	await back.click();
	await ana.getByText('1 person is here').waitFor();
	assert.equal(ana.url(), url);
	await click(ben, 'leave');
	await ana.goto(SITE);
	await ana.locator('summary').click();
	await back.getByText('just now').waitFor();
	await ana.getByLabel('forget').click();
	await back.waitFor({ state: 'detached' });
	await ana.reload();
	await ana.locator('summary', { hasText: 'have a link?' }).click();
	assert.equal(await back.count(), 0);
	for (const page of [ana, ben]) await page.context().close();
});

test('the screen stays on for as long as the call', async () => {
	const page = await open(link());
	await page.context().grantPermissions(['screen-wake-lock']);
	await page.evaluate(() => {
		const request = navigator.wakeLock.request.bind(navigator.wakeLock);
		navigator.wakeLock.request = async (type) => ((window as any).lock = await request(type));
	});
	const held = (want: boolean) => page.waitForFunction((want) => (window as any).lock?.released === !want, want);
	assert.equal(await page.evaluate(() => (window as any).lock), undefined, 'not at the door');
	await page.fill('#name', 'Ana');
	await page.keyboard.press('Enter');
	await held(true);
	await click(page, 'leave');
	await held(false);
	await page.context().close();
});

test('someone coming in makes a sound for those already there', async () => {
	const url = link();
	const [ana, ben] = [await open(url), await open(url)];
	for (const page of [ana, ben])
		await page.evaluate(() => {
			const play = HTMLAudioElement.prototype.play;
			(window as any).heard = 0;
			HTMLAudioElement.prototype.play = function () {
				if (this.src.includes('join')) (window as any).heard++;
				return play.call(this);
			};
		});
	for (const page of [ana, ben]) {
		await page.fill('#name', 'someone');
		await page.keyboard.press('Enter');
		await page.locator('.bar').waitFor();
	}
	await ana.locator('.place').nth(1).waitFor();
	const heard = (page: Page) => page.evaluate(() => (window as any).heard);
	assert.deepEqual([await heard(ana), await heard(ben)], [1, 0]);
	await Promise.all([ana.context().close(), ben.context().close()]);
});

test('the join button is on the screen, however a phone is held', async () => {
	const page = await open(link());
	for (const [width, height] of [[375, 667], [667, 375], [320, 568], [568, 320]]) {
		await page.setViewportSize({ width, height });
		const box = (await page.locator('.row .main').boundingBox())!;
		assert.ok(box.y >= 0 && box.y + box.height <= height && box.x + box.width <= width, `${width}x${height}`);
	}
	await page.context().close();
});

test('whoever is inside stands on your picture before you join', async () => {
	const url = link();
	const [ana, ben] = await Promise.all([join(url, 'Ana'), join(url, 'Ben')]);
	const page = await open(url);
	await page.locator('.inside', { hasText: '2 people are here' }).waitFor();
	assert.equal(await page.locator('.inside .one').count(), 2);
	await page.waitForTimeout(600);
	const [one, mirror] = await Promise.all(['.one', '.mirror'].map(async (at) => (await page.locator(at).first().boundingBox())!));
	assert.ok(one.y < mirror.y && one.y + one.height >= mirror.y, 'they stand on it');
	await Promise.all([ana, ben, page].map((page) => page.context().close()));
});

test('the chat leaves everyone in sight on a phone', async () => {
	const url = link();
	const [ana, ben] = await Promise.all([join(url, 'Ana'), join(url, 'Ben')]);
	await ana.setViewportSize({ width: 375, height: 700 });
	await click(ana, 'chat');
	await ana.locator('.place .name', { hasText: 'Ben' }).waitFor();
	await ana.waitForTimeout(400);
	const chat = (await ana.locator('aside').boundingBox())!;
	const places = await ana.locator('.place').evaluateAll((all) => all.map((place) => place.getBoundingClientRect().toJSON()));
	assert.equal(places.length, 2);
	assert.ok(places.every(({ bottom, width }) => bottom <= chat.y + 1 && width < 200), 'side by side above it');
	await Promise.all([ana, ben].map((page) => page.context().close()));
});

test('whoever starts a call in the browser can lock it and remove people', async () => {
	const secret = randomBytes(16).toString('hex');
	const room = createHash('sha256').update(secret).digest('hex').slice(0, 20);
	const ana = await open(link(room));
	await ana.evaluate((kept) => localStorage.setItem('hosted', JSON.stringify([kept])), [room, secret]);
	await ana.reload();
	await ana.fill('#name', 'Ana');
	await ana.keyboard.press('Enter');
	await ana.locator('.bar').waitFor();
	const ben = await open(link(room));
	const given = ben.waitForResponse('**/api/token');
	await ben.fill('#name', 'Ben');
	await ben.keyboard.press('Enter');
	const { token: pass } = await (await given).json();
	await ben.locator('.bar').waitFor();
	assert.equal(await ben.locator('.rows button', { hasText: 'lock' }).count(), 0, 'a guest has no lock');
	assert.equal(await ben.locator('button.name').count(), 0, 'nor anyone to remove');

	await click(ana, 'invite');
	await ana.locator('.rows button', { hasText: 'lock the call' }).click();
	await ben.locator('.bar button', { hasText: 'locked' }).waitFor();
	const eve = await open(link(room));
	await eve.fill('#name', 'Eve');
	await eve.keyboard.press('Enter');
	await eve.locator('.problem', { hasText: 'locked' }).waitFor();
	await click(ana, 'let new people in');
	await ana.keyboard.press('Escape');
	await ben.locator('.bar button', { hasText: 'locked' }).waitFor({ state: 'detached' });
	await eve.evaluate(() => dispatchEvent(new Event('focus')));
	await eve.locator('.problem', { hasText: /^$/ }).waitFor({ state: 'attached' });
	await eve.keyboard.press('Enter');
	await eve.locator('.bar').waitFor();
	await ana.locator('button.name', { hasText: 'Eve' }).waitFor();

	await ana.locator('button.name', { hasText: 'Ben' }).click();
	const box = (await ana.locator('.menu:popover-open').boundingBox())!;
	assert.ok(box.x >= 0 && box.y >= 0 && box.y + box.height <= 600, 'the menu is on the screen');
	if (process.env.SHOTS) await ana.screenshot({ path: `${process.env.SHOTS}/remove.png` });
	await ana.locator('.menu:popover-open button', { hasText: 'and lock the call' }).click();
	await ben.locator('h1', { hasText: 'you were removed' }).waitFor();
	await ana.locator('.bar button', { hasText: 'locked' }).waitFor();
	assert.equal(await ana.locator('button.name').count(), 1, 'Eve is still in');

	// Nor is it in the way of someone who was in, and only of them.
	const back = async (page: Page) => {
		await page.locator('.mic', { hasText: 'mute' }).waitFor();
		await page.keyboard.press('Enter');
	};
	await eve.reload();
	await back(eve);
	await eve.locator('.bar').waitFor();
	await ana.locator('button.name', { hasText: 'Eve' }).waitFor();
	const copy = await eve.context().newPage();
	await copy.goto(link(room));
	await back(copy);
	await copy.locator('.problem', { hasText: 'locked' }).waitFor();
	await ben.reload();
	await back(ben);
	await ben.locator('.problem', { hasText: 'you were removed' }).waitFor();
	// Nor for long with the way in they were given before, straight to the call server.
	const sneak = new WebSocket(`ws://localhost:7880/rtc?access_token=${pass}`);
	await new Promise((ok, no) => ((sneak.onmessage = ok), (sneak.onclose = no)));
	const here = async () => (await rooms.listParticipants(room)).length;
	await new Promise((later) => setTimeout(later, 2500));
	assert.equal(await here(), 2, 'they are out again');
	sneak.close();

	// The lock is not in the way of the one who can open it.
	await ana.reload();
	await ana.locator('.mic', { hasText: 'mute' }).waitFor();
	await ana.fill('#name', 'Ana');
	await ana.keyboard.press('Enter');
	await ana.locator('.bar button', { hasText: 'locked' }).waitFor();
	await Promise.all([ana, ben, eve].map((page) => page.context().close()));
});

test('whoever is still picking when someone else starts to share does not share as well', async () => {
	const url = link();
	const [ana, ben] = await Promise.all([join(url, 'Ana'), join(url, 'Ben')]);
	await Promise.all([ana, ben].map((page) => page.locator('.place .name').nth(1).waitFor()));
	await ben.evaluate(() => {
		const gate = new Promise<void>((resolve) => Reflect.set(window, 'releasePicker', resolve));
		navigator.mediaDevices.getDisplayMedia = async () => {
			document.body.dataset.picker = 'open';
			await gate;
			const canvas = Object.assign(document.createElement('canvas'), { width: 1600, height: 500 });
			canvas.getContext('2d')!.fillRect(0, 0, 1600, 500);
			return canvas.captureStream(5);
		};
	});
	await click(ben, 'share');
	await click(ben, 'choose what to show');
	await ben.locator('body[data-picker=open]').waitFor();
	// Ana is faster. A picker can stay open for minutes.
	await share(ana);
	await ben.locator('.over svg[role=presentation]').waitFor();
	await ben.evaluate(() => Reflect.get(window, 'releasePicker')());
	await ben.waitForTimeout(6000);
	const room = url.match(/\/r\/(\w+)/)![1];
	const screens = (await rooms.listParticipants(room)).filter(({ tracks }) => tracks.some(({ source }) => source === TrackSource.SCREEN_SHARE));
	assert.doesNotMatch(await ben.locator('.bar').innerText(), /you're sharing/, 'ben is not told he shares what nobody sees');
	assert.deepEqual(screens.map(({ name }) => name), ['Ana'], 'one screen, the first');
	await Promise.all([ana, ben].map((page) => page.context().close()));
});

test('a share has its sound only if that was asked for', async () => {
	const url = link();
	const [ana, ben] = await Promise.all([join(url, 'Ana'), join(url, 'Ben')]);
	const room = new URL(url).pathname.split('/').at(-1)!;
	const sound = async () => (await rooms.listParticipants(room)).flatMap((p) => p.tracks).find((track) => track.source === TrackSource.SCREEN_SHARE_AUDIO);
	const until = async (test: () => Promise<boolean>) => {
		for (let i = 0; !(await test()); i++, await ana.waitForTimeout(100)) assert.ok(i < 60);
	};
	/** How loud the loudest sound that reaches Ben is. A steady tone is at 0.5, a microphone far lower. */
	const heard = () => ben.evaluate(async () => {
		const peers = Reflect.get(window, 'testPeers') as RTCPeerConnection[];
		const look = async () => {
			const stats = (await Promise.all(peers.map((peer) => peer.getStats()))).flatMap((all) => [...all.values()]);
			return new Map(stats.filter(({ type, kind }) => type === 'inbound-rtp' && kind === 'audio').map((stat) => [stat.id, stat]));
		};
		const before = await look();
		await new Promise((later) => setTimeout(later, 500));
		const now = [...(await look()).values()].filter(({ id }) => before.has(id));
		const levels = now.map((stat) => {
			const was = before.get(stat.id);
			return (stat.totalAudioEnergy - was.totalAudioEnergy) / (stat.totalSamplesDuration - was.totalSamplesDuration);
		});
		return Math.max(0, ...levels.filter((level) => level > 0));
	});
	await share(ana);
	await click(ana, 'stop sharing');
	assert.equal(await sound(), undefined, 'it is off at first');
	await click(ana, 'share');
	if (process.env.SHOTS) await ana.screenshot({ path: `${process.env.SHOTS}/share.png` });
	await ana.keyboard.press('Escape');

	await share(ana, true);
	await until(async () => (await heard()) > 0.3);
	assert.equal((await sound())!.encryption, 1);
	if (process.env.SHOTS) await ana.screenshot({ path: `${process.env.SHOTS}/share-sound.png` });
	await ana.locator('.mic > button:first-child').click();
	assert.ok((await heard()) > 0.3, 'our own mute leaves it alone');
	await ana.getByRole('button', { name: 'mute its sound' }).click();
	await until(async () => (await sound())!.muted);
	await ana.getByRole('button', { name: 'turn its sound on' }).click();
	await until(async () => !(await sound())!.muted);
	await click(ana, 'pause');
	await until(async () => (await sound())!.muted);
	if (process.env.SHOTS) await ana.screenshot({ path: `${process.env.SHOTS}/share-hush.png` });
	await click(ana, 'go on');
	await until(async () => !(await sound())!.muted);
	await click(ana, 'stop sharing');
	await until(async () => !(await sound()));
	await ana.getByRole('button', { name: 'mute its sound' }).waitFor({ state: 'detached' });
	await Promise.all([ana, ben].map((page) => page.context().close()));
});

test('the host stops a share and says who can', async () => {
	const secret = randomBytes(16).toString('hex');
	const room = createHash('sha256').update(secret).digest('hex').slice(0, 20);
	const ana = await open(link(room));
	await ana.evaluate((kept) => localStorage.setItem('hosted', JSON.stringify([kept])), [room, secret]);
	await ana.reload();
	await ana.fill('#name', 'Ana');
	await ana.keyboard.press('Enter');
	await ana.locator('.bar').waitFor();
	const ben = await join(link(room), 'Ben');
	const button = ben.locator('.bar button', { hasText: 'share' });
	await share(ben);
	await click(ana, 'invite');
	const panel = ana.locator('.menu:popover-open');
	await panel.locator('summary').click();
	await panel.locator('button', { hasText: "stop Ben's sharing" }).waitFor();
	if (process.env.SHOTS) await ana.screenshot({ path: `${process.env.SHOTS}/show.png` });
	await panel.locator('button', { hasText: "stop Ben's sharing" }).click();
	const stopped = ben.getByText('the host stopped your sharing.');
	await stopped.waitFor();
	const told = Date.now();
	// The share label changes when the local publication disappears, before SDK cleanup settles.
	await button.and(ben.getByRole('button', { name: 'share', exact: true })).and(ben.locator('.bar button:enabled')).waitFor();
	assert.ok(await button.isEnabled(), 'he can start again');
	// Long enough to be read, and not for the rest of the call.
	await ben.waitForTimeout(told + 6000 - Date.now());
	assert.equal(await stopped.count(), 1);
	await stopped.waitFor({ state: 'detached', timeout: 4000 });
	await panel.locator('button', { hasText: "stop Ben's sharing" }).waitFor({ state: 'detached' });

	await share(ben);
	await panel.locator('button', { hasText: "stop Ben's sharing" }).waitFor();
	const changes: { show: string; status?: number }[] = [];
	const requested = new Map<import('playwright-core').Request, { show: string; status?: number }>();
	ana.on('request', (request) => {
		if (!request.url().endsWith('/api/host') || request.method() !== 'POST') return;
		const { show } = request.postDataJSON();
		if (typeof show !== 'string') return;
		const change = { show };
		requested.set(request, change);
		changes.push(change);
	});
	ana.on('response', (response) => {
		const change = requested.get(response.request());
		if (change) change.status = response.status();
	});
	await panel.getByLabel('only you', { exact: true }).click();
	await ben.locator('.bar button:disabled', { hasText: 'share' }).waitFor();
	await panel.locator('button', { hasText: "stop Ben's sharing" }).waitFor({ state: 'detached' });
	await panel.getByLabel('you and Ben').click();
	try {
		await ben.locator('.bar button:enabled', { hasText: 'share' }).waitFor();
	} catch (failure) {
		// Keep the original assertion. Distinguish a request not sent, stale policy, a
		// missing SFU grant, and an incorrectly disabled local control on the next failure.
		const diagnostic = await Promise.allSettled([
			rooms.listRooms([room]).then(([r]) => {
				const metadata = JSON.parse(r?.metadata || '{}');
				return { show: metadata.show };
			}),
			rooms.listParticipants(room).then((people) => people.map(({ name, identity, permission, tracks }) => ({
				name, identity, sources: permission?.canPublishSources, tracks: tracks.map(({ source }) => source)
			}))),
			panel.locator('summary').allTextContents(),
			ben.locator('.bar button').evaluateAll((buttons) => buttons.map((button) => ({
				text: (button as HTMLButtonElement).innerText, disabled: (button as HTMLButtonElement).disabled, title: (button as HTMLButtonElement).title
			}))),
			ben.locator('.note').allTextContents()
		]);
		console.error('reshare diagnostic', JSON.stringify({ changes, diagnostic }));
		throw failure;
	}
	await panel.locator('summary', { hasText: 'only you and Ben can share' }).waitFor();
	await share(ben);
	await ben.getByRole('button', { name: 'stop sharing', exact: true }).waitFor();
	await Promise.all([ana, ben].map((page) => page.context().close()));
});

test('a restored grant cannot revive a revoked pending screen picker', async () => {
	const secret = randomBytes(16).toString('hex');
	const room = createHash('sha256').update(secret).digest('hex').slice(0, 20);
	const ana = await open(link(room));
	await ana.evaluate((kept) => localStorage.setItem('hosted', JSON.stringify([kept])), [room, secret]);
	await ana.reload();
	await ana.fill('#name', 'Ana');
	await ana.keyboard.press('Enter');
	await ana.locator('.bar').waitFor();
	const ben = await join(link(room), 'Ben');
	try {
		await ben.evaluate(() => {
			const gate = new Promise<void>((resolve) => Reflect.set(window, 'releasePicker', resolve));
			const attempts: string[] = [];
			Reflect.set(window, 'revokedSendAttempts', attempts);
			const observe = (track: MediaStreamTrack | string | null) => {
				if (typeof track !== 'string' && track && track === Reflect.get(window, 'revokedDisplay')) attempts.push(track.id);
			};
			const transceiver = RTCPeerConnection.prototype.addTransceiver;
			RTCPeerConnection.prototype.addTransceiver = function (...args) {
				observe(args[0]);
				return transceiver.apply(this, args);
			};
			const addTrack = RTCPeerConnection.prototype.addTrack;
			RTCPeerConnection.prototype.addTrack = function (...args) {
				observe(args[0]);
				return addTrack.apply(this, args);
			};
			const replaceTrack = RTCRtpSender.prototype.replaceTrack;
			RTCRtpSender.prototype.replaceTrack = function (...args) {
				observe(args[0]);
				return replaceTrack.apply(this, args);
			};
			navigator.mediaDevices.getDisplayMedia = async () => {
				document.body.dataset.picker = 'open';
				await gate;
				const canvas = Object.assign(document.createElement('canvas'), { width: 1600, height: 500 });
				const stream = canvas.captureStream(5);
				canvas.getContext('2d')!.fillRect(0, 0, 1600, 500);
				Reflect.set(window, 'revokedDisplay', stream.getVideoTracks()[0]);
				return stream;
			};
		});
		await click(ben, 'share');
		await click(ben, 'choose what to show');
		await ben.locator('body[data-picker=open]').waitFor();

		await click(ana, 'invite');
		const panel = ana.locator('.menu:popover-open');
		await panel.locator('summary').click();
		await panel.getByLabel('only you', { exact: true }).click();
		await ben.getByText('the host stopped your sharing.').waitFor();
		const restored = ana.waitForResponse((response) => response.url().endsWith('/api/host') && response.request().postDataJSON()?.show && response.status() === 204);
		await panel.getByLabel('you and Ben').click();
		await restored;
		await ben.evaluate(() => Reflect.get(window, 'releasePicker')());
		await ben.waitForFunction(() => Reflect.get(window, 'revokedDisplay')?.readyState === 'ended');
		assert.deepEqual(await ben.evaluate(() => Reflect.get(window, 'revokedSendAttempts')), [], 'revoked capture was never handed to WebRTC');
		await ben.locator('.bar button:enabled').and(ben.getByRole('button', { name: 'share', exact: true })).waitFor();
		const guest = async () => (await rooms.listParticipants(room)).find(({ name }) => name === 'Ben');
		assert.ok((await guest())?.permission?.canPublishSources.includes(TrackSource.SCREEN_SHARE), 'permission really was restored');
		for (let tries = 0; tries < 30 && (await guest())?.tracks.some(({ source }) => source === TrackSource.SCREEN_SHARE); tries++) await new Promise(done => setTimeout(done, 100));
		assert.ok(!(await guest())?.tracks.some(({ source }) => source === TrackSource.SCREEN_SHARE), 'revoked screen is not published');
		await share(ben);
		await ben.getByRole('button', { name: 'stop sharing', exact: true }).waitFor();
	} finally {
		await Promise.all([ana, ben].map((page) => page.context().close()));
	}
});

test('people wait at the door until the host lets them in', async () => {
	const secret = randomBytes(16).toString('hex');
	const room = `w${createHash('sha256').update(secret).digest('hex').slice(0, 20)}`;
	const shot = (page: Page, name: string) => process.env.SHOTS && page.screenshot({ path: `${process.env.SHOTS}/${name}.png` });
	const ask = async (name: string) => {
		const page = await open(link(room));
		await page.fill('#name', name);
		await page.locator('button', { hasText: 'ask to join' }).click();
		await page.locator('h1', { hasText: 'waiting to be let in' }).waitFor();
		return page;
	};
	// Before the host is there.
	const ben = await ask('Ben');
	const ana = await open(link(room));
	await ana.evaluate((kept) => localStorage.setItem('hosted', JSON.stringify([kept])), [room, secret]);
	await ana.reload();
	await ana.fill('#name', 'Ana');
	await ana.keyboard.press('Enter');
	await ana.locator('.note', { hasText: 'Ben is waiting' }).waitFor();
	await shot(ben, 'waiting');
	const eve = await ask('Eve');
	await ana.locator('.note', { hasText: '2 people are waiting' }).waitFor();
	// Something that failed doesn't hide them.
	await click(ana, 'chat');
	for (let i = 0; i < 6; i++) {
		await ana.locator('aside input[type=file]').setInputFiles({ name: `${i}.txt`, mimeType: 'text/plain', buffer: Buffer.from('notes') });
		await click(ana, 'send');
		if (i < 5) await ana.locator('aside .staged').waitFor({ state: 'detached' });
	}
	await ana.locator('.note', { hasText: "couldn't share that file" }).filter({ hasText: '2 people are waiting' }).waitFor({ timeout: 3000 });
	await click(ana, 'chat');
	await click(ana, 'invite');
	await shot(ana, 'waiting-host');
	await ana.getByLabel("don't let Eve in").click();
	await eve.locator('.problem', { hasText: 'the host said not now' }).waitFor();
	await ana.getByLabel('let Ben in', { exact: true }).click();
	await ben.locator('.bar').waitFor();
	await ana.locator('button.name', { hasText: 'Ben' }).waitFor();
	await ana.locator('.who').waitFor({ state: 'detached' });

	// They come back without asking, and others needn't ask once the host says so.
	await ben.reload();
	await ben.locator('.mic', { hasText: 'mute' }).waitFor();
	await ben.locator('button', { hasText: 'ask to join' }).click();
	await ben.locator('.bar').waitFor();
	const dan = await ask('Dan');
	await click(dan, 'stop waiting');
	await dan.locator('h1', { hasText: 'join the call' }).waitFor();
	await dan.keyboard.press('Enter');
	await dan.locator('h1', { hasText: 'waiting to be let in' }).waitFor();
	await ana.getByLabel('people wait until you let them in').uncheck();
	await dan.locator('.bar').waitFor();
	await Promise.all([ana, ben, eve, dan].map((page) => page.context().close()));
});

test('the host sees who waits, also when asking fails once', async () => {
	const secret = randomBytes(16).toString('hex');
	const room = `w${createHash('sha256').update(secret).digest('hex').slice(0, 20)}`;
	const ana = await open(link(room));
	await ana.evaluate((kept) => localStorage.setItem('hosted', JSON.stringify([kept])), [room, secret]);
	await ana.reload();
	await ana.fill('#name', 'Ana');
	await ana.keyboard.press('Enter');
	await ana.locator('.bar').waitFor();
	let failed = 0;
	await ana.route('**/api/host', (route) => (route.request().postDataJSON().queue && !failed++ ? route.abort() : route.continue()));
	const ben = await open(link(room));
	await ben.fill('#name', 'Ben');
	await ben.locator('button', { hasText: 'ask to join' }).click();
	await ana.locator('.note', { hasText: 'Ben is waiting' }).waitFor();
	assert.ok(failed > 1);
	await Promise.all([ana, ben].map((page) => page.context().close()));
});

test('changing the link abandons the previous waiting request', async () => {
	const page = await open(link(`w${randomBytes(8).toString('hex')}`));
	let requests = 0;
	await page.route('**/api/token', async (route) => {
		requests++;
		await route.fulfill({ status: 202, json: { ticket: 'old-ticket' } });
	});
	try {
		await page.fill('#name', 'Ben');
		await page.locator('button', { hasText: 'ask to join' }).click();
		await page.locator('h1', { hasText: 'waiting to be let in' }).waitFor();
		// The fragment changes without reloading the document; the old Call is closed.
		await page.evaluate(() => (location.hash = 'z'.repeat(22)));
		await page.locator('h1', { hasText: 'join the call' }).waitFor();
		const before = requests;
		await page.waitForTimeout(2500);
		assert.equal(requests, before, 'the retired Call must stop polling');
	} finally {
		await page.context().close();
	}
});

test('a co-host lets people in until that is taken back', async () => {
	const secret = randomBytes(16).toString('hex');
	const room = `w${createHash('sha256').update(secret).digest('hex').slice(0, 20)}`;
	const shot = (page: Page, name: string) => process.env.SHOTS && page.screenshot({ path: `${process.env.SHOTS}/${name}.png` });
	const enter = async (name: string) => {
		const page = await open(link(room));
		if (name === 'Ana') {
			await page.evaluate((kept) => localStorage.setItem('hosted', JSON.stringify([kept])), [room, secret]);
			await page.reload();
		}
		await page.fill('#name', name);
		await page.keyboard.press('Enter');
		return page;
	};
	const ana = await enter('Ana');
	await ana.locator('.bar').waitFor();
	const ben = await enter('Ben');
	await click(ana, 'invite');
	await ana.getByLabel('let Ben in', { exact: true }).click();
	await ben.locator('.bar').waitFor();
	await ana.keyboard.press('Escape');
	const menu = async (words: string) => {
		await ana.locator('button.name', { hasText: 'Ben' }).click();
		const row = ana.locator('.menu button', { hasText: words });
		await row.waitFor();
		await shot(ana, `cohost-${words.slice(0, 3).trim()}`);
		await row.click();
	};
	await menu('make Ben a co-host');
	await ben.locator('.note', { hasText: "you're a co-host now" }).waitFor();
	await shot(ben, 'cohost-told');
	const eve = await enter('Eve');
	await ben.locator('.note', { hasText: 'Eve is waiting' }).waitFor();
	await click(ben, 'invite');
	assert.equal(await ben.getByText('lock the call').count(), 0);
	await shot(ben, 'cohost-panel');
	await ben.getByLabel('let Eve in', { exact: true }).click();
	await eve.locator('.bar').waitFor();
	await ben.locator('.who').waitFor({ state: 'detached' });
	assert.equal(await ben.locator('button.name').count(), 0, 'nor remove anyone');
	await menu('Ben is a co-host');
	await ben.getByText("you're a co-host.").waitFor({ state: 'detached' });
	const dan = await enter('Dan');
	await ana.locator('.note', { hasText: 'Dan is waiting' }).waitFor();
	assert.equal(await ben.locator('.who').count(), 0);
	await Promise.all([ana, ben, eve, dan].map((page) => page.context().close()));
});

test('whoever starts a call takes its lock with them', async () => {
	const secret = randomBytes(16).toString('hex');
	const url = link(createHash('sha256').update(secret).digest('hex').slice(0, 20));
	const { room } = /r\/(?<room>\w+)/.exec(url)!.groups!;
	const ana = await open(url);
	await ana.evaluate((kept) => localStorage.setItem('hosted', JSON.stringify([kept])), [room, secret]);
	await ana.reload();
	await ana.fill('#name', 'Ana');
	await ana.keyboard.press('Enter');
	const ben = await join(url, 'Ben');
	await click(ana, 'invite');
	await ana.locator('.rows button', { hasText: 'lock the call' }).click();
	await ana.keyboard.press('Escape');
	await ben.locator('.bar button', { hasText: 'locked' }).waitFor();
	await click(ana, 'leave');
	await ben.locator('.bar button', { hasText: 'locked' }).waitFor({ state: 'detached' });
	await Promise.all([ana, ben].map((page) => page.context().close()));
});

test('a call starts from the front page, and another once it is over', async () => {
	const context = await browser.newContext({ permissions: ['camera', 'microphone', 'clipboard-read', 'clipboard-write'] });
	const page = await context.newPage();
	page.on('pageerror', (e) => errors.push(String(e)));
	page.setDefaultTimeout(9000);
	const enter = async () => {
		await page.locator('.mic', { hasText: 'mute' }).waitFor();
		await page.fill('#name', 'Ana');
		await page.keyboard.press('Enter');
		await page.locator('.rows button', { hasText: 'lock the call' }).waitFor({ state: 'attached' });
		return page.url();
	};
	/** What someone who was here before comes back to, behind one word in the menu. */
	const home = async () => {
		await page.locator('header a').click();
		await page.locator('summary', { hasText: 'your calls' }).click();
	};
	await page.goto(SITE);
	// It can be read before its script runs, but not pressed.
	await page.locator('.land.js').waitFor();
	await page.locator('main a', { hasText: 'start a call' }).first().click();
	const first = await enter();
	await click(page, 'leave');
	await page.locator('h1', { hasText: 'you left' }).waitFor();
	await click(page, 'start a new call');
	assert.notEqual(await enter(), first, 'nobody from the last call walks in');
	await click(page, 'leave');
	await home();
	await page.getByLabel('copy link').click();
	const ours = await page.evaluate(() => navigator.clipboard.readText());
	await page.locator('.ours .go').click();
	assert.equal(await enter(), ours, 'our link lasts');
	await click(page, 'leave');
	await home();
	page.once('dialog', (dialog) => dialog.accept());
	await page.getByLabel('get a new link').click();
	await page.locator('.ours', { hasText: 'you have a new link' }).waitFor();
	await page.locator('.ours .go').click();
	assert.notEqual(await enter(), ours);

	// From someone else's call too.
	await page.goto(link());
	await page.locator('.mic', { hasText: 'mute' }).waitFor();
	await page.fill('#name', 'Ana');
	await page.keyboard.press('Enter');
	await page.locator('.bar').waitFor();
	await click(page, 'leave');
	await click(page, 'start a new call');
	await enter();
	await click(page, 'leave');
	await home();
	await page.locator('h1', { hasText: 'fastest and lightest' }).waitFor();

	const paste = async (text: string) => {
		await page.evaluate((text) => navigator.clipboard.writeText(text), text);
		await page.fill('#link', '');
		await page.focus('#link');
		await page.keyboard.press('ControlOrMeta+v');
	};
	await paste('hello');
	await page.locator('#problem', { hasText: "isn't a call link" }).waitFor();
	await paste(first.split('#')[0]);
	await page.locator('#problem', { hasText: 'the end of that link is missing' }).waitFor();
	await paste(`here you go: ${first}`);
	await page.waitForURL(first);
	await page.locator('.mic', { hasText: 'mute' }).waitFor();

	// The same page says so when the link it was opened with is cut off.
	await page.goto(SITE);
	await page.goto(first.split('#')[0]);
	await page.locator('h1', { hasText: 'this link is cut off' }).waitFor();
	await paste(first);
	await page.locator('.mic', { hasText: 'mute' }).waitFor();
	await context.close();
});

test('the front page turns a page at a time, and a call starts from its menu', async () => {
	const words = await (await fetch(SITE)).text();
	assert.match(words, /<h1[^>]*>the world's fastest and lightest video call platform\.<\/h1>/, 'readable before any script');
	assert.ok(words.includes('releases/latest') && words.includes('og:description" content="a mac app'));

	const context = await browser.newContext({ viewport: { width: 1440, height: 900 } });
	const page = await context.newPage();
	page.on('pageerror', (e) => errors.push(String(e)));
	page.setDefaultTimeout(9000);
	await page.goto(SITE);
	await page.locator('.land.js').waitFor();
	/** Which page fills the window, or -1 between two. */
	const at = async () => {
		await page.waitForTimeout(1300);
		return page.evaluate(() => {
			const tops = [...document.querySelectorAll('.pg')].map((p) => p.getBoundingClientRect().top);
			// Those under it stick where they were.
			const i = tops.findLastIndex((top) => top < innerHeight - 1);
			return Math.abs(tops[i]) < 2 ? i : -1;
		});
	};
	const roll = async (steps: number, by: number) => {
		for (let i = 0; i < steps; i++) {
			await page.mouse.wheel(0, by);
			await page.waitForTimeout(12);
		}
		return at();
	};
	await page.mouse.move(700, 500);
	assert.equal(await roll(1, 100), 0, 'one notch of a wheel is held');
	assert.equal(await roll(25, 40), 1, 'a roll in many small steps turns one page');
	assert.equal(await roll(60, 8), 2);
	assert.equal(await roll(25, -40), 1, 'and back');
	await page.keyboard.press('PageDown');
	assert.equal(await at(), 2);
	for (let i = 0; i < 4; i++) {
		await page.keyboard.press('ArrowDown');
		await page.waitForTimeout(700);
	}
	assert.equal(await at(), 3, 'one slow step after another gets somewhere');
	await page.locator('.hero .btn').first().focus();
	assert.equal(await at(), 0, 'what has the focus can be seen');
	await page.locator('nav a', { hasText: 'guests' }).click();
	assert.equal(await at(), 1);
	assert.equal(await page.locator('nav [aria-current]').innerText(), 'guests');
	await page.locator('button', { hasText: 'send a demo link' }).click();
	assert.equal(await page.locator('.link .who').count(), 4, 'whoever it is sent to comes in');
	await page.locator('nav a', { hasText: 'meetings' }).click();
	assert.equal(await at(), 2);
	await page.locator('.shots button', { hasText: 'two people' }).click();
	await page.locator('.meet .big', { hasText: 'so you see both' }).waitFor();
	await page.locator('.shots .all').click();
	await page.locator('.meet .big', { hasText: 'like the boxes better' }).waitFor();
	await page.locator('button', { hasText: 'ember' }).click();
	assert.equal(await page.locator('.land').evaluate((land) => getComputedStyle(land).getPropertyValue('--base')), '#59302a');

	await page.locator('nav a', { hasText: 'start a call' }).click();
	await page.waitForURL(/\/r\/[a-z0-9]{20}#.{22}$/);
	await page.goBack();
	await page.waitForURL((url) => url.pathname === '/');
	await context.close();

	const calm = await (await browser.newContext({ reducedMotion: 'reduce' })).newPage();
	await calm.goto(SITE);
	await calm.locator('.land.js').waitFor();
	assert.equal(await calm.locator('.shots .play').getAttribute('aria-label'), 'play the demo', 'nothing plays by itself for who asked for less motion');
	await calm.context().close();

	const plain = await (await browser.newContext({ javaScriptEnabled: false })).newPage();
	await plain.goto(SITE);
	await plain.locator('main a', { hasText: 'start a call' }).first().click();
	await plain.locator('noscript p').waitFor();
	await plain.context().close();
});

/** Read-only diagnostics for the real multi-device call if playback stalls. */
function tracePeers() {
	const peers: RTCPeerConnection[] = [];
	Reflect.set(window, 'testPeers', peers);
	const Peer = window.RTCPeerConnection;
	window.RTCPeerConnection = class extends Peer {
		constructor(config?: RTCConfiguration) {
			super(config);
			peers.push(this);
		}
	};
}

async function playbackState(page: Page) {
	return page.evaluate(async () => {
		const peers = (Reflect.get(window, 'testPeers') ?? []) as RTCPeerConnection[];
		return {
			visibility: document.visibilityState,
			videos: [...document.querySelectorAll('video')].map((video) => ({
				mirrored: video.classList.contains('mirrored'), width: video.videoWidth,
				time: video.currentTime, paused: video.paused, ready: video.readyState,
				frames: video.getVideoPlaybackQuality(),
				track: (video.srcObject as MediaStream | null)?.getVideoTracks().map((track) => ({
					enabled: track.enabled, muted: track.muted, ready: track.readyState
				}))
			})),
			peers: await Promise.all(peers.map(async (peer) => {
				const stats = await peer.getStats();
				return {
					state: peer.connectionState,
					transceivers: peer.getTransceivers().filter((t) => t.sender.track?.kind === 'video' || t.receiver.track.kind === 'video').map((t) => ({
						direction: t.currentDirection, send: t.sender.track?.enabled, receive: t.receiver.track.muted,
						encodings: t.sender.getParameters().encodings?.map((e) => ({ rid: e.rid, active: e.active }))
					})),
					media: [...stats.values()].filter((s) => s.kind === 'video' && ['media-source', 'outbound-rtp', 'inbound-rtp'].includes(s.type)).map((s) => ({
						type: s.type, rid: s.rid, codec: stats.get(s.codecId)?.mimeType, fmtp: stats.get(s.codecId)?.sdpFmtpLine,
						frames: s.frames, encoded: s.framesEncoded, sent: s.framesSent, received: s.framesReceived, decoded: s.framesDecoded,
						bytesSent: s.bytesSent, bytesReceived: s.bytesReceived, packetsLost: s.packetsLost, limitation: s.qualityLimitationReason
					}))
				};
			}))
		};
	});
}

test('a camera, microphone and speaker can be picked, before the call and in it', async () => {
	// Chromium's fake device 1 is a Y16 depth camera, unlike a normal color webcam.
	// Its local preview moves but Chrome cannot H.264-encode its frames. Exercise
	// three real color fixtures: I420 (0 and 3) and MJPEG (2), including recovery.
	// https://chromium.googlesource.com/chromium/src/+/refs/tags/144.0.7553.0/media/capture/video/fake_video_capture_device_factory.cc
	const args = ['--mute-audio', '--use-fake-device-for-media-stream=device-count=4', '--use-fake-ui-for-media-stream'];
	const several = await chromium.launch({ channel: 'chrome', args });
	let other: Page | undefined;
	try {
		const context = await several.newContext({ viewport: { width: 1100, height: 700 }, permissions: ['camera', 'microphone'] });
		const url = link();
		const enter = async (page: Page, name: string) => {
			page.setDefaultTimeout(9000);
			page.on('pageerror', (e) => errors.push(String(e)));
			await page.goto(url);
			await page.reload();
			await says(page, 'mute');
			await page.fill('#name', name);
		};
		const page = await context.newPage();
		await page.addInitScript(tracePeers);
		await page.addInitScript(() => {
			const real = navigator.mediaDevices.getUserMedia.bind(navigator.mediaDevices);
			navigator.mediaDevices.getUserMedia = async (wants) => {
				const { video } = wants as { video: MediaTrackConstraints };
				if (video && JSON.stringify(video).includes(String(Reflect.get(window, 'busy')))) throw new DOMException('', 'NotReadableError');
				return real(wants);
			};
		});
		const list = (what: string) => page.locator('.switch', { has: page.getByLabel(`choose ${what}`) });
		const pick = async (what: string, name: string) => {
			await page.getByLabel(`choose ${what}`).click();
			await list(what).locator('.menu button', { hasText: name }).click();
		};
		const picked = async (what: string, name: string) => {
			await list(what).locator('.menu button[aria-pressed=true]', { hasText: name }).waitFor({ state: 'attached' });
		};
		const showing = () =>
			page.evaluate(() => [...document.querySelectorAll('video')].map((v) => (v.srcObject as MediaStream).getVideoTracks()[0].label));

		await enter(page, 'Ana');
		assert.match((await showing())[0], /device_0/);
		await pick('camera', 'device_3');
		await page.waitForFunction(() => /device_3/.test((document.querySelector('video') as any)?.srcObject?.getVideoTracks()[0].label));
		await picked('camera', 'device_3');
		await pick('microphone and speaker', 'Audio Input 2');
		await picked('microphone and speaker', 'Audio Input 2');
		if (process.env.SHOTS) {
			await page.getByLabel('choose microphone and speaker').click();
			await page.screenshot({ path: `${process.env.SHOTS}/devices-door.png` });
			await page.setViewportSize({ width: 375, height: 667 });
			await page.screenshot({ path: `${process.env.SHOTS}/devices-phone.png` });
			await page.setViewportSize({ width: 1100, height: 700 });
			await page.keyboard.press('Escape');
		}

		// Kept once it has switched.
		const second = await page.evaluate(async () =>
			(await navigator.mediaDevices.enumerateDevices()).find((d) => d.label.includes('Audio Input 2'))!.deviceId);
		await page.waitForFunction((id) => JSON.parse(localStorage.devices).audioinput === id, second);
		// Still picked after a reload.
		await enter(page, 'Ana');
		assert.match((await showing())[0], /device_3/);
		await picked('microphone and speaker', 'Audio Input 2');
		await page.keyboard.press('Enter');
		await page.locator('.bar').waitFor();
		// Ben only receives Ana's picture. Give him his own browser, not Ana's four fake
		// devices and saved preferences; Chrome may issue different device IDs per page.
		const watcher = await browser.newContext({ viewport: { width: 1100, height: 700 }, permissions: ['camera', 'microphone'] });
		await watcher.addInitScript(tracePeers);
		const viewer = (other = await watcher.newPage());
		await enter(viewer, 'Ben');
		await viewer.keyboard.press('Enter');
		await viewer.locator('.bar').waitFor();
		const moves = (who: Page, selector: string) =>
			who.waitForFunction((selector) => {
				const video = document.querySelector<HTMLVideoElement>(selector);
				if (!video?.videoWidth) return false;
				const before = Number(video.dataset.at ?? video.currentTime);
				const quality = video.getVideoPlaybackQuality();
				const frames = quality.totalVideoFrames - quality.droppedVideoFrames;
				const seen = Number(video.dataset.frames ?? frames);
				video.dataset.at = String(before);
				video.dataset.frames = String(seen);
				return video.currentTime > before + 0.5 && frames >= seen + 3;
			}, selector);
		await page.bringToFront();
		await moves(page, 'video.mirrored');
		const remoteMoves = async () => {
			// Adaptive video intentionally pauses in a hidden tab. Make this a visible viewer
			// before requiring real rendered frames, also after every publisher device change.
			await viewer.bringToFront();
			await viewer.waitForFunction(() => document.visibilityState === 'visible');
			try {
				await moves(viewer, 'video:not(.mirrored)');
			} catch (e) {
				console.error('device test publisher:', JSON.stringify(await playbackState(page)));
				console.error('device test viewer:', JSON.stringify(await playbackState(viewer)));
				throw e;
			}
		};
		await remoteMoves();
		const again = () => viewer.evaluate(() => document.querySelectorAll('video').forEach((v) => {
			delete v.dataset.at;
			delete v.dataset.frames;
		}));

		await pick('camera', 'device_2');
		await page.waitForFunction(() => /device_2/.test((document.querySelector('video.mirrored') as any)?.srcObject?.getVideoTracks()[0].label));
		await again();
		await remoteMoves();
		await pick('microphone and speaker', 'Audio Output 1');
		await picked('microphone and speaker', 'Audio Output 1');
		await viewer.bringToFront();
		await page.bringToFront();
		if (process.env.SHOTS) {
			await page.getByLabel('choose microphone and speaker').click();
			await page.screenshot({ path: `${process.env.SHOTS}/devices-call.png` });
			await page.keyboard.press('Escape');
		}

		// While it is off, the light stays off, and the new one comes on later.
		await click(page, 'stop camera');
		await pick('camera', 'device_0');
		await page.locator('button', { hasText: 'start camera' }).click();
		await page.waitForFunction(() => /device_0/.test((document.querySelector('video.mirrored') as any)?.srcObject?.getVideoTracks()[0].label));

		// Taken by another program: ours comes back.
		await page.evaluate(async () => {
			const all = await navigator.mediaDevices.enumerateDevices();
			Reflect.set(window, 'busy', all.find((d) => d.label.includes('device_3'))!.deviceId);
		});
		await pick('camera', 'device_3');
		await page.locator('.note', { hasText: "couldn't use that camera" }).waitFor();
		await picked('camera', 'device_0');
		await again();
		await remoteMoves();
	} finally {
		await other?.context().close();
		await several.close();
	}
});

test('a hand is seen by all, also by who comes later, and keeps its place in line', async () => {
	const url = link();
	const [ana, ben] = await Promise.all([join(url, 'Ana'), join(url, 'Ben')]);
	await Promise.all([ana, ben].map((page) => page.locator('.place .name').nth(1).waitFor()));
	const tag = (page: Page, name: string) => page.locator('.place .name', { hasText: name });
	const spot = async () => (await ana.locator('.bar .end').boundingBox())!.x;
	const before = await spot();
	await ana.locator('.signs button', { hasText: 'hand' }).click();
	assert.equal(await spot(), before, 'the bar holds still');
	await tag(ben, 'Ana').getByText('hand up').waitFor();
	assert.equal(await ben.locator('.rank').count(), 0);
	await ben.locator('.bar [role=status]', { hasText: 'Ana raised a hand' }).waitFor({ state: 'attached' });
	const cay = await join(url, 'Cay');
	await tag(cay, 'Ana').getByText('hand up').waitFor();
	await ben.locator('.signs button', { hasText: 'hand' }).click();
	for (const page of [ana, ben, cay]) {
		await tag(page, page === ana ? 'you' : 'Ana').locator('.rank', { hasText: '1' }).waitFor();
		await tag(page, page === ben ? 'you' : 'Ben').locator('.rank', { hasText: '2' }).waitFor();
	}
	if (process.env.SHOTS) await cay.screenshot({ path: `${process.env.SHOTS}/hands.png` });
	await ana.locator('.signs button', { hasText: 'hand' }).click();
	await Promise.all([ben, cay].map((page) => tag(page, 'Ana').getByText('hand up').waitFor({ state: 'detached' })));
	await click(ben, 'leave');
	await tag(cay, 'Ben').waitFor({ state: 'detached' });

	await ana.getByLabel('react').click();
	if (process.env.SHOTS) await ana.screenshot({ path: `${process.env.SHOTS}/react.png` });
	await ana.getByLabel('love it').click();
	await tag(cay, 'Ana').getByText('loves it').waitFor();
	if (process.env.SHOTS) await cay.screenshot({ path: `${process.env.SHOTS}/heart.png` });
	await tag(cay, 'Ana').getByText('loves it').waitFor({ state: 'detached' });
	for (const width of [375, 360, 720]) {
		await ana.setViewportSize({ width, height: 640 });
		const rows = await ana.locator('.buttons button:visible').evaluateAll((all) => new Set(all.map((b) => Math.round(b.getBoundingClientRect().top + b.clientHeight / 2))).size);
		assert.ok(rows <= 2, `${rows} rows of buttons at ${width}`);
		if (process.env.SHOTS) await ana.screenshot({ path: `${process.env.SHOTS}/hand-${width}.png` });
	}
	await Promise.all([ana, ben, cay].map((page) => page.context().close()));
});

test('a raised hand is still seen after our line was lost twice in a row', async () => {
	const url = link();
	const [ana, ben] = await Promise.all([join(url, 'Ana'), join(url, 'Ben')]);
	// Talking with a hand up would take it down, and the fake mic beeps.
	await click(ana, 'mute');
	await ana.locator('.signs button', { hasText: 'hand' }).click();
	const hand = ben.locator('.place .name', { hasText: 'Ana' }).getByText('hand up');
	await hand.waitFor();
	await ben.waitForTimeout(1500);
	const lost = (now: boolean) => lose(ben, now);
	const note = ben.locator('.note', { hasText: 'reconnecting' });
	for (let i = 0; i < 2; i++) {
		await lost(true);
		await note.waitFor();
		await lost(false);
		await note.waitFor({ state: 'detached' });
	}
	// Longer than anyone makes us wait for an answer. Then anything that has everyone looked at again.
	await ben.waitForTimeout(7000);
	await click(ana, 'stop camera');
	await ben.waitForTimeout(1000);
	// She still has it up herself.
	await ana.locator('.place .name', { hasText: 'you' }).getByText('hand up').waitFor();
	assert.equal(await hand.count(), 1);
	await Promise.all([ana, ben].map((page) => page.context().close()));
});

test('a call goes into a calendar with its whole link', async () => {
	const url = link();
	const ana = await join(url, 'Ana');
	await click(ana, 'invite');
	if (process.env.SHOTS) await ana.screenshot({ path: `${process.env.SHOTS}/invite.png` });
	const [file] = await Promise.all([ana.waitForEvent('download'), click(ana, 'add to calendar')]);
	assert.equal(file.suggestedFilename(), 'aerogel-call.ics');
	assert.ok((await readFile(await file.path(), 'utf8')).includes(`\r\nLOCATION:${url}\r\n`));
	assert.equal(await ana.locator('.bar').count(), 1, 'still in the call');
	await ana.context().close();
});

/** GUESTS is the guests example of crates/call, built. They send words as a Mac does. */
test('what a Mac writes down can be read along, and never covers a shared screen', { skip: !process.env.GUESTS }, async () => {
	const room = randomBytes(8).toString('hex');
	const ana = await join(link(room), 'Ana');
	const guests = spawn(process.env.GUESTS!, ['2', '640', '360', room, '--talk=2500', '--words', `--key=${KEY}`]);
	try {
		const words = ana.locator('.words p');
		await words.first().waitFor({ timeout: 20_000 });
		assert.match(await words.first().innerText(), /^(Maya|Theo) \w+/);
		await ana.waitForTimeout(400);
		if (process.env.SHOTS) await ana.screenshot({ path: `${process.env.SHOTS}/words.png` });
		await share(ana);
		await ana.locator('.over').waitFor();
		for (const [width, height] of [[1100, 600], [375, 700]]) {
			await ana.setViewportSize({ width, height });
			await ana.waitForTimeout(400);
			await words.first().waitFor({ timeout: 20_000 });
			const [said, picture, bar] = await Promise.all(['.tile .words', '.over', '.bar'].map(async (at) => (await ana.locator(at).first().boundingBox())!));
			if (process.env.SHOTS) await ana.screenshot({ path: `${process.env.SHOTS}/words-${width}.png` });
			const apart = (a: typeof said, b: typeof said) => a.x + a.width <= b.x || b.x + b.width <= a.x || a.y + a.height <= b.y || b.y + b.height <= a.y;
			assert.ok(apart(said, picture), `the picture at ${width}`);
			assert.ok(apart(said, bar), `the bar at ${width}`);
		}
	} finally {
		guests.kill('SIGINT');
	}
	await ana.context().close();
});

test('whoever has a weak connection is marked, until it is good again', { skip: !process.env.GUESTS }, async () => {
	const room = randomBytes(8).toString('hex');
	const ana = await join(link(room), 'Ana');
	const guest = spawn(process.env.GUESTS!, ['1', '640', '360', room, `--key=${KEY}`]);
	try {
		await ana.waitForFunction(() => [...document.querySelectorAll('video')].filter((video) => video.currentTime > 1).length === 2, null, { timeout: 20_000 });
		assert.equal(await ana.getByText('weak connection').count(), 0);
		// Nothing gets out of a process that is held still.
		guest.kill('SIGSTOP');
		await ana.getByText('weak connection').waitFor({ state: 'attached', timeout: 30_000 });
		if (process.env.SHOTS) await ana.screenshot({ path: `${process.env.SHOTS}/weak.png` });
		guest.kill('SIGCONT');
		await ana.getByText('weak connection').waitFor({ state: 'detached', timeout: 30_000 });
	} finally {
		guest.kill('SIGKILL');
	}
});

/** A Mac in the call whose camera gives its first picture `late` seconds after it is started, as macOS does while it loads its effects. */
async function lateMac(room: string, late: number, more: Record<string, string> = {}) {
	const token = new AccessToken('devkey', 'secret', { identity: 'maya', name: 'Maya' });
	token.addGrant({ roomJoin: true, room });
	const env = { ...process.env, AEROGEL_TOKEN: await token.toJwt(), AEROGEL_KEY: KEY, AEROGEL_NO_AUDIO: '1', AEROGEL_FAKE_MIC: '1', AEROGEL_FAKE_CAMERA: '1', AEROGEL_FAKE_CAMERA_LATE: String(late), ...more };
	const mac = spawn(process.env.HOST!, { env });
	let said = '';
	mac.stdout.on('data', (text) => (said += text));
	return { mac, said: () => said, left: new Promise<number | null>((done) => mac.on('exit', done)) };
}

test('a Mac whose camera is slow to start is in the call as its block at once, and its picture comes when the camera does', { skip: !process.env.HOST }, async () => {
	const room = randomBytes(8).toString('hex');
	const ana = await join(link(room), 'Ana');
	const { mac } = await lateMac(room, 4);
	const began = Date.now();
	try {
		const maya = ana.locator('.tile', { hasText: 'Maya' });
		await maya.and(ana.locator('.off')).waitFor({ timeout: 3500 });
		assert.equal(await maya.locator('video').count(), 0, 'no black picture meanwhile');
		await maya.getByText('muted').waitFor({ state: 'detached' });
		assert.equal(await maya.locator('video').count(), 0, 'heard before it is seen');
		await maya.locator('video').waitFor();
		await ana.waitForFunction(() => [...document.querySelectorAll('.tile')].some((tile) => tile.textContent!.includes('Maya') && tile.querySelector('video')!.videoWidth > 0));
		assert.ok(Date.now() - began >= 3500, 'not before there was a picture');
	} finally {
		mac.kill('SIGINT');
	}
	await ana.context().close();
});

test('a Mac camera turned off before its first picture stays off, and leaving before it ends the call as ever', { skip: !process.env.HOST }, async () => {
	const room = randomBytes(8).toString('hex');
	const ana = await join(link(room), 'Ana');
	const { mac } = await lateMac(room, 3, { AEROGEL_CAMERA_OFF_AFTER: '1.5' });
	try {
		const maya = ana.locator('.tile', { hasText: 'Maya' });
		await maya.and(ana.locator('.off')).waitFor({ timeout: 3500 });
		await ana.waitForTimeout(4500);
		assert.equal(await maya.locator('video').count(), 0);
		assert.equal(await maya.and(ana.locator('.off')).count(), 1);
	} finally {
		mac.kill('SIGINT');
	}
	const gone = await lateMac(randomBytes(8).toString('hex'), 3, { AEROGEL_LEAVE_AFTER: '1.5' });
	assert.equal(await gone.left, 0);
	assert.match(gone.said(), /state Connected[^]*state Ended\(HungUp\)/);
	await ana.context().close();
});

test('a Mac whose line to the server breaks is back as soon as it is, and asks for the pictures it watches anew', { skip: !process.env.HOST }, async () => {
	const room = randomBytes(8).toString('hex');
	const ana = await join(link(room), 'Ana');
	// A way to the server that we can break. Only what is said to it goes this way, sound and pictures don't.
	const lines = new Set<Socket>();
	const way = createServer((from) => {
		const to = connect(7880, '127.0.0.1');
		from.pipe(to).pipe(from);
		for (const [end, other] of [[from, to], [to, from]]) end.on('error', () => {}).on('close', () => other.destroy());
		lines.add(from);
	}).listen(0, '127.0.0.1');
	await new Promise((ready) => way.on('listening', ready));
	const { mac, said } = await lateMac(room, 0, { AEROGEL_URL: `ws://127.0.0.1:${(way.address() as { port: number }).port}` });
	try {
		await ana.waitForFunction(() => [...document.querySelectorAll('.tile')].some((tile) => tile.textContent!.includes('Maya') && tile.querySelector('video')?.videoWidth));
		/** How many whole pictures Ana's camera has made. */
		const whole = () => ana.evaluate(async () => {
			const peers = Reflect.get(window, 'testPeers') as RTCPeerConnection[];
			const sent = (await Promise.all(peers.map((peer) => peer.getStats()))).flatMap((all) => [...all.values()].filter((s) => s.type === 'outbound-rtp' && s.kind === 'video'));
			return sent.reduce((sum, s) => sum + (s.keyFramesEncoded ?? 0), 0);
		});
		// Those that a join asks for are made by then.
		await ana.waitForTimeout(4000);
		const before = await whole();
		const states = () => said().split('\n').filter((line) => line.startsWith('state '));
		assert.deepEqual(states().slice(-1), ['state Connected']);
		const known = states().length;
		for (const line of lines) line.destroy();
		const began = Date.now();
		while (states().length < known + 2 && Date.now() - began < 10_000) await ana.waitForTimeout(20);
		assert.deepEqual(states().slice(known), ['state Reconnecting', 'state Connected']);
		// It used to wait 3 s to see whether the rest breaks too.
		assert.ok(Date.now() - began < 1500, `back after ${Date.now() - began} ms`);
		await ana.waitForTimeout(1000);
		assert.ok((await whole()) > before, 'a whole picture is made for whoever is back');
	} finally {
		mac.kill('SIGINT');
		way.close();
	}
	await ana.context().close();
});

/** The door of someone whose camera answers `late` ms after it is asked for, or `window.late` ms. `window.cameras` are the ones it got. */
async function lateCamera(url: string, late: number) {
	const context = await browser.newContext({ viewport: { width: 1100, height: 600 }, permissions: ['camera', 'microphone'] });
	const page = await context.newPage();
	page.setDefaultTimeout(9000);
	page.on('pageerror', (e) => errors.push(String(e)));
	await page.addInitScript((late) => {
		const real = navigator.mediaDevices.getUserMedia.bind(navigator.mediaDevices);
		const cameras: MediaStreamTrack[] = [];
		Reflect.set(window, 'cameras', cameras);
		navigator.mediaDevices.getUserMedia = async (what) => {
			const wait = Reflect.get(window, 'late') ?? late;
			const stream = await real(what);
			if (!what?.video) return stream;
			await new Promise((later) => setTimeout(later, wait));
			cameras.push(...stream.getVideoTracks());
			return stream;
		};
	}, late);
	await page.goto(url);
	await page.fill('#name', 'Ana');
	return page;
}

test('a camera picked while another one starts is the only one that is sent', async () => {
	const ana = await lateCamera(link(), 3000);
	await ana.locator('video.mirrored').waitFor();
	await ana.keyboard.press('Enter');
	await ana.locator('.bar').waitFor();
	const live = () => ana.evaluate(() => (Reflect.get(window, 'cameras') as MediaStreamTrack[]).map((camera) => camera.readyState).join());
	// The picked one is there first, then last.
	for (const late of [0, 4000]) {
		await click(ana, 'leave');
		await ana.evaluate(() => ((Reflect.get(window, 'cameras') as MediaStreamTrack[]).length = 0, Reflect.deleteProperty(window, 'late')));
		await click(ana, 'rejoin');
		await ana.locator('.bar').waitFor();
		await ana.evaluate((late) => Reflect.set(window, 'late', late), late);
		await ana.getByLabel('choose camera').click();
		await ana.locator('.switch', { has: ana.getByLabel('choose camera') }).locator('.menu button').first().click();
		await ana.waitForTimeout(2 * late + 4000);
		assert.equal((await live()).split(',').filter((state) => state === 'live').length, 1, `${late}: ${await live()}`);
	}
	await ana.context().close();
});

test('a camera that is slow to start holds up neither the microphone nor the join', async () => {
	const url = link();
	const ben = await join(url, 'Ben');
	const ana = await lateCamera(url, 5000);
	const began = Date.now();
	await says(ana, 'mute');
	await ana.keyboard.press('Enter');
	await ana.locator('.bar').waitFor();
	const there = ben.locator('.tile', { hasText: 'Ana' });
	await there.and(ben.locator('.off')).waitFor();
	// Their microphone is in the call: muting it shows at the other end.
	await click(ana, 'mute');
	await there.getByText('muted').waitFor({ state: 'attached' });
	await click(ana, 'unmute');
	await there.getByText('muted').waitFor({ state: 'detached' });
	assert.ok(Date.now() - began < 4000, `all of it before the camera came, took ${Date.now() - began} ms`);
	await ben.waitForFunction(() => [...document.querySelectorAll('.tile')].some((tile) => tile.textContent!.includes('Ana') && (tile.querySelector('video')?.videoWidth ?? 0) > 0));
	await ana.locator('.place video.mirrored').waitFor();

	// Back in with the microphone off, it is off from the start and not only once the camera is there.
	await click(ana, 'mute');
	await click(ana, 'leave');
	await there.waitFor({ state: 'detached' });
	await click(ana, 'rejoin');
	await ana.locator('.bar').waitFor();
	await there.waitFor();
	for (let i = 0; i < 12; i++) {
		assert.equal(await there.getByText('muted').count(), 1, 'never live');
		await ben.waitForTimeout(500);
	}
	await says(ana, 'unmute');

	// Gone before the camera came: it is let go when it does.
	await click(ana, 'leave');
	await click(ana, 'rejoin');
	await ana.locator('.bar').waitFor();
	await click(ana, 'leave');
	await ana.waitForTimeout(6000);
	assert.deepEqual(await ana.evaluate(() => (Reflect.get(window, 'cameras') as MediaStreamTrack[]).map((camera) => camera.readyState)), ['ended', 'ended', 'ended']);
	await ana.context().close();
	await ben.context().close();
});

/** HOST is the headless example of crates/call, built with fake-camera. It records as a Mac does. */
test('a Mac records once everyone said yes, and stops when one takes it back', { skip: !process.env.HOST }, async () => {
	const room = randomBytes(8).toString('hex');
	const shot = async (page: Page, name: string) => process.env.SHOTS && page.screenshot({ path: `${process.env.SHOTS}/${name}.png` });
	const ana = await join(link(room), 'Ana');
	const ben = await join(link(room), 'Ben');
	const token = new AccessToken('devkey', 'secret', { identity: 'maya', name: 'Maya', attributes: { host: '1' } });
	token.addGrant({ roomJoin: true, room });
	const file = path.join(await mkdtemp(path.join(tmpdir(), 'aerogel-')), 'recording.mp4');
	const host = spawn(process.env.HOST!, {
		env: {
			...process.env,
			AEROGEL_TOKEN: await token.toJwt(),
			AEROGEL_KEY: KEY,
			AEROGEL_RECORD: file,
			AEROGEL_NO_AUDIO: '1',
			AEROGEL_FAKE_MIC: '1',
			AEROGEL_FAKE_CAMERA: '1'
		}
	});
	const recorded = new Promise<string>((done) => {
		let said = '';
		host.stdout.on('data', (text) => /^recorded .+\n/m.test((said += text)) && done(said.match(/^recorded .+/m)![0]));
	});
	try {
		const ask = ana.locator('.ask');
		await ask.waitFor({ timeout: 20_000 });
		assert.match(await ask.innerText(), /Maya wants to record this call\s+the picture, the sound and the chat would be saved on Maya's mac/);
		assert.equal(await ana.locator('.recorded').count(), 0, 'the dot waits for our answer');
		await ana.waitForTimeout(400);
		await shot(ana, 'rec-asked');
		await click(ana, "yes, that's fine");
		await ana.locator('.recorded', { hasText: 'Maya is asking to record' }).waitFor();
		await ask.waitFor({ state: 'detached' });

		await ben.setViewportSize({ width: 375, height: 700 });
		await ben.waitForTimeout(400);
		await shot(ben, 'rec-asked-phone');
		assert.equal(await ben.evaluate(() => document.documentElement.scrollWidth), 375);
		assert.ok(!existsSync(file), 'nothing is saved before the last yes');
		const began = Date.now();
		await click(ben, "yes, that's fine");
		for (const page of [ana, ben]) await page.locator('.recorded', { hasText: /0:0\d\s*Maya is recording/ }).waitFor();
		await shot(ben, 'rec-on-phone');
		await click(ana, 'Maya is recording');
		assert.match(await ana.locator('.panel:popover-open').innerText(), /it's saved on Maya's mac, with the chat\.[^]*you\s+said yes/);
		await ana.waitForTimeout(400);
		await shot(ana, 'rec-on');

		// Enough of it to tell from nothing, however soon someone new is in.
		await ana.waitForTimeout(1000);

		// Someone new has to say yes too.
		const theo = await join(link(room), 'Theo');
		await theo.locator('.ask', { hasText: 'Maya is recording this call' }).waitFor();
		await ben.locator('.recorded', { hasText: 'recording is paused' }).waitFor();
		const paused = Date.now();
		await theo.waitForTimeout(400);
		await shot(theo, 'rec-late');
		const pause = Date.now() - paused;
		await theo.context().close();
		await ben.locator('.recorded', { hasText: 'Maya is recording' }).waitFor({ timeout: 20_000 });

		await click(ana, 'take back my yes');
		for (const page of [ana, ben]) await page.locator('.recorded').waitFor({ state: 'detached' });
		assert.equal(await ana.locator('.ask').count(), 0);

		// The movie plays from start to end, with a picture and sound, and without the pause.
		const ms = Number((await recorded).match(/^recorded (\d+) ms None$/)?.[1]);
		assert.ok(ms > 1000 && ms < Date.now() - began - pause, `${ms} ms`);
		const { status, stderr } = spawnSync('ffmpeg', ['-nostdin', '-xerror', '-i', file, '-af', 'volumedetect', '-f', 'null', '-'], { encoding: 'utf8' });
		assert.equal(status, 0, stderr);
		assert.match(stderr, /Video: h264[^]*Audio: aac/);
		const [, minutes, seconds] = stderr.match(/Duration: 00:(\d+):([\d.]+)/)!.map(Number);
		assert.ok(Math.abs(minutes * 60_000 + seconds * 1000 - ms) < 500, `${seconds} s of ${ms} ms`);
		assert.ok(Number(stderr.match(/max_volume: (\S+) dB/)![1]) > -45, 'it has sound');
	} finally {
		host.kill();
	}
	for (const page of [ana, ben]) await page.context().close();
});

test('a file dropped beside the chat does not open in place of the call', async () => {
	const ana = await join(link(), 'Ana');
	const kept = await ana.evaluate(() => {
		const data = new DataTransfer();
		data.items.add(new File(['plan'], 'plan.txt'));
		return ['dragover', 'drop'].map((type) => !document.querySelector('.stage')!.dispatchEvent(new DragEvent(type, { dataTransfer: data, bubbles: true, cancelable: true })));
	});
	assert.deepEqual(kept, [true, true]);
	await ana.context().close();
});

test('what went wrong is not said again after leaving and coming back', async () => {
	const ana = await join(link(), 'Ana');
	await click(ana, 'chat');
	// One more than anyone can offer in a call.
	for (let i = 0; i < 6; i++) {
		await ana.locator('aside input[type=file]').setInputFiles({ name: `${i}.txt`, mimeType: 'text/plain', buffer: Buffer.from('notes') });
		await click(ana, 'send');
		if (i < 5) await ana.locator('aside .staged').waitFor({ state: 'detached' });
	}
	const failed = ana.locator('.note', { hasText: "couldn't share that file" });
	await failed.waitFor();
	await click(ana, 'leave');
	await click(ana, 'rejoin');
	await ana.locator('.bar').waitFor();
	assert.equal(await failed.count(), 0);
	await ana.context().close();
});

test('chat files wait for send and an explicit download, save intact, and expire', async () => {
	const url = link();
	const [ana, ben, eve] = await Promise.all([
		join(url, 'Ana'), join(url, 'Ben'), join(url.replace(/#.*/, `#${'x'.repeat(22)}`), 'Eve')
	]);
	try {
		for (const page of [ana, ben, eve]) await click(page, 'chat');
		const filename = 'workshop-plan.txt';
		const bytes = Buffer.from('Aerogel file sharing\n'.repeat(4096));
		const paperclip = ana.locator('aside input[type=file]');
		await paperclip.setInputFiles({ name: filename, mimeType: 'text/plain', buffer: bytes });
		await ana.locator('aside').getByText(filename, {exact: true}).waitFor();
		assert.equal(await ben.locator('aside').getByText(filename, {exact: true}).count(), 0, 'a draft stays local');
		await ana.locator('aside').getByRole('button', {name: 'send', exact: true}).click();
		await ben.locator('aside').getByText(filename, {exact: true}).waitFor();
		const downloads: string[] = [];
		ben.on('download', (file) => downloads.push(file.suggestedFilename()));
		assert.equal(await ben.locator('aside').getByRole('button', {name: 'save file', exact: true}).count(), 0);
		assert.equal(await eve.locator('aside').getByText(filename, {exact: true}).count(), 0, 'different key cannot read the offer');
		assert.equal(downloads.length, 0, 'nothing is saved on entry or on receiving an offer');
		await ben.locator('aside').getByRole('button', {name: 'download', exact: true}).click();
		const save = ben.locator('aside').getByRole('button', {name: 'save file', exact: true});
		await save.waitFor({ timeout: 30_000 });
		assert.equal(downloads.length, 0, 'requesting bytes does not save automatically');
		const [download] = await Promise.all([ben.waitForEvent('download'), save.click()]);
		assert.equal(download.suggestedFilename(), filename);
		assert.deepEqual(await readFile((await download.path())!), bytes);
		await paperclip.setInputFiles({ name: 'later.txt', mimeType: 'text/plain', buffer: Buffer.from('not yet requested') });
		await ana.locator('aside').getByRole('button', {name: 'send', exact: true}).click();
		await ben.locator('aside').getByText('later.txt', {exact: true}).waitFor();
		await click(ana, 'leave');
		await ben.locator('aside').getByText(/expired|no longer available|left the call/i).waitFor();
		assert.equal(await ben.locator('aside').getByRole('button', {name: 'download', exact: true}).count(), 0);
		assert.equal((downloads.length), 1);
	} finally {
		await Promise.all([ana, ben, eve].map((page) => page.context().close()));
	}
});

test('files go both ways between a Mac and a browser, and a cancelled or left one ends', { skip: !process.env.HOST }, async () => {
	const room = randomBytes(8).toString('hex');
	const folder = await mkdtemp(path.join(tmpdir(), 'aerogel-'));
	const plan = path.join(folder, 'plan.bin');
	const theirs = randomBytes(9 * 1024 * 1024);
	await writeFile(plan, theirs);
	const token = new AccessToken('devkey', 'secret', { identity: 'maya', name: 'Maya' });
	token.addGrant({ roomJoin: true, room });
	const ana = await join(link(room), 'Ana');
	await click(ana, 'chat');
	const host = spawn(process.env.HOST!, {
		env: {
			...process.env, AEROGEL_TOKEN: await token.toJwt(), AEROGEL_KEY: KEY, AEROGEL_OFFER: plan, AEROGEL_FETCH: folder,
			AEROGEL_NO_AUDIO: '1', AEROGEL_FAKE_MIC: '1', AEROGEL_FAKE_CAMERA: '1'
		}
	});
	let said = '';
	host.stdout.on('data', (text) => (said += text));
	const hears = async (what: RegExp) => {
		// Not by the page's clock, as it is closed before the last of these.
		for (let i = 0; i < 300 && !what.test(said); i++) await new Promise((done) => setTimeout(done, 100));
		assert.match(said, what);
	};
	try {
		const chat = ana.locator('aside');
		await chat.getByText('plan.bin', { exact: true }).waitFor({ timeout: 30_000 });
		await chat.getByRole('button', { name: 'download', exact: true }).click();
		await chat.getByRole('button', { name: 'cancel download' }).click();
		await chat.getByRole('button', { name: 'retry' }).click();
		const save = chat.getByRole('button', { name: 'save file' });
		await save.waitFor({ timeout: 60_000 });
		const [download] = await Promise.all([ana.waitForEvent('download'), save.click()]);
		assert.ok(theirs.equals(await readFile((await download.path())!)), 'the browser has what the Mac sent');

		const ours = randomBytes(3 * 1024 * 1024);
		await chat.locator('input[type=file]').setInputFiles({ name: 'ours.bin', mimeType: 'application/octet-stream', buffer: ours });
		await chat.getByRole('button', { name: 'send', exact: true }).click();
		await hears(/^received \S+ 3145728$/m);
		const got = (await readdir(folder)).find((name) => name !== 'plan.bin')!;
		assert.ok(ours.equals(await readFile(path.join(folder, got))), 'the Mac has what the browser sent');
		assert.doesNotMatch(said, /said|file failed/, 'the note for older apps stays out of the chat');
		assert.equal(await chat.getByText('needs the newest aerogel').count(), 0);

		await chat.locator('input[type=file]').setInputFiles({ name: 'big.bin', mimeType: 'application/octet-stream', buffer: randomBytes(10 * 1024 * 1024) });
		await chat.getByRole('button', { name: 'send', exact: true }).click();
		await hears(/"big\.bin"/);
		await ana.context().close();
		await hears(/^file (failed|expired)/m);
		assert.doesNotMatch(said, /^received \S+ 10485760$/m);
	} finally {
		host.kill();
	}
});

test('on a phone, the menu for the rest is closed when drawing is done', async () => {
	const room = link();
	const ana = await join(room, 'Ana');
	const ben = await join(room, 'Ben');
	await share(ana);
	await ben.setViewportSize({ width: 375, height: 700 });
	const more = ben.getByRole('button', { name: 'more', exact: true });
	await more.click();
	await ben.locator('button[title="draw on the screen"]').click();
	if (process.env.SHOTS) await ben.screenshot({ path: `${process.env.SHOTS}/tools-phone.png` });
	await ben.getByRole('button', { name: 'done', exact: true }).click();
	assert.equal(await more.getAttribute('aria-expanded'), 'false', 'it opens again by itself, over the picture');
});

test('our microphone and camera live on when getting in takes long', async () => {
	const ana = await open(link());
	const since = Date.now();
	// What livekit is given before it is connected, it stops after 15 s.
	await ana.routeWebSocket(/\/rtc/, async (socket) => {
		await new Promise((done) => setTimeout(done, since + 16_000 - Date.now()));
		socket.connectToServer();
	});
	await ana.fill('#name', 'Ana');
	const live = () => {
		const peers = Reflect.get(window, 'testPeers') as RTCPeerConnection[];
		const sent = peers.filter((peer) => peer.connectionState === 'connected').flatMap((peer) => peer.getSenders()).flatMap(({ track }) => track ?? []);
		return sent.map((track) => `${track.kind} ${track.readyState}`).sort().join();
	};
	const [bar, failed] = [ana.locator('.bar'), ana.getByText("couldn't get in. try again in a moment.")];
	while (!(await bar.count())) {
		await ana.keyboard.press('Enter');
		await bar.or(failed).waitFor({ timeout: 40_000 });
	}
	for (let i = 0; i < 50 && !(await ana.evaluate(live)).includes('video'); i++) await ana.waitForTimeout(100);
	assert.equal(await ana.evaluate(live), 'audio live,video live');
});

test('a raised hand still arrives after a share that was sent first is stopped', async () => {
	const url = link();
	const ben = await join(url, 'Ben');
	const context = await browser.newContext({ viewport: { width: 1100, height: 600 } });
	const ana = await context.newPage();
	ana.setDefaultTimeout(9000);
	await ana.addInitScript(tracePeers);
	// No camera or mic until later, so that after a new start the share is what gets sent first.
	await ana.addInitScript(() => {
		const get = navigator.mediaDevices.getUserMedia.bind(navigator.mediaDevices);
		navigator.mediaDevices.getUserMedia = (want) => Reflect.get(window, 'plugged') ? get(want) : Promise.reject(new DOMException('', 'NotFoundError'));
	});
	let line: { close(): unknown } | undefined;
	await ana.routeWebSocket(/\/rtc/, async (socket) => {
		if (/reconnect=1/.test(socket.url())) return void socket.close();
		if (line) await new Promise((r) => setTimeout(r, 500));
		socket.connectToServer();
		line = socket;
	});
	await ana.goto(url);
	await ana.fill('#name', 'Ana');
	await ana.keyboard.press('Enter');
	await ana.locator('.bar').waitFor();
	await share(ana);
	await ben.locator('.over svg[role=presentation]').waitFor();
	line!.close();
	// Down, and up again as a new one.
	await ana.waitForTimeout(5000);
	await ben.locator('.over svg[role=presentation]').waitFor();
	await ana.evaluate(() => Reflect.set(window, 'plugged', true));
	await click(ana, 'no camera');
	await ana.locator('.bar button', { hasText: 'stop camera' }).waitFor();
	await ana.waitForTimeout(1000);
	await click(ana, 'stop sharing');
	await ana.waitForTimeout(1000);
	await ana.locator('.signs button', { hasText: 'hand' }).click();
	await ben.locator('.place .name', { hasText: 'Ana' }).getByText('hand up').waitFor({ timeout: 3000 });
	await Promise.all([ana, ben].map((page) => page.context().close()));
});

test('holding a picture back just as another is added leaves the line free for the next offer', async () => {
	const page = await open(link());
	// Run as written: the page itself may load nothing of the kind.
	const code = stripTypeScriptTypes(await readFile(new URL('../src/lib/hold.ts', import.meta.url), 'utf8')).replace(/^export /gm, '');
	const state = await page.evaluate(`(async () => {
		${code}
		const [pc, server] = [new RTCPeerConnection(), new RTCPeerConnection()];
		const { sender } = pc.addTransceiver('video');
		await pc.setLocalDescription();
		await server.setRemoteDescription(pc.localDescription);
		await server.setLocalDescription();
		await pc.setRemoteDescription(server.localDescription);
		// A share, which the server's last answer knows nothing of.
		pc.addTransceiver('video');
		await send({ publisher: { pc, offerLock: { lock: async () => () => {} } } }, new Map([[sender, 'none']])).catch(() => {});
		return pc.signalingState;
	})()`);
	assert.equal(state, 'stable');
	await page.context().close();
});

test('the call goes on in a small window on top, which shows who talks, mutes, leaves and closes with the call', { skip: !process.env.GUESTS }, async () => {
	const room = randomBytes(8).toString('hex');
	const ana = await join(link(room), 'Ana');
	const guests = spawn(process.env.GUESTS!, ['2', '640', '360', room, '--talk=1000', `--key=${KEY}`]);
	const pop = async () => {
		const [small] = await Promise.all([ana.context().waitForEvent('page'), click(ana, 'pop out')]);
		return small;
	};
	try {
		await ana.waitForFunction(() => [...document.querySelectorAll('video')].filter((video) => video.currentTime > 1).length === 3, null, { timeout: 20_000 });
		const small = await pop();
		const talker = small.locator('.name.talking');
		await talker.waitFor({ timeout: 20_000 });
		const first = await talker.innerText();
		assert.match(first, /^(Maya|Theo)$/);
		await small.waitForFunction(() => document.querySelector('video')!.currentTime > 0);
		assert.equal(await small.evaluate(() => getComputedStyle(document.documentElement).backgroundColor), 'rgb(39, 71, 94)', 'our colors are in it');
		await small.locator('.name.talking', { hasNotText: first }).waitFor({ timeout: 20_000 });

		await small.keyboard.press('Tab');
		assert.equal(await small.evaluate(() => document.activeElement?.textContent?.trim()), 'mute');
		await small.keyboard.press('Enter');
		await small.getByRole('button', { name: 'unmute' }).waitFor();
		await says(ana, 'unmute');

		// Closed from the page, and everyone there is as before.
		await Promise.all([small.waitForEvent('close'), click(ana, 'pop out')]);
		assert.equal(await ana.locator('button', { hasText: 'pop out' }).getAttribute('aria-pressed'), 'false');
		const at = await ana.evaluate(() => [...document.querySelectorAll('video')].map((video) => video.currentTime));
		await ana.waitForFunction((at) => [...document.querySelectorAll('video')].every((video, i) => video.currentTime > at[i]), at);

		const again = await pop();
		await Promise.all([again.waitForEvent('close'), again.getByRole('button', { name: 'leave' }).click()]);
		await ana.locator('h1', { hasText: 'you left' }).waitFor();
	} finally {
		guests.kill('SIGINT');
	}
	await ana.context().close();
});

test('the camera of someone alone, off while their line started over, is sent again', async () => {
	const url = link();
	const ana = await open(url);
	let line: { close(): unknown } | undefined;
	await ana.routeWebSocket(/\/rtc/, (socket) => {
		if (/reconnect=1/.test(socket.url())) return void socket.close();
		socket.connectToServer();
		line = socket;
	});
	await ana.fill('#name', 'Ana');
	await ana.keyboard.press('Enter');
	// Nobody watches, so the server has us send nothing.
	await ana.waitForFunction(() => (Reflect.get(window, 'testPeers') as RTCPeerConnection[]).some((peer) => peer.getSenders().some((sender) =>
		sender.track?.kind === 'video' && sender.getParameters().encodings.every((encoding) => !encoding.active))), undefined, { timeout: 20_000 });
	const room = url.match(/\/r\/(\w+)/)![1];
	const sent = async (source: TrackSource) => (await rooms.listParticipants(room).catch(() => [])).flatMap((p) => p.tracks).find((track) => track.source === source)?.sid;
	const until = async (test: () => Promise<boolean>) => {
		for (let i = 0; !(await test()); i++, await ana.waitForTimeout(100)) assert.ok(i < 150, 'the server has no camera from ana');
	};
	await click(ana, 'stop camera');
	const first = await sent(TrackSource.MICROPHONE);
	line!.close();
	await until(async () => ![undefined, first].includes(await sent(TrackSource.MICROPHONE)));
	// One more offer, and what was said of the old camera was laid on the new one.
	await share(ana);
	await until(async () => !!(await sent(TrackSource.SCREEN_SHARE)));
	await click(ana, 'start camera');
	await until(async () => !!(await sent(TrackSource.CAMERA)));
	await ana.context().close();
});
