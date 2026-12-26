import { CHAT } from './wire.ts';
import type { ByteStreamReader, Room, TextStreamReader } from 'livekit-client';

export const OFFER = 'file-offer';
export const REQUEST = 'file-request';
export const CANCEL = 'file-cancel';
export const BYTES = 'file-bytes';
/** Marks a chat message only meant for apps that don't know about files. The others drop it. */
export const NOTE = 'file';
export const MAX_FILE = 10 * 1024 * 1024;
const MAX_TOTAL = 2 * MAX_FILE;
const MAX_FILES = 5;
const WAIT = 120_000;
const MAX_TEXT = 1024;

type Offer = { id: string; name: string; size: number; mime: string; sha256: string };
type Request = { id: string; requestId: string };
export type ChatFile = Omit<Offer, 'mime' | 'sha256'> & {
	state: 'available' | 'receiving' | 'received' | 'failed' | 'expired' | 'sent';
	progress?: number;
};
const uuid = (value: unknown): value is string => typeof value === 'string' && /^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/.test(value);
export function fileName(value: unknown) {
	if (typeof value !== 'string') return;
	const name = value.replace(/[\\/:\p{Cc}\p{Cf}\p{Zl}\p{Zp}\p{Surrogate}]/gu, '_').trim();
	if (!name || name.length > 120 || name === '.' || name === '..') return;
	return name;
}
export function parseOffer(value: unknown): Offer | undefined {
	if (!value || typeof value !== 'object') return;
	const { id, name, size, mime, sha256 } = value as Partial<Offer>;
	const clean = fileName(name);
	if (!uuid(id) || !clean || typeof size !== 'number' || !Number.isSafeInteger(size) || size < 1 || size > MAX_FILE) return;
	if (typeof sha256 !== 'string' || !/^[0-9a-f]{64}$/.test(sha256)) return;
	return { id, name: clean, size, sha256, mime: typeof mime === 'string' && mime.length <= 120 && /^[\w.+-]+\/[\w.+-]+$/.test(mime) ? mime : 'application/octet-stream' };
}
export function parseRequest(value: unknown): Request | undefined {
	if (!value || typeof value !== 'object') return;
	const { id, requestId } = value as Partial<Request>;
	if (uuid(id) && uuid(requestId)) return { id, requestId };
}
export async function reject(reader: TextStreamReader | ByteStreamReader) {
	await reader[Symbol.asyncIterator]().return().catch(() => {});
}
export async function readControl(reader: TextStreamReader): Promise<unknown> {
	const size = reader.info.size;
	if (reader.info.encryptionType !== 1 || !Number.isSafeInteger(size) || size! < 1 || size! > MAX_TEXT) return reject(reader);
	try {
		let text = '', used = 0;
		for await (const part of reader.withAbortSignal(AbortSignal.timeout(10_000))) {
			used += Math.max(1, new TextEncoder().encode(part).length);
			if (used > MAX_TEXT || text.length + part.length > MAX_TEXT) return;
			text += part;
		}
		return JSON.parse(text);
	} catch { return; }
}
type Transfer = Request & { peer: string; controller: AbortController; timer: ReturnType<typeof setTimeout> };
const transfer = (request: Request, peer: string): Transfer => {
	const controller = new AbortController();
	return { ...request, peer, controller, timer: setTimeout(() => controller.abort(), WAIT) };
};
const same = (x: Transfer | undefined, request: Request, peer: string) => x?.peer === peer && x.id === request.id && x.requestId === request.requestId;
const clear = (x: Transfer) => { clearTimeout(x.timer); x.controller.abort(); };
const key = (id: string, peer = '') => peer + ':' + id;
export async function checksum(bytes: ArrayBuffer) {
	return [...new Uint8Array(await crypto.subtle.digest('SHA-256', bytes))].map(b => b.toString(16).padStart(2, '0')).join('');
}

