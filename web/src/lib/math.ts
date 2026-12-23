export type Piece = { text: string } | { math: string; display: boolean };

/** Math between $ or \( in a line and between $$ or \[ on its own. Prices stay prices: the $ that
 * opens has no space after it, and the one that closes no space before it and no digit after it.
 * Nor is "$HOME/$USER" any: what looks like it closes starts another name.
 * crates/app/src/math.rs does the same. */
const MATH =
	/\\\$|\$\$(?!\s*\$\$)((?:\\.|(?!\$\$)[^\\])+)\$\$|\\\[(?!\s*\\\])((?:\\[^\]]|[^\\])+)\\\]|\\\((?!\s*\\\))((?:\\[^)]|[^\\])+)\\\)|\$(?!\s)(?!(?:[A-Za-z_]{2}(?:\\.|[^$\\])*|(?:\\.|[^$\\])*[/:=.,"'@+-])\$[A-Za-z_{])((?:\\.|[^$\\])+)(?<!\s)\$(?!\d)/gsu;

export function pieces(text: string): Piece[] {
	const found: Piece[] = [];
	let from = 0;
	for (const match of text.matchAll(MATH)) {
		const math = match[1] ?? match[2] ?? match[3] ?? match[4];
		if (!math?.trim()) continue;
		if (from < match.index) found.push({ text: text.slice(from, match.index) });
		found.push({ math, display: match[1] !== undefined || match[2] !== undefined });
		from = match.index + match[0].length;
	}
	if (from < text.length) found.push({ text: text.slice(from) });
	return found;
}
