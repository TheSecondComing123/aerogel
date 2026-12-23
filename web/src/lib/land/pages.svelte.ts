// The front page turns like a board book: a page sticks and holds still for a while, then the
// next one slides up over it. This knows which pages are there and which can be seen.
import { getContext } from 'svelte';
import type { Theme } from './themes.ts';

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
	/** How much of the window it fills, and whether it reaches the menu. */
	cover = 0;
	up = false;
	#told = false;

	constructor(
		readonly book: Book,
		readonly at?: string,
		readonly night = false
	) {}

	/** A bubble over whoever talks, one after the other. */
	talk() {
		if (this.#told) return;
		this.#told = true;
		if (this.book.calm) return void (this.heard = this.lines);
		for (let i = 0; i < this.lines; i++) {
			setTimeout(() => {
				this.heard = i + 1;
				this.now = i;
			}, 700 + i * 1050);
			setTimeout(() => (this.now = -1), 1400 + i * 1050);
		}
	}
}

export class Book {
	pages: Leaf[] = [];
	/** Set once the script runs. Until then every page shows all it has. */
	ready = $state(false);
	/** The part the menu is at, and whether that page is dark. */
	at = $state<string>();
	night = $state(false);
	/** Where the pointer is. */
	aim = $state.raw<[number, number]>();
	/** A phone held upright. */
	tall = $state(false);
	/** Nothing moves by itself. Known from the start: what is on a page mounts before `open`. */
	readonly calm = globalThis.matchMedia?.('(prefers-reduced-motion: reduce)').matches ?? false;
	theme = $state<Theme>('dusk');

	/** Starts watching, once every page is there. Returns how to stop. */
	open() {
		const { pages } = this;
		const stop = new AbortController();
		const quiet = { passive: true, signal: stop.signal };
		const phone = matchMedia('(max-width: 760px)');
		const fit = () => (this.tall = phone.matches);
		fit();
		phone.addEventListener('change', fit, quiet);
		addEventListener('pointermove', (e) => (this.aim = [e.clientX, e.clientY]), quiet);
		const release = () => pages.forEach((p) => (p.held = false));
		addEventListener('pointerup', release, quiet);
		addEventListener('pointercancel', release, quiet);

		const sight = new IntersectionObserver(
			(seen) => {
				for (const { target, rootBounds, intersectionRect } of seen) {
					const page = pages.find((p) => p.el === target)!;
					page.cover = rootBounds ? intersectionRect.height / rootBounds.height : 0;
					if (page.cover > 0.3) page.on = true;
					if (page.cover > 0.5) page.talk();
				}
				// Not the one a later page has all but covered.
				pages.forEach((p, i) => (p.live = p.cover > 0.02 && (this.calm || !pages.slice(i + 1).some((q) => q.cover > 0.92))));
			},
			{ threshold: Array.from({ length: 21 }, (_, i) => i / 20) }
		);
		const menu = new IntersectionObserver(
			(seen) => {
				for (const { target, isIntersecting } of seen) pages.find((p) => p.el === target)!.up = isIntersecting;
				const i = pages.findLastIndex((p) => p.up);
				if (i < 0) return;
				this.night = pages[i].night;
				// The last page belongs to no part.
				this.at = i < pages.length - 1 ? pages.slice(0, i + 1).findLast((p) => p.at)?.at : undefined;
			},
			{ rootMargin: '-36px 0px -90% 0px' }
		);
		for (const { el } of pages) {
			sight.observe(el);
			menu.observe(el);
		}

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
		const later = () => {
			clearTimeout(wait);
			if (!this.calm && !finger) wait = setTimeout(settle, 150);
		};
		const touch = (down: boolean) => () => {
			finger = down;
			later();
		};
		addEventListener(
			'scroll',
			() => {
				way = Math.sign(scrollY - was) || way;
				was = scrollY;
				later();
			},
			quiet
		);
		addEventListener('wheel', later, quiet);
		addEventListener('touchstart', touch(true), quiet);
		addEventListener('touchend', touch(false), quiet);
		addEventListener('touchcancel', touch(false), quiet);

		// What has the focus may be under a later page, and the browser thinks it can be seen.
		addEventListener(
			'focusin',
			(e) => {
				const page = pages.find((p) => p.el.contains(e.target as Node));
				if (page && !page.live) scrollTo({ top: page.start.offsetTop, behavior: 'instant' });
			},
			quiet
		);

		// The blocks blink, one at a time. Whichever it is, so from here and not from each of them.
		let wink: ReturnType<typeof setTimeout>;
		const blink = () => {
			const all = document.querySelectorAll('.live .eyes');
			const eyes = all[Math.floor(Math.random() * all.length)];
			eyes?.classList.add('blink');
			setTimeout(() => eyes?.classList.remove('blink'), 90);
			wink = setTimeout(blink, 4000 + Math.random() * 3000);
		};
		if (!this.calm) blink();

		this.ready = true;
		return () => {
			stop.abort();
			sight.disconnect();
			menu.disconnect();
			clearTimeout(wait);
			clearTimeout(wink);
		};
	}
}

export const book = () => getContext<Book>('book');
export const leaf = () => getContext<Leaf>('page');
