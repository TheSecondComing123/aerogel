import type { Track } from 'livekit-client';

/** LiveKit emits Unsubscribed before replacing/clearing publication.track.
 * Read the settled SDK state once per event stack, never from a retired room. */
export function settledRoomUpdate(current: () => boolean, update: () => void) {
	let queued = false;
	return () => {
		if (queued || !current()) return;
		queued = true;
		queueMicrotask(() => {
			queued = false;
			if (current()) update();
		});
	};
}

/** SDK may retain a track while an unsubscribe is still in flight. Never use
 * that handle as an eligible picture after permission, mute or subscription changes. */
export function visiblePicture(publication?: { isEncrypted: boolean; isSubscribed: boolean; isMuted: boolean; track?: Track }) {
	return publication?.isEncrypted && publication.isSubscribed && !publication.isMuted ? publication.track : undefined;
}

/** Audio elements have no Svelte tile. Keep exact ownership rather than relying
 * on track.detach() to return them after the SDK already detached the track. */
export class Speakers {
	#elements = new Map<Track, HTMLMediaElement>();
	readonly container: HTMLElement;
	constructor(container: HTMLElement) { this.container = container; }

	add(track: Track) {
		if (this.#elements.has(track)) return;
		const element = track.attach();
		this.#elements.set(track, element);
		this.container.append(element);
	}

	remove(track: Track) {
		const element = this.#elements.get(track);
		if (!element) return;
		this.#elements.delete(track);
		try {
			if (track.attachedElements.includes(element)) track.detach(element);
		} finally {
			element.remove();
		}
	}

	sync(wanted: Set<Track>) {
		for (const track of this.#elements.keys()) if (!wanted.has(track)) this.remove(track);
		for (const track of wanted) this.add(track);
	}

	clear() {
		this.sync(new Set());
	}
}