/** Private, per-visit, bounded transfer state. Never fetches a server or auto-saves. */
export class Files {
	#local = new Map<string, { offer: Offer; file: File }>();
	#remote = new Map<string, Offer>();
	#received = new Map<string, Blob>();
	#incoming?: Transfer;
	#outgoing?: Transfer;
	#readerTask?: Transfer;
	#closed = false;
	#offering = false;
	#controls = 0;
	#served = new Set<string>();
	private room: Room;
	private current: () => boolean;
	private add: (file: ChatFile, peer?: string) => void;
	private change: (peer: string | undefined, id: string, change: Partial<ChatFile>) => void;
	constructor(room: Room, current: () => boolean,
		add: (file: ChatFile, peer?: string) => void,
		change: (peer: string | undefined, id: string, change: Partial<ChatFile>) => void) {
		this.room = room; this.current = current; this.add = add; this.change = change;
	}
	get active() { return !this.#closed && this.current() && this.room.isE2EEEnabled && this.room.engine.e2eeManager?.isDataChannelEncryptionEnabled === true; }
	#present(peer: string) { return this.active && this.room.remoteParticipants.has(peer); }
	#send(topic: string, value: Offer | Request, peer?: string) {
		if (!this.active || peer && !this.#present(peer)) return Promise.reject(new Error('call unavailable'));
		return this.room.localParticipant.sendText(JSON.stringify(value), { topic, destinationIdentities: peer ? [peer] : undefined, compress: false });
	}
	async offer(file: File) {
		if (!this.active || this.#offering || !fileName(file.name) || file.size < 1 || file.size > MAX_FILE ||
			this.#local.size >= MAX_FILES || [...this.#local.values()].reduce((sum, item) => sum + item.file.size, file.size) > MAX_TOTAL) return false;
		this.#offering = true;
		const id = crypto.randomUUID();
		try {
			const sha256 = await checksum(await file.arrayBuffer());
			if (!this.active) return false;
			const offer = parseOffer({ id, name: file.name, size: file.size, mime: file.type, sha256 })!;
			this.#local.set(id, { file, offer });
			await this.#send(OFFER, offer);
			await this.room.localParticipant.sendText(`sent a file that needs the newest aerogel: ${offer.name}`, { topic: CHAT, attributes: { [NOTE]: id } }).catch(() => {});
			if (!this.active) return false;
			this.add({ id, name: offer.name, size: offer.size, state: 'sent' });
			return true;
		} catch {
			this.#local.delete(id);
			return false;
		} finally { this.#offering = false; }
	}
	async control(topic: string, reader: TextStreamReader, peer: string) {
		if (!this.#present(peer) || this.#controls >= 24) return reject(reader);
		this.#controls++;
		let value: unknown;
		try { value = await readControl(reader); }
		finally { this.#controls--; }
		if (!this.#present(peer)) return;
		if (topic === OFFER) {
			const offer = parseOffer(value);
			if (!offer || this.#remote.has(key(offer.id, peer)) || this.#remote.size >= 100) return;
			const theirs = [...this.#remote].filter(([k, item]) => k === key(item.id, peer));
			if (theirs.length >= MAX_FILES || theirs.reduce((sum, [, item]) => sum + item.size, offer.size) > MAX_TOTAL) return;
			this.#remote.set(key(offer.id, peer), offer);
			this.add({ id: offer.id, name: offer.name, size: offer.size, state: 'available' }, peer);
			return;
		}
		const request = parseRequest(value);
		if (!request) return;
		if (topic === CANCEL) {
			if (same(this.#incoming, request, peer)) this.#finish(this.#incoming!, 'failed');
			if (same(this.#outgoing, request, peer)) clear(this.#outgoing!);
		} else if (topic === REQUEST) {
			const local = this.#local.get(request.id);
			const seen = key(request.requestId, peer);
			if (this.#served.has(seen)) return;
			this.#served.add(seen);
			if (this.#served.size > 256) this.#served.delete(this.#served.values().next().value!);
			if (!local || this.#outgoing) {
				void this.#send(CANCEL, request, peer).catch(() => {});
				return;
			}
			void this.#upload(request, peer, local);
		}
	}
	async #upload(request: Request, peer: string, local: { file: File; offer: Offer }) {
		const x = this.#outgoing = transfer(request, peer);
		const live = () => this.#present(peer) && this.#outgoing === x && !x.controller.signal.aborted;
		x.controller.signal.addEventListener('abort', () => {
			void this.#send(CANCEL, request, peer).catch(() => {});
		}, { once: true });
		let writer: Awaited<ReturnType<Room['localParticipant']['streamBytes']>> | undefined;
		try {
			writer = await this.room.localParticipant.streamBytes({
				topic: BYTES, streamId: request.requestId, attributes: { offerId: request.id },
				name: local.offer.name, mimeType: local.offer.mime, totalSize: local.offer.size,
				destinationIdentities: [peer]
			});
			if (!live() || writer.info.encryptionType !== 1) throw new Error('transfer cancelled');
			for (let at = 0; at < local.file.size; at += 32_768) {
				if (!live()) throw new Error('transfer cancelled');
				const bytes = new Uint8Array(await local.file.slice(at, at + 32_768).arrayBuffer());
				if (!live()) throw new Error('transfer cancelled');
				await writer.write(bytes);
			}
			if (!live()) throw new Error('transfer cancelled');
		} catch {
			x.controller.abort();
		} finally {
			await writer?.close().catch(() => {});
			clearTimeout(x.timer);
			if (this.#outgoing === x) this.#outgoing = undefined;
		}
	}
	async download(peer: string, id: string) {
		const at = key(id, peer);
		const offer = this.#remote.get(at);
		if (!offer) return false;
		const blob = this.#received.get(at);
		if (blob) {
			// Only a fresh user click, never just because bytes arrived.
			const url = URL.createObjectURL(blob);
			try {
				const a = document.createElement('a');
				a.href = url; a.download = offer.name;
				a.click();
			} finally { setTimeout(() => URL.revokeObjectURL(url), 1000); }
			return true;
		}
		if (!this.#present(peer) || this.#incoming || this.#readerTask) return false;
		const request = { id, requestId: crypto.randomUUID() };
		const x = this.#incoming = transfer(request, peer);
		x.controller.signal.addEventListener('abort', () => {
			if (this.#incoming === x) {
				this.#finish(x, 'failed');
				void this.#send(CANCEL, request, peer).catch(() => {});
			}
		}, { once: true });
		this.change(peer, id, { state: 'receiving', progress: 0 });
		try { await this.#send(REQUEST, request, peer); }
		catch { this.#finish(x, 'failed'); return false; }
		return true;
	}
	#finish(x: Transfer, state: ChatFile['state']) {
		if (this.#incoming !== x) return;
		this.#incoming = undefined;
		clear(x);
		this.change(x.peer, x.id, { state, progress: state === 'received' ? 1 : undefined });
	}
	cancel(peer: string, id: string) {
		const x = this.#incoming;
		if (x?.peer !== peer || x.id !== id) return;
		x.controller.abort();
	}
	async bytes(reader: ByteStreamReader, peer: string) {
		const x = this.#incoming;
		const offer = x && this.#remote.get(key(x.id, x.peer));
		const info = reader.info;
		if (!x || !offer || this.#readerTask || !this.#present(peer) || x.peer !== peer || info.encryptionType !== 1 ||
			info.id !== x.requestId || info.attributes?.offerId !== x.id || info.size !== offer.size) return reject(reader);
		this.#readerTask = x;
		const result = new Uint8Array(offer.size);
		let used = 0;
		try {
			for await (const chunk of reader.withAbortSignal(x.controller.signal)) {
				if (this.#incoming !== x || !this.#present(peer) || !chunk.length || chunk.length > result.length - used) throw new Error('bad transfer');
				result.set(chunk, used); used += chunk.length;
				this.change(peer, x.id, { progress: used / result.length });
			}
			if (used !== result.length || this.#incoming !== x || !this.#present(peer)) throw new Error('incomplete transfer');
			if (await checksum(result.buffer) !== offer.sha256 || this.#incoming !== x || !this.#present(peer)) throw new Error('file integrity check failed');
			while (this.#received.size >= MAX_FILES || [...this.#received.values()].reduce((sum, blob) => sum + blob.size, used) > MAX_TOTAL) {
				const oldest = this.#received.keys().next().value!;
				this.#received.delete(oldest);
				const split = oldest.lastIndexOf(':');
				this.change(oldest.slice(0, split), oldest.slice(split + 1), { state: 'expired' });
			}
			// Ignore remote MIME for delivery: never render file contents in the app.
			this.#received.set(key(x.id, peer), new Blob([result], { type: 'application/octet-stream' }));
			this.#finish(x, 'received');
		} catch {
			this.#finish(x, 'failed');
			void this.#send(CANCEL, { id: x.id, requestId: x.requestId }, peer).catch(() => {});
		} finally { if (this.#readerTask === x) this.#readerTask = undefined; }
	}
	left(peer: string) {
		if (this.#incoming?.peer === peer) this.#finish(this.#incoming, 'expired');
		if (this.#outgoing?.peer === peer) clear(this.#outgoing);
		for (const [k, offer] of this.#remote) {
			if (k !== key(offer.id, peer) || this.#received.has(k)) continue;
			this.#remote.delete(k);
			this.change(peer, offer.id, { state: 'expired' });
		}
	}
	interrupt() {
		if (this.#incoming) this.#incoming.controller.abort();
		if (this.#outgoing) clear(this.#outgoing);
	}

	stop() {
		if (this.#closed) return;
		if (this.#incoming) {
			const x = this.#incoming;
			void this.#send(CANCEL, { id: x.id, requestId: x.requestId }, x.peer).catch(() => {});
			this.#finish(x, 'expired');
		}
		if (this.#outgoing) clear(this.#outgoing);
		this.#closed = true;
		for (const [k, offer] of this.#remote) this.change(k.slice(0, k.lastIndexOf(':')), offer.id, { state: 'expired' });
		for (const id of this.#local.keys()) this.change(undefined, id, { state: 'expired' });
		this.#remote.clear(); this.#local.clear(); this.#received.clear();
	}
}
