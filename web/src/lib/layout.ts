// The same rules as the app's crates/app/src/layout.rs, so both ends show the same grid.
export type Box = { x: number; y: number; w: number; h: number };

const ASPECT = 16 / 9;
const CORNER = { w: 160, h: 90 };
const INSET = 12;

/** How wide someone is beside a shared screen, at most. */
const BESIDE = 192;
/** And at least. A name needs that much. */
export const NARROWEST = 96;

/** How many others get a tile. With us that is nine. */
export const SHOWN = 8;

/**
 * Has whoever talks among the first `places` of `order`, in place of who was quiet the longest, so
 * that nobody else moves. `heard` is when each last talked.
 */
export function forward(order: string[], talking: string[], heard: Map<string, number>, places: number) {
	const now = [...order];
	// No room for anyone, as when a shared screen is there before the window is measured.
	if (places < 1) return now;
	for (const id of talking) {
		const at = now.indexOf(id);
		if (at < places) continue;
		const spoke = (i: number) => heard.get(now[i]) ?? 0;
		let quiet = places - 1;
		for (let i = quiet; i >= 0; i--) if (spoke(i) < spoke(quiet)) quiet = i;
		// Everyone talks at once.
		if (spoke(at) > spoke(quiet)) [now[at], now[quiet]] = [now[quiet], now[at]];
	}
	return now;
}

/** Boxes for `others` people and then us. */
export function people(others: number, w: number, h: number, gap: number): Box[] {
	// Above the chat on a phone: side by side, as long as names can be read.
	if (h < CORNER.h * 2) return grid(others + 1, w, h, gap, Math.min(others + 1, Math.max(Math.floor(w / 72), 1)));
	if (others !== 1) return grid(others + 1, w, h, gap);
	return [
		{ x: 0, y: 0, w, h },
		{ x: w - CORNER.w - INSET, y: h - CORNER.h - INSET, ...CORNER }
	];
}

/** How many people, with us, there is room for beside a shared screen. */
export function beside(w: number, h: number, gap: number) {
	const [long, side] = w >= h ? [h, NARROWEST / ASPECT] : [w, NARROWEST];
	return Math.min(Math.max(Math.floor((long + gap) / (side + gap)), 1), SHOWN + 1);
}

/**
 * A shared screen, as large as it gets, and then `n` people in a line beside it: on the right, or
 * below in a tall window.
 */
export function withShare(n: number, w: number, h: number, gap: number): Box[] {
	const wide = w >= h;
	const long = wide ? h : w;
	const each = (long - gap * (n - 1)) / n;
	const width = Math.min(BESIDE, wide ? each * ASPECT : each);
	const tile = { w: width, h: width / ASPECT };
	const side = wide ? tile.h : tile.w;
	const start = (long - side * n - gap * (n - 1)) / 2;
	const along = (i: number) => start + (side + gap) * i;
	return [
		wide ? { x: 0, y: 0, w: w - tile.w - gap, h } : { x: 0, y: 0, w, h: h - tile.h - gap },
		...Array.from({ length: n }, (_, i) =>
			wide ? { x: w - tile.w, y: along(i), ...tile } : { x: along(i), y: h - tile.h, ...tile }
		)
	];
}

function grid(n: number, w: number, h: number, gap: number, columns = 0): Box[] {
	const cell = (columns: number) => {
		const rows = Math.ceil(n / columns);
		return { w: (w - gap * (columns - 1)) / columns, h: (h - gap * (rows - 1)) / rows };
	};
	const off = (columns: number) => {
		const { w, h } = cell(columns);
		return Math.abs(Math.log(w / h / ASPECT));
	};
	if (!columns) {
		columns = n;
		for (let c = n - 1; c >= 1; c--) if (off(c) < off(columns)) columns = c;
	}
	const size = cell(columns);
	return Array.from({ length: n }, (_, i) => {
		const row = Math.floor(i / columns);
		const inRow = Math.min(columns, n - row * columns);
		const left = (w - (size.w * inRow + gap * (inRow - 1))) / 2;
		return { x: left + (size.w + gap) * (i % columns), y: (size.h + gap) * row, ...size };
	});
}
