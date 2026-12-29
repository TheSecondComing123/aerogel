/**
 * Drawing on a shared screen. Each line is a text stream of its own, encrypted like the chat,
 * with the points as they come. crates/call/src/draw.rs does the same.
 */
import type { LocalParticipant, TextStreamReader } from 'livekit-client';
import { label } from './rules.ts';

export const DRAW = 'draw';
/** Seen on anything, and told apart. The same in the app. */
export const COLORS = ['#fe640b', '#1e66f5', '#40a02b', '#ea76cb', '#df8e1d', '#179299'];
/** How often what was drawn since goes out. */
const EVERY = 33;
/** A mouse held still says so this often, so that its line stays. */
const STILL = 1000;
/** Then whoever drew it is gone. */
const GONE = 5000;
/** The most points in one line, whoever sends it. */
const MOST = 5000;
/** At most two 9-digit coordinates, a comma and a separator per point. */
const MAX_BYTES = 20 * MOST;
/** Points are whole numbers from 0 to this, across and down the picture. */
const SCALE = 10_000;

/** Across and down the picture, from 0 to 1. */
export type Point = [number, number];
type Add = (points: Point[]) => void;

/** Those that leave a mark. A text is one point, and what it says there. */
export const TOOLS = ['pen', 'marker', 'arrow', 'box', 'text'] as const;
export type Tool = (typeof TOOLS)[number];

export type Look = {
	tool: Tool;
	color: number;
	/** From 1 to `SIZES`. */
	size: number;
	/** It doesn't fade. */
	keep: boolean;
};

export type Mark = {
	/** Whose screen it is on. */
	on: string;
	/** Tells apart the lines of whoever draws them. */
	line: number;
	look: Look;
	/** What a text says. */
	text?: string;
	/** When its sharer had last wiped the screen, by the sharer's clock. Older builds don't say. */
	page?: number;
};

/** One line, all by whoever says so, or everything, which only whoever shares the screen can. */
export type Cut = number | 'mine' | 'all';

/** The screen was wiped then: what was drawn before is gone, also for whoever missed it. */
export type Page = { on: string; page: number };

export type Said = Mark | Page | { on: string; cut: Cut } | { ask: true };

export type Pen = { add: (point: Point) => void; lift: () => void };

/** From one point to another, whatever the way. */
export const isShape = (tool: Tool) => tool === 'arrow' || tool === 'box';

/** Sends what we draw, one thing after another. */
export class Desk {
	readonly us: LocalParticipant;
	#sent = Promise.resolve();

	constructor(us: LocalParticipant) {
		this.us = us;
	}

	#next(job: () => Promise<void>) {
		this.#sent = this.#sent.then(job).catch(console.error);
	}

	#open(mark: Mark, to?: string) {
		return this.us.streamText({ topic: DRAW, attributes: describe(mark), destinationIdentities: to ? [to] : [] });
	}

	/** A line of ours, until lifted. */
	start(mark: Mark, add: Add): Pen {
		let unsent: Point[] = [];
		let last: Point | undefined;
		let at = Date.now();
		let over = false;
		let count = 0;
		const draw = (point: Point) => {
			if (over) return;
			unsent.push((last = point));
			// The same limit as the receiver: a long stroke cannot grow forever.
			if (++count >= MOST) over = true;
			at = Date.now();
			// We see our own at once.
			add([point]);
		};
		this.#next(async () => {
			const writer = await this.#open(mark);
			while (!over || unsent.length) {
				if (!over && last && Date.now() - at > STILL) draw(last);
				if (isShape(mark.look.tool) && unsent.length > 2) unsent = [unsent[0], unsent.at(-1)!];
				while (unsent.length) await writer.write(write(unsent.splice(0, 500)));
				await new Promise((done) => setTimeout(done, EVERY));
			}
			await writer.close();
		});
		return { add: draw, lift: () => (over = true) };
	}

	/** Sends a line once more, to one person or to all. Whoever has it already won't notice. */
	again(mark: Mark, points: Point[], to?: string) {
		this.#next(async () => {
			const writer = await this.#open(mark, to);
			// In small pieces, or the SDK would cut it anywhere, inside a number too.
			for (let i = 0; i < points.length; i += 500) await writer.write(write(points.slice(i, i + 500)));
			await writer.close();
		});
	}

	cut(on: string, cut: Cut) {
		this.#say({ on, cut: String(cut) });
	}

	page(on: string, page: number, to?: string) {
		this.#say({ on, page: String(page) }, to);
	}

	/** Has everyone send the lines of theirs that stay. */
	ask() {
		this.#say({ ask: '1' });
	}

	#say(attributes: Record<string, string>, to?: string) {
		this.#next(async () => void (await this.us.sendText(' ', { topic: DRAW, attributes, destinationIdentities: to ? [to] : [] })));
	}
}

