// A minute of one call, and where it puts four people: in the grid every call has, and in a
// picture that follows the conversation the way a film does.
export const ALL = ['ana', 'ben', 'priya', 'you'] as const;
export type Who = (typeof ALL)[number];
export type View = 'grid' | 'film';
const THEM: Who[] = ['ana', 'ben', 'priya'];
export const START = 9.5;
export const END = 55.3;

type Said = [from: number, to: number, who: Who, text: string];
const SAID: Said[] = [
	[10, 14.6, 'ana', 'ok so the demo is friday. the jump feels good now, but people keep falling off level three.'],
	[15, 18.8, 'ana', 'i watched six people play it, and five of them quit right there.'],
	[19.4, 21.8, 'ben', "it's the moving platform. it's too fast."],
	[22.1, 24.9, 'priya', "it's not too fast. you just can't see it coming."],
	[25.2, 26.6, 'ben', 'so slow it down?'],
	[27, 29.4, 'priya', 'or move the camera back a little.'],
	[29.8, 31.8, 'ben', "oh. yeah, that's better."],
	[33.2, 36.6, 'you', 'wait, is that the level ben said was easy?'],
	[37, 40.6, 'ana', 'hahaha'],
	[37.3, 40.2, 'priya', 'oh my god, it is'],
	[37.8, 40.8, 'ben', 'i said it was fair!'],
	[43.4, 46.6, 'priya', 'look, this is what you see right now.'],
	[47.8, 51.4, 'priya', 'and this is with the camera back. see the platform?'],
	[52, 54.6, 'ana', 'yes. that one. do that.']
];
/** When a screen is shared, and when what it shows is seen from further back. */
const SHARE = [42.2, 55.4];
export const WIDER = 47.6;

/** Where to jump to, what it is called, and what each side makes of it. */
export const JUMPS: [at: number, name: string, grid: string, film: string][] = [
	[9.5, 'one person talks', 'ana is talking. she gets the same small box as everyone else.', 'ana is talking, so ana gets the screen.'],
	[19.2, 'two people talk', 'two people are answering each other. you have to go find them.', 'two people are answering each other, so you see them both.'],
	[33, 'you talk', 'you end up looking at yourself.', 'you see the people listening to you.'],
	[37, 'everyone laughs', 'it looks like every other minute of the call.', "the view pulls back so you don't miss it."],
	[42, 'someone shares', 'the screen shrinks to make room for faces.', 'the shared screen gets almost all the space.']
];

const live = (t: number) => SAID.filter((s) => t >= s[0] && t < s[1]);
const talks = (who: Who, t: number) => live(t).some((s) => s[2] === who);
function loud(who: Who, t: number) {
	const s = live(t).find((s) => s[2] === who);
	return s ? 0.35 + 0.65 * Math.abs(Math.sin(t * 5.1 + s[0]) * Math.cos(t * 2.3 + 1)) : 0;
}
/** A sentence can only be written once it has been said. It stays long enough to read. */
const held = (s: Said) => Math.max(1.8, 0.33 * s[3].split(' ').length + 0.8);

/** Who the picture would like to be on. */
function wants(t: number) {
	if (t >= SHARE[0] && t < SHARE[1]) return 'share';
	const now = new Set(live(t).map((s) => s[2]));
	if (now.size > 1 || now.has('you')) return 'all';
	const lately = [...new Set(SAID.filter((s) => s[0] <= t && s[1] > t - 4 && s[2] !== 'you').map((s) => s[2]))].sort();
	const turns = SAID.filter((s) => s[0] <= t + 0.01 && s[1] > t - 9).length;
	if (lately.length === 2 && turns > 2 && t < 33) return lately.join('+');
	return [...now][0];
}

/** Who it is on, every tenth of a second: it waits a moment before it cuts, and then stays. */
const SHOTS: string[] = [];
{
	let shot = 'ana';
	let since = 0;
	let ask = 'ana';
	let asked = 0;
	for (let i = 0; i <= END * 10; i++) {
		const t = i / 10;
		const want = t < START ? 'ana' : (wants(t) ?? (shot === 'share' ? 'all' : shot));
		if (want !== ask) {
			ask = want;
			asked = t;
		}
		const share = want === 'share' || shot === 'share';
		const stay = share ? 1 : want === 'all' ? 2 : 2.4;
		if (ask !== shot && t - asked >= (share || want === 'all' ? 0.3 : 0.6) && t - since >= stay) {
			shot = ask;
			since = t;
		}
		SHOTS.push(shot);
	}
}
export const shotAt = (t: number) => SHOTS[Math.round(t * 10)] ?? 'all';

/** With three in the picture, the large panel goes to whoever began the turn. */
function lead(t: number) {
	let who: Who = 'ana';
	let end = 0;
	for (const s of SAID) {
		if (s[0] > t) break;
		if (s[0] > end && s[2] !== 'you') who = s[2];
		end = Math.max(end, s[1]);
	}
	return who;
}

type Box = { x: number; y: number; w: number; h: number };
/** A panel, how tall the block in it is, and how far below the panel's floor it stands. */
type Place = Box & { block: number; sink: number; small?: boolean };

