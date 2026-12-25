/**
 * Whether we said yes to being recorded. Only the host's Mac records, and only while everyone in
 * the call has said yes to it. crates/call/src/consent.rs does the same, and the recording.
 */
export const REC = 'rec';

/** `n` names a recording: when it was asked for, in ms since 1970. */
export type Word =
	| { say: 'ask'; n: number; keep: string }
	/** With who says so, as nothing else in it is sealed with it. */
	| { say: 'yes'; n: number; id: string }
	| { say: 'no'; n: number; id: string }
	/** `turn` counts these, as they may arrive in another order. `ms` is how much there is so far. */
	| { say: 'on' | 'paused'; n: number; turn: number; ms: number }
	| { say: 'off'; n: number };

const SHAPE = /^(?:(ask) (\d{1,15}) (-|(?=.)c?w?d?)|(yes|no) (\d{1,15}) ([!-~]{1,64})|(on|paused) (\d{1,15}) (\d{1,15}) (\d{1,15})|(off) (\d{1,15}))$/;

export function read(text: string): Word | undefined {
	const found = SHAPE.exec(text);
	if (!found || text.endsWith('\n')) return;
	const [say, n, ...rest] = found.slice(1).filter((part) => part !== undefined);
	const word = { say, n: Number(n) };
	if (say === 'ask') return { ...word, keep: rest[0] } as Word;
	if (say === 'yes' || say === 'no') return { ...word, id: rest[0] } as Word;
	if (say === 'off') return word as Word;
	return { ...word, turn: Number(rest[0]), ms: Number(rest[1]) } as Word;
}

export const write = (word: Word) => Object.values(word).join(' ');

/** A recording, as everyone sees it. */
export type Rec = {
	/** Whose Mac it is on. */
	by: string;
	n: number;
	/** What is kept besides the picture and the sound: the `c`hat, the `w`ords, `d`rawings. */
	keep: string;
	at: 'asking' | 'on' | 'paused';
	/** How much there was when it last changed. */
	ms: number;
	yes: string[];
	turn: number;
};

export class Consent {
	rec?: Rec;
	/** What we said, to say it again without being asked again. */
	#said?: { by: string; n: number; keep: string; yes: boolean };
	#us: string;

	constructor(us: string) {
		this.#us = us;
	}

	/** Says yes or no, also after having said the other. */
	answer(yes: boolean): Word | undefined {
		if (!this.rec) return;
		const { by, n, keep } = this.rec;
		this.#said = { by, n, keep, yes };
		this.#count(this.#us, yes);
		return { say: yes ? 'yes' : 'no', n, id: this.#us };
	}

	#count(id: string, yes: boolean) {
		const known = this.rec!.yes;
		if (known.includes(id) !== yes) this.rec = { ...this.rec!, yes: yes ? [...known, id] : known.filter((x) => x !== id) };
	}

	/** Takes in what `from` sent, who may be the host. Returns what to send back. */
	hear(from: string, host: boolean, word: Word): Word | undefined {
		const rec = this.rec;
		if (word.say === 'ask') {
			// One at a time, unless the same Mac starts over.
			if (rec && (rec.by !== from || word.n < rec.n || (rec.n === word.n && rec.keep !== word.keep))) return;
			if (rec?.n !== word.n) {
				if (!host || from === this.#us) return;
				this.rec = { by: from, n: word.n, keep: word.keep, at: 'asking', ms: 0, yes: [from], turn: 0 };
			}
			const said = this.#said;
			return said?.by === from && said.n === word.n && said.keep === word.keep ? this.answer(said.yes) : undefined;
		}
		if (word.say === 'off') {
			if (this.#said?.by === from && this.#said.n === word.n) this.#said = undefined;
			if (rec?.by === from && rec.n === word.n) this.rec = undefined;
			return;
		}
		if (rec?.n !== word.n) return;
		if (word.say === 'yes' || word.say === 'no') {
			if (word.id === from && rec.by !== from) this.#count(from, word.say === 'yes');
		} else if (rec.by !== from) return;
		else if (word.turn > rec.turn) this.rec = { ...rec, at: word.say, ms: word.ms, turn: word.turn };
	}

	/** We may have missed what was said meanwhile. It is told again soon, if there still is one. */
	away() {
		this.rec = undefined;
	}

	/** Someone who comes back says so again. */
	left(id: string) {
		if (this.rec?.by === id) this.rec = undefined;
		else if (this.rec) this.#count(id, false);
	}
}

/** What is kept besides the picture and the sound, in words. */
export const extras = (keep: string) =>
	Object.entries({ c: 'the chat', w: 'the captions', d: 'what people draw' }).flatMap(([letter, words]) => (keep.includes(letter) ? [words] : []));

/** British, or there would be one more comma. */
export const list = (words: string[]) => new Intl.ListFormat('en-GB').format(words);

export function clock(ms: number) {
	const seconds = Math.floor(ms / 1000);
	const two = (n: number) => String(n % 60).padStart(2, '0');
	const [hours, minutes] = [Math.floor(seconds / 3600), Math.floor(seconds / 60)];
	return hours ? `${hours}:${two(minutes)}:${two(seconds)}` : `${minutes}:${two(seconds)}`;
}
