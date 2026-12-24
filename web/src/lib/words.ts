/**
 * What people say, as text. Only Macs write it down, and send it; here it is just shown, and then
 * gone. The same rules as the app's crates/app/src/words.rs.
 */
import { validText, WORDS } from './wire.ts';

export type Phrase = {
	text: string;
	/** Which of its words the Mac wasn't sure of, counted from 0. */
	unsure: number[];
	/** Too long after it was said to show it. */
	late: boolean;
};

/** A phrase on show, and when it came. */
export type Line = { id: string; phrase: Phrase; at: number };

/** The most words in one. */
const WORDY = 80;

export const split = (text: string) => text.split(/\p{White_Space}+/u).filter(Boolean);

export function read(text: string): Phrase | undefined {
	if (!validText(WORDS, text)) return;
	let said;
	try {
		said = JSON.parse(text);
	} catch {
		return;
	}
	if (typeof said?.text !== 'string' || /\p{Surrogate}/u.test(said.text)) return;
	const words = split(said.text).length;
	if (!words || words > WORDY) return;
	const unsure = Array.isArray(said.unsure) ? said.unsure.filter((i: unknown) => typeof i === 'number' && Number.isInteger(i) && i >= 0 && i < words) : [];
	return { text: said.text, unsure, late: said.late === true };
}

/** Two phrases at most of each person: a third starts over. */
export function add(lines: Line[], line: Line): Line[] {
	const full = lines.filter(({ id }) => id === line.id).length >= 2;
	return [...lines.filter(({ id }) => !full || id !== line.id), line];
}

/** When someone's words go, all at once. People read about three words a second. */
export function end(lines: Line[], who: string) {
	const last = lines.findLast(({ id }) => id === who)!;
	return last.at + 1000 + Math.max(330 * split(last.phrase.text).length, 1500);
}

export const sweep = (lines: Line[], now: number) => lines.filter(({ id }) => now < end(lines, id));

/** What the last `most` people said, whoever began first on top. */
export function pages(lines: Line[], most: number) {
	const ids = [...new Set(lines.map(({ id }) => id))].slice(-most);
	return ids.map((id) => ({ id, phrases: lines.filter((line) => line.id === id).map(({ phrase }) => phrase) }));
}
