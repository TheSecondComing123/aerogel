// The calls we were in lately, to get back to without looking for the link. Only in this
// browser. The app does the same, crates/app/src/recent.rs.
import { keyIn, ROOM } from './link.ts';

export type Recent = {
	room: string;
	key: string;
	/** Who we met there, the last time. */
	who: string[];
	when: number;
};

/** How many are kept. */
const CALLS = 5;

/** Newest first. */
export function recent(): Recent[] {
	try {
		const kept = JSON.parse(localStorage.getItem('recent') ?? '[]');
		return kept.filter(({ room, key, who }: Recent) => ROOM.test(room) && keyIn(`#${key}`) && who.length);
	} catch {
		return [];
	}
}

export function visited(room: string, key: string, who: string[]) {
	const others = recent().filter((call) => call.room !== room);
	localStorage.setItem('recent', JSON.stringify([{ room, key, who, when: Date.now() }, ...others].slice(0, CALLS)));
}

export function forget(room: string) {
	const others = recent().filter((call) => call.room !== room);
	localStorage.setItem('recent', JSON.stringify(others));
	return others;
}

/** A name written from right to left would turn the words around it too. */
const apart = (name: string) => (/[\u0590-\u08ff\ufb1d-\ufdff\ufe70-\ufeff]/.test(name) ? `\u2068${name}\u2069` : name);

export function names(who: string[]) {
	const [one, two, ...more] = who.map(apart);
	if (!two) return one;
	if (!more.length) return `${one} and ${two}`;
	return `${one}, ${two} and ${more.length} other${more.length === 1 ? '' : 's'}`;
}

export function ago(ms: number) {
	const minutes = Math.floor(ms / 60_000);
	const count = (n: number, unit: string) => `${n} ${unit}${n === 1 ? '' : 's'} ago`;
	if (minutes < 1) return 'just now';
	if (minutes < 60) return count(minutes, 'minute');
	if (minutes < 1440) return count(Math.floor(minutes / 60), 'hour');
	return count(Math.floor(minutes / 1440), 'day');
}
