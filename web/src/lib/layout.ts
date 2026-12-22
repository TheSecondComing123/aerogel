// The same rules as the app's crates/app/src/layout.rs, so both ends show the same grid.
export type Box = { x: number; y: number; w: number; h: number };

const ASPECT = 16 / 9;
const CORNER = { w: 160, h: 90 };
const INSET = 12;

/** How many others get a tile. With us that is nine. */
export const SHOWN = 8;

/** Boxes for `others` people and then us. */
export function people(others: number, w: number, h: number, gap: number): Box[] {
	if (others !== 1) return grid(others + 1, w, h, gap);
	return [
		{ x: 0, y: 0, w, h },
		{ x: w - CORNER.w - INSET, y: h - CORNER.h - INSET, ...CORNER }
	];
}

function grid(n: number, w: number, h: number, gap: number): Box[] {
	const cell = (columns: number) => {
		const rows = Math.ceil(n / columns);
		return { w: (w - gap * (columns - 1)) / columns, h: (h - gap * (rows - 1)) / rows };
	};
	const off = (columns: number) => {
		const { w, h } = cell(columns);
		return Math.abs(Math.log(w / h / ASPECT));
	};
	let columns = n;
	for (let c = n - 1; c >= 1; c--) if (off(c) < off(columns)) columns = c;
	const size = cell(columns);
	return Array.from({ length: n }, (_, i) => {
		const row = Math.floor(i / columns);
		const inRow = Math.min(columns, n - row * columns);
		const left = (w - (size.w * inRow + gap * (inRow - 1))) / 2;
		return { x: left + (size.w + gap) * (i % columns), y: (size.h + gap) * row, ...size };
	});
}
