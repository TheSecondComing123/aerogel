// Calls that come back: a link with a name and maybe a time. All of it is only in this browser,
// which can lose it, so a space can be saved as a file. The app's are crates/app/src/space.rs,
// and the file is crates/rules/src/space.rs for both.
import type { When } from './calendar.ts';
import { fresh, keyIn, random, ROOM, roomFor } from './link.ts';
import { spaceFile } from './rules.ts';

export const LONGEST_NAME = 40;
/** More than any real file, see the rules. */
export const LARGEST = 2048;

export type Space = {
	/** Calendars know it by this, whatever link it has. */
	id: string;
	name: string;
	/** The site it is on. */
	host: string;
	/** What makes us its host. Never in its link, and never sent anywhere but with what a host asks. */
	secret: string;
	key: string;
	/** What the secret makes its room. Where people wait, there is a w in front. */
	room: string;
	/** People wait until we let them in. */
	waits: boolean;
	/** How often it went to a calendar: only a higher number replaces what is there. */
	sent: number;
	when?: When;
};

const whole = (space: Space) =>
	[space.id, space.name, space.host, space.secret].every((text) => typeof text === 'string' && text) && ROOM.test(space.room) && !!keyIn(`#${space.key}`);

export function spaces(): Space[] {
	try {
		const kept = JSON.parse(localStorage.getItem('spaces') ?? '[]');
		return kept.filter(whole);
	} catch {
		return [];
	}
}

function keep(all: Space[]) {
	localStorage.setItem('spaces', JSON.stringify(all));
	return all;
}

export const roomOf = (space: Space) => (space.waits ? `w${space.room}` : space.room);
/** `site` as in location.origin. */
export const linkOf = (space: Space, site: string) => `${site}/r/${roomOf(space)}#${space.key}`;

export async function make(name: string, host: string) {
	const space: Space = { id: random('abcdefghijklmnopqrstuvwxyz234567', 12), name, host, waits: false, sent: 0, ...(await fresh()) };
	keep([...spaces(), space]);
	return space;
}

/** Changes one of them, and gives back all. */
export function change(id: string, to: Partial<Space>) {
	return keep(spaces().map((space) => (space.id === id ? { ...space, ...to } : space)));
}

/** Another link for it. Whoever has the old one, or a saved copy, no longer finds us there. */
export async function renew(id: string, waits: boolean) {
	return change(id, { waits, ...(await fresh()) });
}

export function remove(id: string) {
	return keep(spaces().filter((space) => space.id !== id));
}

/** The file says what it is to whoever opens it to look. */
const NOTE = 'whoever has this file can open this room and is its host. keep it to people you trust.';
const dash = (value?: string | number) => value ?? '-';

/** A space as a file, for another browser, the app, or someone else who is to open the room. */
export function file(space: Space) {
	const { id, name, host, secret, key, waits, when } = space;
	const lines = ['aerogel space 1', NOTE, `id ${id}`, `name ${name}`, `host ${host}`, `secret ${secret}`, `key ${key}`, `waits ${waits ? 'yes' : 'no'}`];
	if (when) lines.push(`when ${when.day} ${when.minute} ${when.lasts} ${when.repeat} ${dash(when.until)} ${dash(when.zone)}`);
	return lines.map((line) => `${line}\n`).join('');
}

/** What a file someone opened holds. Nothing of it is taken on trust: the rules look at all of it. */
export async function read(text: string, host: string): Promise<{ space: Space } | { problem: string }> {
	const lines = text.length <= LARGEST ? spaceFile(text)?.split('\n') : undefined;
	if (!lines?.[0]) return { problem: "that isn't a saved space, or it is damaged." };
	const field = (word: string) => lines.find((line) => line.startsWith(`${word} `))?.slice(word.length + 1);
	const secret = field('secret')!;
	if (field('host') !== host) return { problem: `that space is on ${field('host')}. open it there.` };
	const [day, minute, lasts, repeat, until, zone] = field('when')?.split(' ') ?? [];
	const when = repeat ? { day: +day, minute: +minute, lasts: +lasts, repeat, ...(until !== '-' && { until: +until }), ...(zone !== '-' && { zone }) } as When : undefined;
	const space: Space = { id: field('id')!, name: field('name')!, host, secret, key: field('key')!, room: await roomFor(secret), waits: field('waits') === 'yes', sent: 0, when };
	return { space };
}

/** Takes in one that was opened, over the one it is a copy of. */
export function take(space: Space) {
	const others = spaces();
	const at = others.findIndex((other) => other.id === space.id);
	// How often ours went to a calendar still counts.
	if (at >= 0) others[at] = { ...space, sent: others[at].sent };
	else others.push(space);
	return keep(others);
}