/** Something about drawing from someone else. A line needs somewhere for its points to go. */
export async function hear(reader: TextStreamReader, by: string, take: (said: Said) => Add | void) {
	// Unencrypted (0) it could be from anyone.
	const said = reader.info.encryptionType ? understand(reader.info.attributes ?? {}, by) : undefined;
	const add = said && take(said);
	// Or the SDK would keep everything they go on to send.
	if (!add) return void reader[Symbol.asyncIterator]().return();
	let left = MOST;
	let bytes = MAX_BYTES;
	const encoder = new TextEncoder();
	const stop = new AbortController();
	let timer = setTimeout(() => stop.abort(), GONE);
	try {
		for await (const text of reader.withAbortSignal(stop.signal)) {
			clearTimeout(timer);
			timer = setTimeout(() => stop.abort(), GONE);
			bytes -= Math.max(encoder.encode(text).length, 1);
			if (bytes < 0) return;
			const points = read(text);
			left -= Math.max(points.length, 1);
			if (left < 0) return;
			add(points);
		}
	} catch (error) {
		if (!stop.signal.aborted) throw error;
	} finally {
		clearTimeout(timer);
	}
}

export function describe({ on, line, look, text, page }: Mark): Record<string, string> {
	const flag = (set: boolean) => (set ? '1' : '0');
	return {
		on,
		line: String(line),
		tool: look.tool,
		color: String(look.color),
		size: String(look.size),
		// For builds that know two sizes.
		thick: flag(look.size > THIN),
		keep: flag(look.keep),
		...(look.tool === 'text' && { text: text ?? '' }),
		...(page !== undefined && { page: String(page) })
	};
}

export function understand(said: Record<string, string>, by: string): Said | undefined {
	const { ask, on, cut, line } = said;
	if (ask !== undefined) return ask === '1' ? { ask: true } : undefined;
	if (!on) return;
	if (cut !== undefined) {
		if (cut === 'mine' || (cut === 'all' && by === on)) return { on, cut };
		return digits(cut, 15) ? { on, cut: Number(cut) } : undefined;
	}
	const page = digits(said.page, 15) ? Number(said.page) : undefined;
	if (said.tool === undefined && page !== undefined) return by === on ? { on, page } : undefined;
	const tool = TOOLS.find((tool) => tool === said.tool);
	if (!tool || !digits(line, 15) || !digits(said.color, 1) || !COLORS[Number(said.color)]) return;
	const size = said.size === undefined ? (said.thick === '1' ? THICK : THIN) : digits(said.size, 1) ? Number(said.size) : 0;
	if (size < 1 || size > SIZES) return;
	// Words, or it isn't a text.
	const text = tool === 'text' ? label(said.text ?? '') : undefined;
	if (tool === 'text' && !text) return;
	const look = { tool, color: Number(said.color), size, keep: said.keep === '1' };
	return { on, line: Number(line), look, ...(text && { text }), ...(page !== undefined && { page }) };
}

export function write(points: Point[]) {
	const whole = (side: number) => Math.round(Math.min(Math.max(side, 0), 1) * SCALE);
	return points.map(([x, y]) => `${whole(x)},${whole(y)} `).join('');
}

/** Only whole decimal numbers, with the same bounds as the app. */
const digits = (text: string | undefined, most: number) =>
	!!text && text.length <= most && !/[^0-9]/.test(text);

export function read(text: string): Point[] {
	return text.split(/[ \t\n\f\r]+/).flatMap((point): Point[] => {
		const sides = point.split(',');
		if (sides.length !== 2 || !sides.every((side) => digits(side, 9))) return [];
		return [[Math.min(Number(sides[0]) / SCALE, 1), Math.min(Number(sides[1]) / SCALE, 1)]];
	});
}

/** How many of the points that wait go on show with a picture. They come in batches, and on a bad
 * line many at once, but this way a line still grows evenly. As in the app. */
