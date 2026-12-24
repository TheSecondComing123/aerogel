/** The interactive front page; no media server needed. Run against a web dev or preview server. */
import assert from 'node:assert/strict';
import { test } from 'node:test';
import { chromium, type Page } from 'playwright-core';

const SITE = process.env.SITE ?? 'http://localhost:5173';
const chrome = process.env.CHROME;

async function open(page: Page, part: string) {
	await page.evaluate((part) => scrollTo({ top: document.getElementById(part)!.offsetTop, behavior: 'instant' }), part);
	await page.waitForFunction((part) => Math.abs(window.scrollY - document.getElementById(part)!.offsetTop) < 3, part);
}

test('desktop landing: menu, the conversation, and palette', async () => {
	const browser = await chromium.launch(chrome ? { executablePath: chrome } : { channel: 'chrome' });
	try {
		const page = await browser.newPage({ viewport: { width: 1440, height: 900 } });
		const errors: string[] = [];
		page.on('pageerror', (e) => errors.push(String(e)));
		await page.goto(SITE);
		await page.locator('.land.js').waitFor();
		await page.keyboard.press('Tab');
		assert.equal(await page.evaluate(() => document.activeElement?.textContent?.trim()), 'skip to the page');
		const menu = page.locator('nav details');
		await menu.locator('summary').click();
		assert.equal(await menu.getAttribute('open'), '');
		await page.keyboard.press('Escape');
		assert.equal(await menu.getAttribute('open'), null);
		assert.equal(await menu.locator('summary').evaluate((el) => el === document.activeElement), true);

		await page.locator('nav a[href="#meetings"]').click();
		await page.waitForFunction(() => document.querySelector('nav')?.classList.contains('night'));
		await page.waitForFunction(() => document.querySelector('nav a[href="#meetings"]')?.getAttribute('aria-current') === 'true');
		await page.getByRole('button', { name: 'pause the demo' }).click();
		await page.getByRole('button', { name: 'two people' }).click();
		assert.equal(await page.getByRole('button', { name: 'play the demo' }).count(), 1, 'manual shot does not unpause');
		await open(page, 'themes');
		await page.getByRole('button', { name: 'moss' }).click();
		assert.equal(await page.getByRole('button', { name: 'moss' }).getAttribute('aria-pressed'), 'true');
		await page.waitForFunction(() => document.querySelector('.land')?.getAttribute('style')?.includes('#c3e07f'));
		assert.deepEqual(errors, []);
		await page.close();
	} finally {
		await browser.close();
	}
});

test('small screens: natural scrolling, a demo guest, drawing and clearing', async () => {
	const browser = await chromium.launch(chrome ? { executablePath: chrome } : { channel: 'chrome' });
	try {
		for (const width of [320, 390, 820]) {
			const page = await browser.newPage({ viewport: { width, height: 568 }, reducedMotion: 'reduce' });
			const errors: string[] = [];
			page.on('pageerror', (e) => errors.push(String(e)));
			await page.goto(SITE);
			await page.locator('.land.js').waitFor();
			assert.equal(await page.locator('nav > .btn').evaluate((el) => el.getBoundingClientRect().right <= innerWidth), true);
			assert.equal(await page.evaluate(() => document.documentElement.scrollWidth), width);
			await open(page, 'guests');
			await page.getByRole('button', { name: 'send a demo link' }).click();
			assert.equal(await page.locator('.pg.link .who.fresh').count(), 1);
			await open(page, 'drawing');
			const canvas = page.locator('.pg.draw .canvas');
			await canvas.scrollIntoViewIfNeeded();
			const box = (await canvas.boundingBox())!;
			await page.mouse.move(box.x + box.width / 3, box.y + box.height / 3);
			await page.mouse.down();
			await page.mouse.move(box.x + box.width / 2, box.y + box.height / 2, { steps: 8 });
			await page.mouse.up();
			assert.equal(await canvas.locator('polyline').count(), 1);
			await page.getByRole('button', { name: 'clear your marks' }).click();
			assert.equal(await canvas.locator('polyline').count(), 0);
			const y = await page.evaluate(() => scrollY);
			await page.waitForTimeout(400);
			assert.equal(await page.evaluate(() => scrollY), y, 'no scroll-position rewrite');
			assert.deepEqual(errors, []);
			await page.close();
		}
	} finally {
		await browser.close();
	}
});
