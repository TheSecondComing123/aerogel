// Who waits to be let into a call. Only in memory: if this server starts again, whoever still
// waits asks again by themselves, and nobody comes in by it.

type Guest = {
	/** Who they are in the call, once let in. What they wait with is a ticket only they know. */
	id: string;
	name: string;
	/** What they ask from, as limit.ts counts it. */
	from: string;
	answer?: 'in' | 'no';
	/** When they last asked, and what tells them now, while they do. */
	seen: number;
	wake?: () => void;
};

/** How many can wait for one call. */
const MOST = 20;
/** Someone who hasn't asked again for this long has left. */
const GONE = 15_000;

const queues = new Map<string, Map<string, Guest>>();
let changes = 0;
/** The last change to each queue. */
const changed = new Map<string, number>();

/** The queue of a call, without those who left. */
function queue(room: string, now = Date.now()) {
	const guests = queues.get(room) ?? new Map<string, Guest>();
	for (const [ticket, { seen, wake }] of guests)
		if (!wake && now - seen > GONE) {
			guests.delete(ticket);
			changed.set(room, ++changes);
		}
	if (!guests.size) {
		queues.delete(room);
		changed.delete(room);
	}
	return guests;
}

/** Another number whenever someone comes, leaves or is answered. */
export function turnOf(room: string, now?: number) {
	queue(room, now);
	return changed.get(room) ?? 0;
}

/** Those still waiting, first come first. */
export function waiting(room: string, now?: number) {
	return [...queue(room, now).values()].filter(({ answer }) => !answer).map(({ id, name }) => ({ id, name }));
}

/** Joins the queue. What comes back is needed to hear the answer, or nothing if too many wait. */
export function knock(room: string, name: string, now = Date.now(), from = '') {
	// Nobody else would look after a call that never starts.
	for (const other of queues.keys()) queue(other, now);
	const guests = queue(room, now);
	if (guests.size >= MOST) {
		// A class behind one address may fill it, but nobody can keep all others out: whoever takes
		// the most places gives up their last.
		const places = Map.groupBy([...guests].filter(([, guest]) => !guest.answer), ([, guest]) => guest.from);
		const most = [...places.values()].reduce((a, b) => (b.length > a.length ? b : a), []);
		if (most.length <= (places.get(from)?.length ?? 0) + 1) return;
		const [last, guest] = most.at(-1)!;
		guests.delete(last);
		guest.wake?.();
	}
	const ticket: string = crypto.randomUUID();
	queues.set(room, guests.set(ticket, { id: crypto.randomUUID(), name, from, seen: now }));
	changed.set(room, ++changes);
	return ticket;
}

/**
 * What the host said, which can take a while, or nothing if nobody waits with this ticket.
 * `cut` says when their line is gone.
 */
export async function hear(room: string, ticket: string, patience: number, cut?: AbortSignal) {
	const guest = queue(room).get(ticket);
	if (!guest) return;
	if (!guest.answer) {
		let wake!: () => void;
		const woken = new Promise<void>((done) => (wake = done));
		guest.wake = wake;
		const timer = setTimeout(wake, patience);
		cut?.addEventListener('abort', wake);
		await woken;
		clearTimeout(timer);
		// They may have asked again meanwhile, on a new connection.
		if (guest.wake === wake) guest.wake = undefined;
		guest.seen = Date.now();
	}
	return { id: guest.id, answer: guest.answer };
}

/** Tells someone who waits. */
export function answer(room: string, id: string, said: 'in' | 'no') {
	const guest = [...queue(room).values()].find((guest) => guest.id === id && !guest.answer);
	if (!guest) return;
	guest.answer = said;
	guest.wake?.();
	changed.set(room, ++changes);
}
