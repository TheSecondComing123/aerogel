// Half a minute of one call, and where it puts four people: first in the grid most calls have,
// then in a picture that follows the conversation the way a film does.
export const ALL = ['ana', 'ben', 'priya', 'you'] as const;
export type Who = (typeof ALL)[number];

export type Shot = { at: number; on: Who[]; share?: boolean; name?: string; line: string };
/** What is shown from when on. The first is the grid. */
export const SHOTS: Shot[] = [
	{ at: 0, on: [], line: 'in most calls, everyone gets the same small box.' },
	{ at: 3.4, on: ['ana'], name: 'one person', line: "in the mac app, whoever talks gets the screen. right now that's ana." },
	{ at: 9.5, on: ['ben', 'priya'], name: 'two people', line: 'now ben and priya are talking, so you see both.' },
	{ at: 17.5, on: ['ana', 'ben', 'priya'], name: 'everyone', line: 'everyone laughs at once, so you see everyone.' },
	{ at: 23.5, on: [], share: true, name: 'a shared screen', line: 'priya shows her screen, so it gets the space.' }
];
export const END = 33;
/** When what is on the shared screen is seen from further back. */
export const WIDER = 27.7;

const TALK: [from: number, to: number, who: Who][] = [
	[0.4, 3, 'ana'],
	[3.4, 6.2, 'ana'],
	[6.6, 9, 'ana'],
	[9.7, 11.6, 'ben'],
	[11.9, 14, 'priya'],
	[14.3, 15.4, 'ben'],
	[15.7, 17.2, 'priya'],
	[17.6, 22.6, 'ana'],
	[17.9, 21.9, 'priya'],
	[18.4, 22.8, 'ben'],
	[23.9, 27.3, 'priya'],
	[28, 31, 'priya'],
	[31.3, 32.7, 'ana']
];

export const shotAt = (t: number) => SHOTS.findLast((shot) => t >= shot.at)!;

type Box = { x: number; y: number; w: number; h: number };
/** A panel, how tall the block in it is, and how far below the panel's floor it stands. */
type Place = Box & { block: number; sink: number; small?: boolean };

/** A gap in the grid. */
const G = 8;

function boxes(W: number, H: number, shared: boolean) {
	const out = {} as Record<Who, Place>;
	const side = Math.min(200, W / 4);
	const [w, h] = shared ? [side, (H - 5 * G) / 4] : [(W - 3 * G) / 2, (H - 3 * G) / 2];
	ALL.forEach((who, i) => {
		const [x, y] = shared ? [W - side - G, G + i * (h + G)] : [G + (i % 2) * (w + G), G + (i >> 1) * (h + G)];
		out[who] = { x, y, w, h, block: Math.min(h * 0.57, w * 0.62), sink: -h * 0.2 };
	});
	return { out, share: { x: G, y: G, w: W - side - 3 * G, h: H - 2 * G } };
}

function film(W: number, H: number, { on }: Shot, talking: Who[]) {
	const out = {} as Record<Who, Place>;
	const put = (who: Who, x: number, y: number, w: number, h: number, most: number, sink: number) => {
		const block = Math.min(most * H, w * 1.3);
		out[who] = { x, y, w, h, block, sink: sink * block };
	};
	if (on.length === 3) {
		// One large and two stacked beside it, never thin strips.
		const [first, ...rest] = on;
		put(first, 0, 0, W * 0.6 + 1, H, 0.8, 0.16);
		rest.forEach((who, i) => put(who, W * 0.6, (i * H) / 2, W * 0.4, H / 2 + 1, 0.37, 0.17));
	} else on.forEach((who, i) => put(who, (i * W) / on.length, 0, W / on.length + 1, H, on.length === 1 ? 1.02 : 0.8, on.length === 1 ? 0.17 : 0.14));
	// Out of the shot, they still watch from the bottom edge, and rise when they speak.
	let x = 28;
	for (const who of ALL.filter((who) => !on.includes(who))) {
		const up = talking.includes(who) ? 22 : 0;
		const left = who === 'you' ? W - 104 : x;
		out[who] = { x: left, y: H - 104 - up, w: 76, h: 104 + up, block: 112, sink: 29 - up, small: true };
		x += 88;
	}
	// They stand under a shared screen.
	return { out, share: { x: 0, y: 0, w: W, h: H - 124 } };
}

/** Everything in the picture at `t` seconds, in a stage `W` by `H`. `grid` has everyone in a box of their own. */
export function scene(t: number, W: number, H: number, grid = t < SHOTS[1].at) {
	const shot = shotAt(t);
	const talking = TALK.filter(([from, to]) => t >= from && t < to);
	const who = talking.map((talk) => talk[2]);
	const { out, share } = grid ? boxes(W, H, !!shot.share) : film(W, H, shot, who);
	const mid = (w: Who) => [out[w].x + out[w].w / 2, out[w].y + out[w].h * 0.6];
	const people = ALL.map((w) => {
		// Everyone looks at whoever talks. In a grid they stare at you.
		let eyes = [0, 0];
		const to = who.find((o) => o !== w) ?? (shot.on.length === 2 ? shot.on.find((o) => o !== w) : undefined);
		if (grid) eyes = [0, 0];
		else if (shot.share && !who.includes(w)) eyes = [0.4, -0.9];
		else if (to) {
			const [[a, b], [c, d]] = [mid(w), mid(to)];
			const far = Math.hypot(c - a, d - b) || 1;
			eyes = [(c - a) / far, (d - b) / far];
		}
		const from = talking.find((talk) => talk[2] === w)?.[0];
		const loud = from === undefined ? 0 : 0.35 + 0.65 * Math.abs(Math.sin(t * 5.1 + from) * Math.cos(t * 2.3 + 1));
		return { who: w, ...out[w], eyes, loud, ring: grid && who[0] === w };
	});
	return { people, share, shared: !!shot.share };
}
