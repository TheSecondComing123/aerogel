/**
 * Drawing on a shared screen. Each stroke is a text stream of its own, encrypted like the chat,
 * with the points as they come. crates/call/src/draw.rs does the same.
 */
import type { LocalParticipant, TextStreamReader } from 'livekit-client';

export const DRAW = 'draw';
/** Seen on anything, and told apart. The same in the app. */
export const COLORS = ['#fe640b', '#1e66f5', '#40a02b', '#ea76cb', '#df8e1d', '#179299'];
/** How often what was drawn since goes out. */
const EVERY = 33;
/** A mouse held still says so this often, so that its stroke stays. */
const STILL = 1000;
/** The most points in one stroke, whoever sends it. */
const MOST = 5000;
/** Points are whole numbers from 0 to this, across and down the picture. */
const SCALE = 10_000;

/** Across and down the picture, from 0 to 1. */
export type Point = [number, number];
type Add = (points: Point[]) => void;

export type Pen = { add: (point: Point) => void; lift: () => void };

/** A stroke of ours on the screen `on` shares, until lifted. */
export function start(us: LocalParticipant, on: string, color: number, add: Add): Pen {
	const unsent: Point[] = [];
	let last: Point | undefined;
	let at = Date.now();
	let over = false;
	const draw = (point: Point) => {
		unsent.push((last = point));
		at = Date.now();
		// We see our own at once.
		add([point]);
	};
	const send = async () => {
		const writer = await us.streamText({ topic: DRAW, attributes: { on, color: String(color) } });
		while (!over || unsent.length) {
			if (!over && last && Date.now() - at > STILL) draw(last);
			if (unsent.length) await writer.write(write(unsent.splice(0)));
			await new Promise((done) => setTimeout(done, EVERY));
		}
		await writer.close();
	};
	send().catch(console.error);
	return { add: draw, lift: () => (over = true) };
}

/** Someone else's stroke. `begin` gets whose screen it is on, and its color. */
export async function follow(reader: TextStreamReader, begin: (on: string, color: number) => Add) {
	const { on, color } = reader.info.attributes ?? {};
	// Unencrypted (0) it could be from anyone.
	if (!reader.info.encryptionType || !on || !/^\d{1,4}$/.test(color))
		// Or the SDK would keep everything they go on to send.
		return void reader[Symbol.asyncIterator]().return();
	const add = begin(on, Number(color));
	let left = MOST;
	for await (const text of reader) {
		const points = read(text);
		left -= Math.max(points.length, 1);
		if (left < 0) return;
		add(points);
	}
}

export function write(points: Point[]) {
	const whole = (side: number) => Math.round(Math.min(Math.max(side, 0), 1) * SCALE);
	return points.map(([x, y]) => `${whole(x)},${whole(y)} `).join('');
}

export function read(text: string): Point[] {
	return [...text.matchAll(/(?<!\S)(\d{1,9}),(\d{1,9})(?!\S)/g)].map(([, x, y]) => [
		Math.min(Number(x) / SCALE, 1),
		Math.min(Number(y) / SCALE, 1)
	]);
}

/** A curve past the points, or a dot. */
export function curve(points: Point[]) {
	if (!points.length) return '';
	let path = `M${points[0]}`;
	for (let i = 1; i < points.length - 1; i++) {
		const [[x, y], [nx, ny]] = [points[i], points[i + 1]];
		path += `Q${x},${y} ${(x + nx) / 2},${(y + ny) / 2}`;
	}
	return `${path}L${points.at(-1)}`;
}
