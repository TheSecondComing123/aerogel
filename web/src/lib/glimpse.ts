import type { ByteStreamReader, Room, TextStreamReader } from 'livekit-client';
import { readControl, reject } from './files.ts';

/**
 * A shared screen for someone whose line can't carry it as video: one picture at a time, in pieces they ask for one by
 * one, so that it only takes what the sound leaves. The first picture of a video is four times as large, and comes at once.
 */
export const ASK = 'glimpse-ask';
export const PIECE = 'glimpse-piece';

/** The longest side and the quality: of what comes first, and of what follows if the page stays. */
const QUICK = [1280, 0.03] as const;
const FINE = [1920, 0.1] as const;
/** Of the first piece and the least and most of each, in bytes. */
const FIRST = 4096;
const LEAST = 2048;
const LARGEST = 131_072;
/** How long a piece should take, in ms. A sound waits longer than that to be played. */
const TAKES = 150;
/** The line carries video again once a piece this large comes this fast, in bytes and bytes a ms. */
const TELLS = 32_768;
const FAST = 320;
/** How often to have some of a page again that stays the same, in ms, to see if the line got better. */
const AGAIN = 15_000;
const MOST = 1_000_000;
/** How old a picture may be when someone asks for a new one, in ms, and how long until they ask again if it is the same. */
const FRESH = 250;
const SAME = 500;
/** How long we stay ready to make another once nobody asks, in ms. */
const UNASKED = 10_000;
/** How long a piece may take. An app that doesn't know about these never answers. */
const WAIT = 6_000;

type Ask = { id: string; n: number; at: number; most: number; fine: boolean };
const whole = (value: unknown): value is number => Number.isSafeInteger(value) && (value as number) >= 0;
const pause = (ms: number) => new Promise((go) => setTimeout(go, ms));

export function parseAsk(value: unknown): Ask | undefined {
	if (!value || typeof value !== 'object') return;
	const { id, n, at, most, fine } = value as Partial<Ask>;
	if (typeof id === 'string' && id.length <= 64 && whole(n) && whole(at) && at < MOST && whole(most) && most && most <= LARGEST && typeof fine === 'boolean') return { id, n, at, most, fine };
}

/** Shows a track where nobody sees it, to take pictures of. */
function watch(track: MediaStreamTrack) {
	const video = document.createElement('video');
	video.muted = true;
	video.srcObject = new MediaStream([track]);
	const plays = video.play();
	return {
		async draw([longest, quality]: readonly [number, number]) {
			await plays;
			const less = Math.min(1, longest / Math.max(video.videoWidth, video.videoHeight));
			const canvas = new OffscreenCanvas(Math.round(video.videoWidth * less), Math.round(video.videoHeight * less));
			const pen = canvas.getContext('2d')!;
			pen.imageSmoothingQuality = 'high';
			pen.drawImage(video, 0, 0, canvas.width, canvas.height);
			// Safari makes a PNG of it when asked for WebP, which is far too large.
			const blob = await canvas.convertToBlob({ type: 'image/webp', quality });
			return new Uint8Array(await (blob.type === 'image/webp' ? blob : await canvas.convertToBlob({ type: 'image/jpeg', quality })).arrayBuffer());
		},
		stop: () => void (video.srcObject = null)
	};
}
type Watch = ReturnType<typeof watch>;

const same = (a: Uint8Array, b?: Uint8Array) => a.length === b?.length && a.every((byte, i) => byte === b[i]);

/** Answers those who ask for what we share. */
export class Glimpse {
	#n = 0;
	#quick?: Uint8Array<ArrayBuffer>;
	/** The same page, if someone got that far. */
	#fine?: Uint8Array<ArrayBuffer>;
	#at = -Infinity;
	/** What they are of. One of another screen, or of this one before a pause, is never given away. */
	#of?: MediaStreamTrack;
	/** What each is getting, so that nobody else's newer one cuts it short. */
	#sending = new Map<string, { n: number; of: MediaStreamTrack; bytes: Uint8Array<ArrayBuffer> }>();
	#making = Promise.resolve();
	#busy = new Set<string>();
	#watch?: Watch & { track: MediaStreamTrack; late?: ReturnType<typeof setTimeout> };
	private open: (track: MediaStreamTrack) => Watch;
	constructor(open = watch) { this.open = open; }

