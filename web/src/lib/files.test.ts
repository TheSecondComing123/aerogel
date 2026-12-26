import test from 'node:test';
import assert from 'node:assert/strict';
import type { ByteStreamReader, Room, TextStreamReader } from 'livekit-client';
import { BYTES, CANCEL, checksum, Files, MAX_FILE, OFFER, parseOffer, parseRequest, readControl, REQUEST, type ChatFile } from './files.ts';

const id = '12345678-1234-1234-1234-123456789abc';
const other = 'aaaaaaaa-1234-1234-1234-123456789abc';
const hash = 'a'.repeat(64);
const offer = { id, name: 'test.txt', size: 3, mime: 'text/plain', sha256: hash };

function reader<T>(info: object, parts: T[]) {
	let started = false, closed = false;
	const mock = {
		info,
		withAbortSignal() { return mock; },
		[Symbol.asyncIterator]() {
			let at = 0;
			return {
				next: async () => { started = true; return at < parts.length ? { value: parts[at++], done: false } : { done: true }; },
				return: async () => { closed = true; return { done: true }; }
			};
		}
	};
	return { mock, get started() { return started; }, get closed() { return closed; } };
}
const text = (value: unknown, enc = 1) => {
	const s = JSON.stringify(value);
	return reader({ encryptionType: enc, size: new TextEncoder().encode(s).length }, [s]);
};

test('rejects invalid sizes, ids, checksums and sanitizes file names', () => {
	assert.deepEqual(parseOffer({ ...offer, name: 'a/b\\c\u0000.txt' })?.name, 'a_b_c_.txt');
	for (const size of [0, -1, MAX_FILE + 1, 1.5, NaN]) assert.equal(parseOffer({ ...offer, size }), undefined);
	assert.equal(parseOffer({ ...offer, name: 'a'.repeat(121) }), undefined);
	assert.equal(parseOffer({ ...offer, sha256: '' }), undefined);
	assert.equal(parseOffer({ ...offer, sha256: 'A'.repeat(64) }), undefined);
	assert.equal(parseOffer({ ...offer, id: id.toUpperCase() }), undefined);
	assert.equal(parseOffer({ ...offer, mime: 'text/plain\n' })?.mime, 'application/octet-stream');
	assert.deepEqual(parseRequest({ id, requestId: other }), { id, requestId: other });
	assert.equal(parseRequest({ id, requestId: 'bad' }), undefined);
});

test('rejects non-GCM and oversized controls without pulling any chunks', async () => {
	for (const info of [{ encryptionType: 0, size: 20 }, { encryptionType: 2, size: 20 }, { encryptionType: 1, size: 99999 }]) {
		const r = reader(info, ['bad']);
		assert.equal(await readControl(r.mock as unknown as TextStreamReader), undefined);
		assert.equal(r.started, false); assert.equal(r.closed, true);
	}
});

function setup() {
	const messages = new Map<string, ChatFile>();
	const sent: { topic: string; payload: { id: string; requestId?: string }; dest?: string[] }[] = [];
	const uploads: { opts: { topic: string; streamId: string; attributes: { offerId: string }; totalSize: number; destinationIdentities: string[] }; bytes: Uint8Array[] }[] = [];
	const room = {
		isE2EEEnabled: true, engine: { e2eeManager: { isDataChannelEncryptionEnabled: true } },
		remoteParticipants: new Map([['a', {}], ['b', {}]]),
		localParticipant: { sendText: async (body: string, opts: { topic: string; destinationIdentities?: string[] }) => {
			sent.push({ topic: opts.topic, payload: JSON.parse(body), dest: opts.destinationIdentities });
		}, streamBytes: async (opts: typeof uploads[number]['opts']) => {
			const upload = { opts, bytes: [] as Uint8Array[] };
			uploads.push(upload);
			return { info: { encryptionType: 1 }, write: async (bytes: Uint8Array) => { upload.bytes.push(bytes); }, close: async () => {} };
		} }
	} as unknown as Room;
	const f = new Files(room, () => true, (file, peer) => messages.set(`${peer}:${file.id}`, file),
		(peer, id, change) => {
			const k = `${peer}:${id}`;
			const before = messages.get(k);
			if (before) messages.set(k, { ...before, ...change });
		});
	return { f, messages, sent, uploads };
}

