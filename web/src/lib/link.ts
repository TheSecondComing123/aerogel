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
