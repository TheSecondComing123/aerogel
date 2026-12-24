/**
 * A raised hand, or a reaction: what someone shows in front of their name. Sent encrypted, like the
 * chat. crates/call/src/sign.rs does the same.
 */
export const SIGN = 'sign';

export const REACTS = ['yes', 'heart', 'laugh'] as const;
export type React = (typeof REACTS)[number];

/** `up` is when the hand went up. `ask` has everyone with a hand up say so again. */
export type Sign = { up: number } | 'down' | 'ask' | React;

export function read(text: string): Sign | undefined {
	const up = /^up (\d{1,15})$/.exec(text);
	if (up && !text.endsWith('\n')) return { up: Number(up[1]) };
	return (['down', 'ask', ...REACTS] as const).find((sign) => sign === text);
}

export const write = (sign: Sign) => (typeof sign === 'object' ? `up ${sign.up}` : sign);

/** Whose turn it is, from 1. The same for everyone, also if two went up at once. */
export function rank(hands: Map<string, number>) {
	const line = [...hands].sort(([a, x], [b, y]) => x - y || (a < b ? -1 : 1));
	return new Map(line.map(([id], i) => [id, i + 1]));
}