test('explicit request, sender/request/size binding, SHA-256 verified before received', async () => {
	const { f, messages, sent } = setup();
	const data = new Uint8Array([1, 2, 3]);
	try {
		const incoming = text({ ...offer, sha256: await checksum(data.buffer) });
		await f.control(OFFER, incoming.mock as unknown as TextStreamReader, 'a');
		assert.equal(messages.get('a:' + id)?.state, 'available');
		assert.equal(sent.length, 0);
		const unsolicited = reader({ id: other, size: 3, encryptionType: 1, attributes: { offerId: id } }, [data]);
		await f.bytes(unsolicited.mock as unknown as ByteStreamReader, 'a');
		assert.equal(unsolicited.closed, true); assert.equal(unsolicited.started, false);
		assert.equal(await f.download('a', id), true);
		assert.equal(sent[0].topic, REQUEST); assert.deepEqual(sent[0].dest, ['a']);
		const info = { id: sent[0].payload.requestId, size: 3, encryptionType: 1, attributes: { offerId: id }, topic: BYTES };
		for (const [peer, header] of [['b', info], ['a', { ...info, encryptionType: 0 }], ['a', { ...info, size: 4 }]] as const) {
			const wrong = reader(header, [data]);
			await f.bytes(wrong.mock as unknown as ByteStreamReader, peer);
			assert.equal(wrong.started, false); assert.equal(wrong.closed, true);
		}
		const correct = reader(info, [data]);
		await f.bytes(correct.mock as unknown as ByteStreamReader, 'a');
		assert.equal(messages.get('a:' + id)?.state, 'received');
	} finally { f.stop(); }
});

test('inexact bytes fail the requested offer; cancellation returns to failed', async () => {
	const { f, messages, sent } = setup();
	try {
		await f.control(OFFER, text(offer).mock as unknown as TextStreamReader, 'a');
		await f.download('a', id);
		const info = { id: sent[0].payload.requestId, size: 3, encryptionType: 1, attributes: { offerId: id }, topic: BYTES };
		await f.bytes(reader(info, [new Uint8Array([1, 2, 3])]).mock as unknown as ByteStreamReader, 'a');
		assert.equal(messages.get('a:' + id)?.state, 'failed');
		assert.equal(sent.at(-1)?.topic, CANCEL);
		await f.download('a', id);
		f.cancel('a', id);
		assert.equal(messages.get('a:' + id)?.state, 'failed');
	} finally { f.stop(); }
});

test('sender transmits only on explicit request to requesting participant and does not replay', async () => {
	const { f, sent, uploads } = setup();
	try {
		assert.equal(await f.offer(new File(['abc'], 'test.txt', { type: 'text/plain' })), true);
		assert.equal(uploads.length, 0);
		assert.equal(sent[0].topic, OFFER);
		const request = { id: sent[0].payload.id, requestId: other };
		await f.control(REQUEST, text(request).mock as unknown as TextStreamReader, 'b');
		await new Promise(resolve => setTimeout(resolve, 5));
		assert.equal(uploads.length, 1);
		assert.deepEqual(uploads[0].opts.destinationIdentities, ['b']);
		assert.equal(uploads[0].opts.streamId, other);
		assert.equal(uploads[0].opts.attributes.offerId, request.id);
		assert.equal(uploads[0].opts.totalSize, 3);
		assert.equal(new TextDecoder().decode(uploads[0].bytes[0]), 'abc');
		await f.control(REQUEST, text(request).mock as unknown as TextStreamReader, 'b');
		await new Promise(resolve => setTimeout(resolve, 5));
		assert.equal(uploads.length, 1);
	} finally { f.stop(); }
});

test('departed sender expires outstanding requests', async () => {
	const { f, messages } = setup();
	try {
		await f.control(OFFER, text(offer).mock as unknown as TextStreamReader, 'a');
		await f.download('a', id);
		f.left('a');
		assert.equal(messages.get('a:' + id)?.state, 'expired');
		assert.equal(await f.download('a', id), false);
	} finally { f.stop(); }
});
