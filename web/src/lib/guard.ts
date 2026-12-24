// The call server lets anyone in who has a token, and a token works for ten minutes, whatever
// happened since. So a call that is locked, or that someone was removed from, is looked after here.
import { readDoor } from './door.ts';
import { due, starter } from './entry.ts';
import { doorOf, rooms } from './livekit.ts';

const EVERY = 1000;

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
				if (!door || !(door.locked || door.removed.length)) return false;
				const here = await rooms.listParticipants(room);
				if (here.some(starter)) seen = Date.now();
				const { out, stuck } = due(door, here, Date.now() - seen);
				await Promise.all(out.map((id) => rooms.removeParticipant(room, id).catch((e) => console.error(e))));
				if (stuck) await rooms.updateRoomMetadata(room, JSON.stringify({ ...door, locked: false }));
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
				const door = readDoor(room.metadata);
				if (door.locked || door.removed.length) void guard(room.name);
			}
			return;
		} catch (e) {
			console.error('recovering call guards:', e);
			await new Promise((later) => setTimeout(later, delay).unref());
			delay = Math.min(delay * 2, 30_000);
		}
	}
}
