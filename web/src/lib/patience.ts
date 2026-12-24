/**
 * What gets lost on the way is sent again, but by then the browser has often played past it. For
 * someone whose sound has gaps we wait a little longer before playing what they send.
 */
export const EVERY = 4000;
/** The share of a stretch of sound that may be missing. */
const FINE = 0.01;
/** How long it lasts. Whoever lost some will lose more. */
const HOLDS = 120_000;
/** In ms. With 150 what is sent again still came too late, measured with 5% lost and 50 ms there and back. */
const WAIT = 150;
/** Longer than this people talk over each other. */
const MOST = 400;

/** So far, in samples. */
type Heard = { missing: number; all: number };

export class Patience {
	#before?: Heard;
	#until = 0;

	/** How long to wait, in ms, or null for as long as the browser thinks best. */
	next(heard: Heard, trip: number, now: number) {
		const all = Math.max(0, heard.all - (this.#before?.all ?? heard.all));
		const missing = Math.max(0, heard.missing - (this.#before?.missing ?? heard.missing));
		this.#before = heard;
		if (missing > all * FINE) this.#until = now + HOLDS;
		return now < this.#until ? Math.min(WAIT + trip, MOST) : null;
	}
}