function places(view: View, W: number, H: number, t: number) {
	const tall = W < 800;
	const out = {} as Record<Who, Place>;
	const who = live(t).map((s) => s[2]);
	const put = (w: Who, x: number, y: number, a: number, h: number, block: number, sink: number, small?: boolean) =>
		(out[w] = { x, y, w: a, h, block, sink, small });
	if (view === 'grid') {
		const G = 8;
		const shared = t >= SHARE[0] && t < SHARE[1];
		const cw = tall ? 130 : 200;
		const share = { x: G, y: G, w: W - cw - 3 * G, h: H - 2 * G };
		if (shared) {
			const th = (H - 5 * G) / 4;
			ALL.forEach((w, i) => put(w, W - cw - G, G + i * (th + G), cw, th, th * 0.58, -th * 0.23));
		} else {
			const [tw, th] = [(W - 3 * G) / 2, (H - 3 * G) / 2];
			ALL.forEach((w, i) => put(w, G + (i % 2) * (tw + G), G + (i >> 1) * (th + G), tw, th, Math.min(th * 0.57, tw * 0.62), -th * 0.23));
		}
		return { out, share, shared };
	}
	const shot = shotAt(t);
	const shared = shot === 'share';
	const on = shot === 'all' ? THEM : shared ? [] : (shot.split('+') as Who[]);
	const n = on.length;
	const fit = (b: number, a: number) => Math.min((b * H) / 625, (a / 0.68) * (tall ? 0.95 : 1.12));
	// A shared screen is shown whole. People and words go in a band under it.
	const share = { x: 0, y: 0, w: W, h: H - (tall ? 190 : 124) };
	// Three: one large and two stacked beside it, never thin strips.
	if (n === 3) {
		const first = lead(t);
		put(first, 0, 0, W * 0.6 + 1, H, fit(500, W * 0.6), 80);
		on.filter((w) => w !== first).forEach((w, i) => put(w, W * 0.6, (i * H) / 2, W * 0.4, H / 2 + 1, fit(235, W * 0.4), 40));
	} else
		on.forEach((w, i) => {
			const a = W / n;
			const base = n === 1 ? 640 : 500;
			const block = fit(base, a);
			put(w, i * a, 0, a + 1, H, block, ((n === 1 ? 110 : 70) * block) / base);
		});
	// Out of the shot, they still watch from the bottom edge, and rise when they speak.
	let x = 28;
	for (const w of THEM.filter((w) => !on.includes(w))) {
		const s = tall && shared ? 84 : 104;
		const up = who.includes(w) ? 22 : 0;
		put(w, x, H - s - up, s * 0.72, s + up, s * 1.08, s * 0.28 - up, true);
		x += s * 0.72 + 12;
	}
	const up = who.includes('you') ? 24 : 0;
	put('you', W - 104, H - 104 - up, 76, 104 + up, 112, 29 - up, true);
	return { out, share, shared };
}

/** Everything in one picture at `t` seconds, in a stage `W` wide. */
export function scene(view: View, t: number, tall: boolean) {
	const W = tall ? 560 : 1000;
	const H = !tall ? 625 : view === 'film' ? 380 : 240;
	const { out, share, shared } = places(view, W, H, t);
	const grid = view === 'grid';
	const who = live(t).map((s) => s[2]);
	const shot = shotAt(t);
	const mid = (w: Who) => [out[w].x + out[w].w / 2, out[w].y + out[w].h * 0.6];
	const people = ALL.map((w) => {
		// Everyone looks at whoever talks. In a grid they stare at you.
		let eyes = [0, 0];
		if (!grid) {
			let to = who.find((o) => o !== w);
			if (talks(w, t) && shot.includes('+')) to = (shot.split('+') as Who[]).find((o) => o !== w) ?? to;
			if (shared && !talks(w, t)) eyes = [0.4, -0.9];
			else if (to) {
				const [a, b] = mid(w);
				const [c, d] = mid(to);
				const far = Math.hypot(c - a, d - b) || 1;
				eyes = [(c - a) / far, (d - b) / far];
			}
			if (w === 'you' && !shared && !to) eyes = [-0.6, -0.8];
		}
		return { who: w, ...out[w], eyes, loud: grid ? 0 : loud(w, t), ring: grid && who[0] === w };
	});
	// What they said: one sentence, whole, in their own panel.
	const said = SAID.filter((s) => s[2] !== 'you' && t >= s[1] && t < s[1] + held(s));
	let last = said.filter((s) => !said.some((o) => o[2] === s[2] && o[1] > s[1]));
	if (shared) last = last.sort((a, b) => a[1] - b[1]).slice(-1);
	const lines = (grid ? [] : last).map((s) => {
		const panel = out[s[2]];
		const away = !!panel.small;
		const [x, y, w] = shared
			? [tall ? 24 : 296, share.h + 12, tall ? 300 : 310]
			: away
				? [panel.x, panel.y - 12, 300]
				: [panel.x + 24, panel.y + 58, Math.min(panel.w - (tall ? 64 : 44), tall ? 300 : 400)];
		return { said: s, who: s[2], text: s[3], away, up: away && !shared, x, y, w };
	});
	return { W, H, people, share, shared, lines };
}
