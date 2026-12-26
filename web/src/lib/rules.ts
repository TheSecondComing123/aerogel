/** The rules the app has too, crates/rules. Made with scripts/rules.sh. */
type Rules = { memory: WebAssembly.Memory; room(bytes: number): number; rich(): number };
let rules: Rules | undefined;

export async function load(from: Response | Promise<Response> | BufferSource) {
	const { instance } = ArrayBuffer.isView(from) || from instanceof ArrayBuffer
		? await WebAssembly.instantiate(from as BufferSource)
		: await WebAssembly.instantiateStreaming(from as Promise<Response>);
	rules = instance.exports as Rules;
}

/** The pieces of a message, each with its kind. None until the rules are here. */
export function rich(text: string): [kind: string, text: string][] | undefined {
	if (!rules) return;
	const bytes = new TextEncoder().encode(text);
	const from = rules.room(bytes.length);
	new Uint8Array(rules.memory.buffer, from, bytes.length).set(bytes);
	let at = rules.rich();
	const memory = new DataView(rules.memory.buffer);
	const end = at + 4 + memory.getUint32(at, true);
	const pieces: [string, string][] = [];
	for (at += 4; at < end; ) {
		const length = memory.getUint32(at + 1, true);
		const piece = new Uint8Array(memory.buffer, at + 5, length);
		pieces.push([String.fromCharCode(memory.getUint8(at)), new TextDecoder().decode(piece)]);
		at += 5 + length;
	}
	return pieces;
}
