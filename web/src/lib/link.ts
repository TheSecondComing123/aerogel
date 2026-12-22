// A call link is https://<host>/r/<room>#<key>. The part after # never leaves the browser, so
// the server knows which room but not how to decrypt it.
export const ROOM = /^[a-z0-9]{8,64}$/;
/** At least 128 bits, base64url. Shorter means the link was cut off. */
const KEY = /^#([A-Za-z0-9_-]{22,})$/;

export function keyIn(hash: string): string | undefined {
	return KEY.exec(hash)?.[1];
}

/** The address, if a message is one and nothing else. */
export function address(text: string) {
	return /^https?:\/\/\S+$/.exec(text.trim())?.[0];
}

/** `letters` has to have a power of two of them, or some would come up more than others. */
function random(letters: string, length: number) {
	return [...crypto.getRandomValues(new Uint8Array(length))].map((byte) => letters[byte % letters.length]).join('');
}

/** A new call, made the way the app does it, see crates/app/src/link.rs. The secret makes us its host. */
export async function fresh() {
	const secret = random('abcdefghijklmnopqrstuvwxyz234567', 32);
	const hash = new Uint8Array(await crypto.subtle.digest('SHA-256', new TextEncoder().encode(secret)));
	const room = [...hash.slice(0, 10)].map((byte) => byte.toString(16).padStart(2, '0')).join('');
	const key = random('ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_', 22);
	return { room, key, secret };
}

/** Where a call link in `text` leads. `site` is this one, which may do without https. */
export function find(text: string, site: string): { url: string } | { problem: string } {
	const [, scheme, host, room, hash = ''] = /\b(aerogel|https?):\/\/([\w.:[\]-]+)\/r\/([^\s#/?]*)(#\S*)?/i.exec(text) ?? [];
	if (!host || !ROOM.test(room)) return { problem: "that isn't a call link. it looks like https://…/r/…#…" };
	if (!keyIn(hash)) return { problem: 'the end of that link is missing. copy the whole link and paste it again.' };
	const here = new URL(site);
	const own = host.toLowerCase() === here.host;
	const protocol = own ? here.protocol : scheme.toLowerCase() === 'http' ? 'http:' : 'https:';
	return { url: `${protocol}//${host.toLowerCase()}/r/${room}${hash}` };
}

/** How many calls we started are kept. */
const CALLS = 20;

function hosted(): [room: string, secret: string][] {
	try {
		const kept = JSON.parse(localStorage.getItem('hosted') ?? '[]');
		return Array.isArray(kept) ? kept : [];
	} catch {
		return [];
	}
}

/** The secret of a call we started. */
export function secretOf(room: string) {
	return hosted().find(([its]) => its === room)?.[1];
}

/** Our own link, the same until we want a new one. */
export function mine(): { room: string; key: string } | undefined {
	const [room, hash = ''] = (localStorage.getItem('mine') ?? '').split('#');
	const key = keyIn(`#${hash}`);
	return ROOM.test(room) && key && secretOf(room) ? { room, key } : undefined;
}

/** Makes it another one. The secret is kept, or a reload would leave a call locked for good. */
export async function renew() {
	const { room, key, secret } = await fresh();
	localStorage.setItem('hosted', JSON.stringify([[room, secret], ...hosted()].slice(0, CALLS)));
	localStorage.setItem('mine', `${room}#${key}`);
	return { room, key };
}

/** Goes to our call. */
export async function start() {
	const { room, key } = mine() ?? (await renew());
	// A whole new page, so nothing of the last call is left.
	location.assign(`/r/${room}#${key}`);
}
