// The front page turns like a board book: a page sticks and holds still for a while, then the
// next one slides up over it. This knows which pages are there and which can be seen.
import { getContext } from 'svelte';
import type { Theme, THEMES } from './themes.ts';

export type Surface = keyof (typeof THEMES)['dusk'];

/** One page. */
export class Leaf {
	el!: HTMLElement;
	/** Where it starts: it sticks, so it can't say so itself. */
	start!: HTMLElement;
	/** Has come up once. */
	on = $state(false);
	/** Can be seen right now. */
	live = $state(false);
	/** Is being pressed. */
	held = $state(false);
	/** How many of its lines were said, and which one is being said. */
	heard = $state(0);
	now = $state(-1);
	/** Whoever says it, for the others to look at. */
	speaker = $state<Element>();
	/** How many lines it has. Whoever has one counts themselves. */
	lines = 0;
	#told = false;
	#timers: ReturnType<typeof setTimeout>[] = [];

	constructor(
		readonly book: Book,
		readonly at?: string,
		readonly night = false,
		readonly surface: Surface = 'you'
	) {}

	/** A bubble over whoever talks, one after the other. */
	talk() {
		if (this.#told) return;
		this.#told = true;
		if (this.book.calm) return void (this.heard = this.lines);
		for (let i = 0; i < this.lines; i++) {
			this.#timers.push(
				setTimeout(() => {
					this.heard = i + 1;
					this.now = i;
				}, 700 + i * 1050)
			);
			this.#timers.push(setTimeout(() => (this.now = -1), 1400 + i * 1050));
		}
	}
	finish() {
		for (const timer of this.#timers) clearTimeout(timer);
		this.#timers = [];
		if (this.#told) this.heard = this.lines;
		this.now = -1;
	}
}

export class Book {
	pages: Leaf[] = [];
	/** Set once the script runs. Until then every page shows all it has. */
	ready = $state(false);
	/** The part the menu is at, and whether that page is dark. */
	at = $state<string>();
	night = $state(false);
	surface = $state<Surface>('you');
	/** Where the pointer is. */
	aim = $state.raw<[number, number]>();
	/** A phone held upright. */
	tall = $state(false);
	/** Nothing moves by itself. Known from the start: what is on a page mounts before `open`. */
	calm = $state(globalThis.matchMedia?.('(prefers-reduced-motion: reduce)').matches ?? false);
	theme = $state<Theme>('dusk');

	/** Starts watching, once every page is there. Returns how to stop. */
	open() {
		const { pages } = this;
		const stop = new AbortController();
		const quiet = { passive: true, signal: stop.signal };
		const phone = matchMedia('(max-width: 760px)');
		const motion = matchMedia('(prefers-reduced-motion: reduce)');
		const fit = () => (this.tall = phone.matches);
		fit();
		phone.addEventListener('change', fit, quiet);
		motion.addEventListener('change', () => {
			this.calm = motion.matches;
			clearTimeout(wait);
			if (this.calm) {
				this.aim = undefined;
				pages.forEach((p) => p.finish());
			}
		}, quiet);

		// One layout pass after scrolling or resizing. Earlier sticky pages can intersect the
		// viewport but still be covered by a later one; don't animate those or give the menu
		// their color.
		let pending = 0;
		const measure = () => {
			pending = 0;
			let edge = innerHeight;
			let here = -1;
			for (let i = pages.length - 1; i >= 0; i--) {
				const p = pages[i];
				const { top, bottom, height } = p.el.getBoundingClientRect();
				const seen = Math.max(0, Math.min(bottom, edge) - Math.max(top, 0));
				const space = Math.min(innerHeight, height);
				const live = !document.hidden && space > 0 && seen > Math.min(16, space * 0.02);
				if (p.live && !live) p.finish();
				p.live = live;
				if (p.live && seen > space * 0.25) p.on = true;
				if (p.live && seen > space * 0.5) p.talk();
				if (here === -1 && top <= 36 && bottom > 36) here = i;
				if (bottom > 0) edge = Math.min(edge, Math.max(0, top));
			}
			if (here >= 0) {
				this.night = pages[here].night;
				this.surface = pages[here].surface;
				this.at = here < pages.length - 1 ? pages.slice(0, here + 1).findLast((p) => p.at)?.at : undefined;
			}
		};
		const later = () => {
			if (!pending) pending = requestAnimationFrame(measure);
		};
		const sizes = new ResizeObserver(later);
		pages.forEach(({ el }) => sizes.observe(el));
		addEventListener('scroll', later, quiet);
		addEventListener('resize', later, quiet);
		document.addEventListener('visibilitychange', () => {
			if (document.hidden) {
				pages.forEach((p) => {
					p.live = false;
					p.finish();
				});
			}
			else later();
		}, quiet);

		// A page holds still for a bit of scrolling. Past that, a turn that was started gets
		// finished, the way it was going.
		let was = scrollY;
		let way = 1;
		let home = 0;
		let finger = false;
		let wait: ReturnType<typeof setTimeout>;
		const settle = () => {
			const at = pages.map((p) => p.start.offsetTop);
			const i = at.findLastIndex((top) => top <= scrollY + 1);
			const end = (at[i + 1] ?? Infinity) - innerHeight;
			if (scrollY > end + 0.5) scrollTo({ top: way > 0 ? at[i + 1] : end, behavior: 'smooth' });
			else if (i !== home) {
				home = i;
				// Rest in the middle of the hold, so the page is as steady going back as going on.
				if (end < Infinity && pages[i].el.offsetHeight <= innerHeight + 1) scrollTo({ top: (at[i] + end) / 2, behavior: 'instant' });
			}
		};
		// A mouse wheel stops and starts between its clicks, so wait until nothing has moved for a
		// moment. Snapping in CSS, or on `scrollend`, turns the page in the middle of a wheel's roll.
		const rest = () => {
			clearTimeout(wait);
			if (!this.calm && !finger) wait = setTimeout(settle, 150);
		};
		const touch = (down: boolean) => () => {
			finger = down;
			rest();
		};
		addEventListener(
			'scroll',
			() => {
				way = Math.sign(scrollY - was) || way;
				was = scrollY;
				rest();
			},
			quiet
		);
		addEventListener('wheel', rest, quiet);
		addEventListener('touchstart', touch(true), quiet);
		addEventListener('touchend', touch(false), quiet);
		addEventListener('touchcancel', touch(false), quiet);

		// Pointer-following blocks share one update per painted frame, never a touch event.
		let point: [number, number] | undefined;
		let moving = 0;
		addEventListener('pointermove', (e) => {
			if (this.calm || e.pointerType === 'touch' || document.hidden) return;
			point = [e.clientX, e.clientY];
			if (!moving)
				moving = requestAnimationFrame(() => {
					moving = 0;
					if (!this.calm) this.aim = point;
				});
		}, quiet);
		const release = () => pages.forEach((p) => (p.held = false));
		addEventListener('pointerup', release, quiet);
		addEventListener('pointercancel', release, quiet);
		addEventListener('blur', release, quiet);

		// Tabbing can reach a control in an earlier page whose sticky position is obscured.
		addEventListener('focusin', (e) => {
			const target = e.target;
			if (!(target instanceof HTMLElement)) return;
			const i = pages.findIndex((p) => p.el.contains(target));
			if (i < 0) return;
			const top = target.getBoundingClientRect().top;
			const covered = pages.slice(i + 1).some((p) => {
				const rect = p.el.getBoundingClientRect();
				return rect.top <= top && top < rect.bottom;
			});
			if (covered || top < 72) {
				const p = pages[i];
				// No further than the page holds, or it would turn away again.
				const end = (pages[i + 1]?.start.offsetTop ?? Infinity) - innerHeight;
				scrollTo({ top: Math.min(end, p.start.offsetTop + top - p.el.getBoundingClientRect().top - 96), behavior: 'instant' });
			}
		}, quiet);

		// The blocks blink one at a time, and not when the tab is hidden.
		let eyes: Element | undefined;
		let shut: ReturnType<typeof setTimeout>;
		let wink: ReturnType<typeof setTimeout>;
		const blink = () => {
			if (!this.calm && !document.hidden) {
				const all = document.querySelectorAll('.live .eyes');
				eyes = all[Math.floor(Math.random() * all.length)];
				eyes?.classList.add('blink');
				shut = setTimeout(() => eyes?.classList.remove('blink'), 90);
			}
			wink = setTimeout(blink, 4000 + Math.random() * 3000);
		};
		blink();
		measure();
		this.ready = true;
		return () => {
			stop.abort();
			sizes.disconnect();
			cancelAnimationFrame(pending);
			cancelAnimationFrame(moving);
			clearTimeout(wait);
			clearTimeout(wink);
			clearTimeout(shut);
			eyes?.classList.remove('blink');
			pages.forEach((p) => p.finish());
		};
	}
}

export const book = () => getContext<Book>('book');
export const leaf = () => getContext<Leaf>('page');
