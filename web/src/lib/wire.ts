import type { TextStreamReader } from 'livekit-client';

export const CHAT = 'chat';
export const WORDS = 'words';
export const LONGEST = 500;

export function maxText(topic: string): number {
	switch (topic) {
		case CHAT: return LONGEST;
		case WORDS: return 3 * LONGEST;
		case 'sign': return 32;
		case 'rec': return 96;
		default: return 0;
	}
}

// JavaScript's trim/split use a slightly different whitespace set from Rust. The wire uses Unicode White_Space.
export const hasWords = (text: string) => /[^\p{White_Space}]/u.test(text);

export function validText(topic: string, text: string): boolean {
	return text.length <= maxText(topic) && hasWords(text) && !/\p{Surrogate}/u.test(text);
}

export function validSize(topic: string, size?: number): boolean {
	return size !== undefined && Number.isSafeInteger(size) && size > 0 && size <= 3 * maxText(topic);
}

/** A short message is bounded by the actual body too, and cannot wait indefinitely for its end. */
export async function readText(reader: TextStreamReader, topic: string, signal = AbortSignal.timeout(10_000)): Promise<string | undefined> {
	if (!reader.info.encryptionType || !validSize(topic, reader.info.size)) {
		await reader[Symbol.asyncIterator]().return().catch(() => {});
		return;
	}
	const most = maxText(topic);
	let text = '';
	let left = 3 * most;
	const encoder = new TextEncoder();
	try {
		for await (const part of reader.withAbortSignal(signal)) {
			left -= Math.max(encoder.encode(part).length, 1);
			if (left < 0 || text.length + part.length > most) return;
			text += part;
		}
		return validText(topic, text) ? text : undefined;
	} catch {
		return;
	}
}