export const step = (late: number) => (late > 200 ? late : Math.ceil(late / 6));

/** From 1 to this. 3 and 5 are what older builds call thin and thick. As crates/rules/src/ink.rs has them, which a test holds them to. */
export const SIZES = 8;
export const THIN = 3;
export const THICK = 5;
const LINE = [2, 3, 4, 6, 8, 11, 15, 20];
const MARKER = [8, 11, 14, 19, 24, 30, 37, 46];
const TEXT = [60, 50, 40, 32, 25, 20, 16, 12];

/** How wide a line is, in pixels. */
export const width = ({ tool, size }: Pick<Look, 'tool' | 'size'>) => (tool === 'marker' ? MARKER : LINE)[size - 1];

/** How high a text is on a picture this high, in pixels. */
export const letters = (size: number, h: number) => Math.max(h / TEXT[size - 1], 12);

/** Whether a mark is within `reach` pixels of a place on a picture this big. */
export function hits({ look, points, text }: { look: Look; points: Point[]; text?: string }, [x, y]: Point, w: number, h: number, reach = 6) {
	const at = points.map(([px, py]): Point => [px * w, py * h]);
	if (!at.length) return false;
	const [[fx, fy], [tx, ty]] = [at[0], at.at(-1)!];
	if (look.tool === 'text') {
		const high = letters(look.size, h);
		// ponytail: letters taken as 0.6 of their height wide, measured ones if it misses.
		return x >= fx - reach && x <= fx + [...(text ?? '')].length * high * 0.6 + reach && Math.abs(y - fy) <= high / 2 + reach;
	}
	const corners: Point[] = [[fx, fy], [tx, fy], [tx, ty], [fx, ty], [fx, fy]];
	const path = look.tool === 'box' ? corners : look.tool === 'arrow' ? [at[0], at.at(-1)!] : at;
	const near = width(look) / 2 + reach;
	return path.some(([ax, ay], i) => {
		const [bx, by] = path[i + 1] ?? [ax, ay];
		const [dx, dy] = [bx - ax, by - ay];
		const along = Math.min(Math.max(((x - ax) * dx + (y - ay) * dy) / (dx * dx + dy * dy || 1), 0), 1);
		return Math.hypot(x - ax - along * dx, y - ay - along * dy) <= near;
	});
}

/** The path of a line on a picture this big. A click is a dot. */
export function shape(look: Look, line: Point[], w: number, h: number) {
	if (!line.length || look.tool === 'text') return '';
	const points = line.map(([x, y]): Point => [x * w, y * h]);
	const [from, to] = [points[0], points.at(-1)!];
	if (points.length === 1) return `M${from}L${from}`;
	if (look.tool === 'box') return `M${from}H${to[0]}V${to[1]}H${from[0]}Z`;
	if (look.tool === 'arrow') return `M${from}L${to}${head(from, to, width(look))}`;
	let path = `M${from}`;
	for (let i = 1; i < points.length - 1; i++) {
		const [[x, y], [nx, ny]] = [points[i], points[i + 1]];
		path += `Q${x},${y} ${(x + nx) / 2},${(y + ny) / 2}`;
	}
	return `${path}L${to}`;
}

/** Points are replaced, not mutated, as a stroke grows. Forget paths when the stroke is gone. */
export function shapeCache() {
	const paths = new WeakMap<Point[], { tool: Tool; size: number; w: number; h: number; path: string }>();
	return (look: Look, points: Point[], w: number, h: number) => {
		const old = paths.get(points);
		if (old && old.tool === look.tool && old.size === look.size && old.w === w && old.h === h) return old.path;
		const path = shape(look, points, w, h);
		paths.set(points, { tool: look.tool, size: look.size, w, h, path });
		return path;
	};
}

/** The two strokes at an arrow's end. */
function head([fx, fy]: Point, [x, y]: Point, width: number) {
	const [dx, dy] = [fx - x, fy - y];
	const length = Math.hypot(dx, dy);
	if (!length) return '';
	const scale = Math.min(4 * width + 8, length) / length;
	const [sin, cos] = [Math.sin((28 * Math.PI) / 180), Math.cos((28 * Math.PI) / 180)];
	const wing = (sin: number) => [x + (dx * cos - dy * sin) * scale, y + (dx * sin + dy * cos) * scale];
	return `M${wing(sin)}L${x},${y}L${wing(-sin)}`;
}