	async #renew(track: MediaStreamTrack, fine: boolean) {
		if (this.#watch?.track !== track) {
			this.stop();
			this.#watch = { ...this.open(track), track };
		}
		if (this.#of !== track) {
			this.#of = track;
			this.#at = -Infinity;
			this.#quick = this.#fine = undefined;
		}
		const watch = this.#watch!;
		clearTimeout(watch.late);
		watch.late = setTimeout(() => this.#watch === watch && this.stop(), UNASKED);
		if (performance.now() - this.#at >= FRESH) {
			const bytes = await watch.draw(QUICK);
			this.#at = performance.now();
			if (!same(bytes, this.#quick)) {
				this.#quick = bytes;
				this.#fine = undefined;
				this.#n++;
			}
		}
		if (fine) this.#fine ??= await watch.draw(FINE);
	}

	stop() {
		clearTimeout(this.#watch?.late);
		this.#watch?.stop();
		this.#watch = undefined;
	}

	/** The piece someone asked for, or the first of a newer picture. Without bytes if they have it all. */
	async piece({ n, at, most, fine }: Ask, track: MediaStreamTrack, peer: string) {
		// The first of a page that goes on changing would never be whole if it made way for the next.
		const sending = this.#sending.get(peer);
		if (at && !fine && sending?.n === n && sending.of === track && at < sending.bytes.length)
			return { n, at, size: sending.bytes.length, fine, bytes: sending.bytes.slice(at, at + most) };
		// One after the other: someone else may be asking for the other kind.
		const making = this.#making.then(() => this.#renew(track, fine && n === this.#n));
		this.#making = making.catch(() => {});
		await making;
		if (this.#of !== track) return;
		const old = n === this.#n, bytes = (fine = fine && old) ? this.#fine : this.#quick;
		if (!bytes?.length || bytes.length > MOST) return;
		if (!at && old && !fine) return { n, at: 0, size: 0, fine, bytes: bytes.slice(0, 0) };
		const from = old && at < bytes.length ? at : 0;
		if (!fine) this.#sending.set(peer, { n: this.#n, of: track, bytes });
		return { n: this.#n, at: from, size: bytes.length, fine, bytes: bytes.slice(from, from + most) };
	}

	async answer(room: Room, reader: TextStreamReader, peer: string, shared: (id: string) => MediaStreamTrack | undefined) {
		if (this.#busy.has(peer)) return reject(reader);
		this.#busy.add(peer);
		try {
			const ask = parseAsk(await readControl(reader));
			const track = ask && shared(ask.id);
			const piece = track && await this.piece(ask, track, peer);
			// It may have been stopped or paused meanwhile.
			if (!piece || shared(ask.id) !== track || !room.remoteParticipants.has(peer)) return;
			const { n, at, size, fine, bytes } = piece;
			const writer = await room.localParticipant.streamBytes({
				topic: PIECE, name: 'glimpse', totalSize: bytes.length, destinationIdentities: [peer],
				attributes: { id: ask.id, n: `${n}`, at: `${at}`, size: `${size}`, fine: fine ? '1' : '' }
			});
			if (bytes.length) await writer.write(bytes);
			await writer.close();
		} finally {
			this.#busy.delete(peer);
		}
	}
}

type Piece = { n: number; at: number; size: number; fine: boolean; bytes: Uint8Array<ArrayBuffer>; took: number };

/** Asks for what someone shares, for as long as it doesn't come as video. */
export class Glimpses {
	#waits?: { peer: string; id: string; take: (piece: Piece | undefined) => void };
	#slow = true;
	#told = 0;
	/** Video would be too much for the line, as far as we were told lately. */
	get slow() { return this.#slow && performance.now() - this.#told < AGAIN; }
	#tell(slow: boolean) { [this.#slow, this.#told] = [slow, performance.now()]; }

	async take(reader: ByteStreamReader, peer: string) {
		// Nothing at all has no size.
		const waits = this.#waits, { attributes: about = {}, size = 0, encryptionType } = reader.info;
		const [n, at, all] = [about.n, about.at, about.size].map(Number);
		if (!waits || waits.peer !== peer || waits.id !== about.id || encryptionType !== 1 || !whole(size) || size > LARGEST || !whole(n) || !whole(at) || !whole(all) || all > MOST) return reject(reader);
		// Its beginning comes ahead of it, so this is without the way there and back.
		const bytes = new Uint8Array(size), from = performance.now();
		let used = 0;
		for await (const part of reader.withAbortSignal(AbortSignal.timeout(WAIT))) {
			if (part.length > size - used) return;
			bytes.set(part, used);
			used += part.length;
		}
		if (used === size && this.#waits === waits) waits.take({ n, at, size: all, fine: about.fine === '1', bytes, took: performance.now() - from });
	}

	#ask(room: Room, peer: string, ask: Ask) {
		return new Promise<Piece | undefined>((take) => {
			const late = setTimeout(() => done(undefined), WAIT);
			const done = (piece: Piece | undefined) => {
				clearTimeout(late);
				if (this.#waits === waits) this.#waits = undefined;
				take(piece);
			};
			const waits = this.#waits = { peer, id: ask.id, take: done };
			room.localParticipant.sendText(JSON.stringify(ask), { topic: ASK, destinationIdentities: [peer], compress: false }).catch(() => done(undefined));
		});
	}

	async watch(room: Room, peer: string, id: string, wanted: () => boolean, show: (picture: Blob) => void) {
		// The page we have, and whether as well as it gets.
		let had = 0, best = false, silent = 0, most = FIRST, looked = 0, fine = false;
		this.#tell(true);
		// Whoever answered once still can.
		while (wanted() && (silent < 3 || had)) {
			let tries: boolean = best && performance.now() - looked > AGAIN;
			if (tries) fine = true;
			let n = had, at = 0, size = 0;
			const parts: Uint8Array<ArrayBuffer>[] = [];
			do {
				const piece = await this.#ask(room, peer, { id, n, at, most, fine });
				if (!wanted()) return;
				if (!piece) { silent++; break; }
				silent = 0;
				({ n, size, fine } = piece);
				if (!piece.at) parts.length = 0;
				else if (piece.at !== at) break;
				parts.push(piece.bytes);
				at = piece.at + piece.bytes.length;
				if (!size) break;
				if (n !== had) tries = false;
				looked = performance.now();
				const { bytes: { length }, took } = piece;
				const fits = (TAKES * length) / Math.max(took, 1);
				// A small one that comes fast says nothing.
				if (length >= TELLS) this.#tell(length / took < FAST);
				else if (fits < TELLS / 4) this.#tell(true);
				most = Math.round(Math.max(LEAST, Math.min(LARGEST, most * 2, fits)));
				if (tries && (length >= TELLS || fits < length * 2)) break;
				// Leaves the sound some of the time.
				await pause(took / 3);
			} while (at < size);
			if (size && at === size) {
				[had, best] = [n, fine];
				show(new Blob(parts));
				fine = false;
			} else {
				// The page is the same, and there is time for a better one.
				fine = !size && !best && !silent && !tries;
				if (!fine) await pause(SAME);
			}
		}
	}
}
