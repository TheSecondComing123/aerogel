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

/** Audio-only receiver counters and the RTT of the active ICE path. Missing optional
 * concealment fields are not evidence of silence or a bad connection. */
export function hearing(stats: RTCStatsReport) {
	const audio = [...stats.values()].find(stat => stat.type === 'inbound-rtp' && stat.kind === 'audio');
	if (!audio || ![audio.concealedSamples, audio.silentConcealedSamples, audio.totalSamplesReceived].every(Number.isFinite))
		return;
	const pair = stats.get(stats.get(audio.transportId)?.selectedCandidatePairId);
	const trip = pair?.currentRoundTripTime;
	return {
		id: audio.id as string,
		heard: { missing: Math.max(0, audio.concealedSamples - audio.silentConcealedSamples), all: audio.totalSamplesReceived as number },
		trip: Number.isFinite(trip) && trip >= 0 ? trip * 1000 : 0
	};
}

export class Patience {
	#before?: Heard;
	#until = 0;
	#id?: string;
	#delay = 0;

	/** How long to wait, in ms, or null for as long as the browser thinks best. */
	next(heard: Heard | undefined, trip: number, now: number, id?: string) {
		if (!heard) {
			this.#before = undefined;
			return now < this.#until ? this.#delay : null;
		}
		const before = this.#before;
		const same = before && this.#id === id && heard.all >= before.all && heard.missing >= before.missing;
		const all = same ? heard.all - before.all : 0;
		const missing = same ? heard.missing - before.missing : 0;
		this.#id = id;
		this.#before = heard;
		if (all > 0 && missing > all * FINE) this.#until = now + HOLDS;
		this.#delay = Math.min(WAIT + trip, MOST);
		return now < this.#until ? this.#delay : null;
	}
}
