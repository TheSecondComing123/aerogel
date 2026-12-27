import assert from 'node:assert/strict';
import { test } from 'node:test';
import type { Room } from 'livekit-client';
import { parseAsk, Glimpse, Glimpses } from './glimpse.ts';

const track = {} as MediaStreamTrack;

/** Two sides without a call between them. */
function pair(pages: () => Uint8Array<ArrayBuffer>, answers = true) {
	const glimpse = new Glimpse(async () => pages()), glimpses = new Glimpses();
	const asked: number[] = [];
	const room = { localParticipant: { sendText: async (text: string) => {
		const ask = parseAsk(JSON.parse(text))!;
		asked.push(ask.at);
		const piece = answers && await glimpse.piece(ask, track);
		if (!piece) return;
		const { n, at, size, bytes } = piece;
		setTimeout(() => glimpses.take({
			info: { size: bytes.length || undefined, encryptionType: 1, attributes: { id: ask.id, n: `${n}`, at: `${at}`, size: `${size}` } },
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

test('a page that stays the same is not sent again, a new one is', async () => {
	let page = new Uint8Array(5_000).fill(1), looks = 0;
	const { room, glimpses } = pair(() => { if (++looks === 3) page = new Uint8Array(5_000).fill(2); return page; });
	const shown: Blob[] = [];
	await glimpses.watch(room, 'ann', 'screen', () => shown.length < 2, (picture) => shown.push(picture));
	const first = await Promise.all(shown.map(async (picture) => new Uint8Array(await picture.arrayBuffer())[0]));
	assert.deepEqual([first, looks], [[1, 2], 3]);
});

test('only what makes sense is answered', () => {
	const ask = { id: 'a', n: 1, at: 0, most: 4096 };
	assert.deepEqual(parseAsk(ask), ask);
	for (const bad of [null, 'a', {}, { ...ask, n: -1 }, { ...ask, at: 1.5 }, { ...ask, id: 'a'.repeat(65) }, { ...ask, at: 1e9 }, { ...ask, most: 0 }, { ...ask, most: 1e9 }])
		assert.equal(parseAsk(bad), undefined);
});
