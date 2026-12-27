import assert from 'node:assert/strict';
import { test } from 'node:test';
import type { Room } from 'livekit-client';
import { parseAsk, Glimpse, Glimpses } from './glimpse.ts';

const track = {} as MediaStreamTrack;

/** Two sides without a call between them. */
function pair(pages: (longest: number) => Uint8Array<ArrayBuffer>, answers = true) {
	const glimpse = new Glimpse(() => ({ draw: async ([longest]) => pages(longest), stop() {} })), glimpses = new Glimpses();
	const asked: number[] = [];
	const room = { localParticipant: { sendText: async (text: string) => {
		const ask = parseAsk(JSON.parse(text))!;
		asked.push(ask.at);
		const piece = answers && await glimpse.piece(ask, track, 'ben');
		if (!piece) return;
		const { n, at, size, fine, bytes } = piece;
		setTimeout(() => glimpses.take({
			info: { size: bytes.length || undefined, encryptionType: 1, attributes: { id: ask.id, n: `${n}`, at: `${at}`, size: `${size}`, fine: fine ? '1' : '' } },
			withAbortSignal: async function* () { if (bytes.length) yield bytes; }
		} as never, 'ann'));
	} } } as unknown as Room;
	return { room, glimpses, asked };
}

test('a glimpse comes in pieces and is put together as it was', async () => {
	const page = crypto.getRandomValues(new Uint8Array(10_000));
	const { room, glimpses, asked } = pair(() => page);
	const shown: Blob[] = [];
	await glimpses.watch(room, 'ann', 'screen', () => !shown.length, (picture) => shown.push(picture));
	assert.deepEqual(new Uint8Array(await shown[0].arrayBuffer()), page);
	assert.deepEqual(asked, [0, 4096]);
});

test('a page that stays gets better once, and a new one comes quickly again', async () => {
	let page = 1;
	const { room, glimpses } = pair((longest) => new Uint8Array(longest > 1280 ? 9_000 : 5_000).fill(page));
	const shown: Blob[] = [];
	const watching = glimpses.watch(room, 'ann', 'screen', () => shown.length < 3, (picture) => shown.push(picture));
	setTimeout(() => (page = 2), 2_500);
	await watching;
	assert.deepEqual(await Promise.all(shown.map(async (picture) => [picture.size, new Uint8Array(await picture.arrayBuffer())[0]])), [[5_000, 1], [9_000, 1], [5_000, 2]]);
});

test('a page that changes takes the place of a better one of the last', async () => {
	let page = 1;
	const glimpse = new Glimpse(() => ({ draw: async ([longest]) => new Uint8Array(longest > 1280 ? 9_000 : 5_000).fill(page), stop() {} }));
	const ask = { id: 'screen', n: 0, at: 0, most: 4096, fine: false };
	await glimpse.piece(ask, track, 'ben');
	const better = await glimpse.piece({ ...ask, n: 1, fine: true }, track, 'ben');
	assert.deepEqual([better?.fine, better?.size], [true, 9_000]);
	page = 2;
	await new Promise((go) => setTimeout(go, 600));
	const next = await glimpse.piece({ ...ask, n: 1, at: 4096, fine: true }, track, 'ben');
	assert.deepEqual([next?.n, next?.at, next?.fine, next?.bytes[0]], [2, 0, false, 2]);
	glimpse.stop();
});

const by = (what: Map<MediaStreamTrack, number>) => new Glimpse((track) => ({ draw: async () => new Uint8Array(9_000).fill(what.get(track)!), stop() {} }));
const first = { id: 'screen', n: 0, at: 0, most: 4096, fine: false };

test('nothing of a screen is left once it is paused or another is shared', async () => {
	const still = {} as MediaStreamTrack, glimpse = by(new Map([[track, 1], [still, 2]]));
	const live = await glimpse.piece(first, track, 'ben');
	for (const ask of [{ ...first, at: 1 }, { ...first, n: live!.n, at: 4096 }, { ...first, n: live!.n, at: 4096, fine: true }])
		assert.equal((await glimpse.piece(ask, still, 'ben'))?.bytes[0], 2);
	// Asked for before the pause, drawn after it.
	const [late, next] = await Promise.all([glimpse.piece(first, track, 'cy'), glimpse.piece(first, still, 'ben')]);
	assert.deepEqual([late?.bytes[0], next?.bytes[0]], [1, 2]);
	glimpse.stop();
});

test('a slower one gets all of a picture while another already has the next', async () => {
	const pages = new Map([[track, 1]]), glimpse = by(pages);
	const { n } = (await glimpse.piece(first, track, 'ben'))!;
	pages.set(track, 2);
	await new Promise((go) => setTimeout(go, 300));
	assert.equal((await glimpse.piece(first, track, 'cy'))?.bytes[0], 2);
	const rest = await glimpse.piece({ ...first, n, at: 4096 }, track, 'ben');
	assert.deepEqual([rest?.n, rest?.at, rest?.bytes[0]], [n, 4096, 1]);
	glimpse.stop();
});

test('only what makes sense is answered', () => {
	const ask = { id: 'a', n: 1, at: 0, most: 4096, fine: false };
	assert.deepEqual(parseAsk(ask), ask);
	for (const bad of [null, 'a', {}, { ...ask, n: -1 }, { ...ask, at: 1.5 }, { ...ask, id: 'a'.repeat(65) }, { ...ask, at: 1e9 }, { ...ask, most: 0 }, { ...ask, most: 1e9 }, { ...ask, fine: 1 }])
		assert.equal(parseAsk(bad), undefined);
});
