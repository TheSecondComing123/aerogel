/** The rules the app has too, crates/rules. Made with scripts/rules.sh. */
type Rules = { memory: WebAssembly.Memory; room(bytes: number): number; rich(): number; space(): number; spare(now: number, sending: number): number; anew(): void; label(): number; ink(kind: number, size: number, high: number): number; wheel(up: number, notch: number, now: number): number };
let rules: Rules | undefined;

export async function load(from: Response | Promise<Response> | BufferSource) {
	const { instance } = ArrayBuffer.isView(from) || from instanceof ArrayBuffer
		? await WebAssembly.instantiate(from as BufferSource)
		: await WebAssembly.instantiateStreaming(from as Promise<Response>);
	rules = instance.exports as Rules;
}

function ask(rules: Rules, text: string, about: () => number) {
	const bytes = new TextEncoder().encode(text);
	const from = rules.room(bytes.length);
	new Uint8Array(rules.memory.buffer, from, bytes.length).set(bytes);
	const at = about();
	return new DataView(rules.memory.buffer, at + 4, new DataView(rules.memory.buffer).getUint32(at, true));
}

/** The pieces of a message, each with its kind. None until the rules are here. */
export function rich(text: string): [kind: string, text: string][] | undefined {
	if (!rules) return;
	const answer = ask(rules, text, rules.rich);
	const pieces: [string, string][] = [];
	for (let at = 0; at < answer.byteLength; ) {
		const length = answer.getUint32(at + 1, true);
		const piece = new Uint8Array(answer.buffer, answer.byteOffset + at + 5, length);
		pieces.push([String.fromCharCode(answer.getUint8(at)), new TextDecoder().decode(piece)]);
		at += 5 + length;
	}
	return pieces;
}

/** How often to ask what to spare, in ms. */
export const EVERY = 500;

/** What was held back in the last call says nothing about the next. */
export const anew = () => rules?.anew();

/** The pictures to do without for now so that the sound has the line to itself, those to have small, and those a size up. */
export function spare(now: number, heard: (string | number)[][], sending = false): Set<string>[] {
	if (!rules) return [new Set(), new Set(), new Set()];
	const { spare } = rules;
	const answer = ask(rules, heard.map((line) => line.join('\t')).join('\n'), () => spare(now, +sending));
	return new TextDecoder().decode(answer).split('\n').map((ids) => new Set(ids.split('\t').filter(Boolean)));
}

/** What a text on a shared screen may say. Nothing until the rules are here. */
export function label(text: string) {
	if (rules) return new TextDecoder().decode(ask(rules, text, rules.label));
}

/** How wide a line of this size is, a highlighter's with `kind` 1, and with 2 how high a text is on a picture `high`. */
export const ink = (kind: number, size: number, high = 0) => rules?.ink(kind, size, high);

/** Scrolling `up` by so many pixels, or by a click of a mouse wheel: 1 for a size thicker, -1 for one thinner. */
export const wheel = (up: number, notch: boolean, now: number) => rules?.wheel(up, +notch, now) ?? 0;

/** A space's file as it has to be. Empty if it isn't one, and nothing until the rules are here. */
export function spaceFile(text: string) {
	if (rules) return new TextDecoder().decode(ask(rules, text, rules.space));
}
