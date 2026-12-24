// The call server lets anyone in who has a token, and a token works for ten minutes, whatever
// happened since. So a call that is locked, that someone was removed from, or where people wait to
// be let in, is looked after here.
import { type Door, readDoor, waits } from './door.ts';
import { due, starter } from './entry.ts';
import { doorOf, rooms } from './livekit.ts';
import { turnOf } from './queue.ts';

const EVERY = 1000;
/** The first one in has a token before there is a call. */
const ARRIVES = 30_000;

export const needed = (room: string, door: Door) => door.locked || door.removed.length > 0 || waits(room, door);

/** Changes still being made, by room. One at a time, or the later would undo the earlier. */
const busy = new Map<string, Promise<unknown>>();

export async function inTurn<T>(room: string, change: () => Promise<T>) {
	const turn = (busy.get(room) ?? Promise.resolve()).catch(() => {}).then(change);
	busy.set(room, turn);
	try {
		return await turn;
	} finally {
		if (busy.get(room) === turn) busy.delete(room);
	}
}

const watched = new Set<string>();

/** Looks after a call for as long as it needs it. */
export async function guard(room: string) {
	if (watched.has(room)) return;
	watched.add(room);
	let seen = Date.now();
	for (let on = true; on; ) {
		await new Promise((later) => setTimeout(later, EVERY).unref());
		try {
			on = await inTurn(room, async () => {
				const door = await doorOf(room);
				if (!door) return waits(room, readDoor()) && Date.now() - seen < ARRIVES;
				if (!needed(room, door)) return false;
				const here = await rooms.listParticipants(room);
				if (here.some(starter)) seen = Date.now();
				const { out, stuck } = due(room, door, here, Date.now() - seen);
				await Promise.all(out.map((id) => rooms.removeParticipant(room, id).catch((e) => console.error(e))));
				const knocks = turnOf(room);
				if (stuck || (waits(room, door) && knocks !== door.knocks))
					await rooms.updateRoomMetadata(room, JSON.stringify({ ...door, locked: door.locked && !stuck, knocks }));
				return true;
			});
		} catch (e) {
			// The call server is away. It may be back.
			console.error(e);
		}
	}
	watched.delete(room);
}

/** Recover guards after a web-process restart, even if nobody opens a join page.
 * The SFU may start after the web server. Retry discovery without blocking HTTP startup.
 */
export async function recoverGuards() {
	let delay = EVERY;
	for (;;) {
		try {
			for (const room of await rooms.listRooms()) {
				if (needed(room.name, readDoor(room.metadata))) void guard(room.name);
			}
			return;
		} catch (e) {
			console.error('recovering call guards:', e);
			await new Promise((later) => setTimeout(later, delay).unref());
			delay = Math.min(delay * 2, 30_000);
		}
	}
}
