import { LIVEKIT_API_KEY, LIVEKIT_API_SECRET, LIVEKIT_INTERNAL_URL, LIVEKIT_URL } from '$app/env/private';
import { RoomServiceClient, ServerError } from 'livekit-server-sdk';
import { readDoor } from './door.ts';

// In the bundled deployment the SFU is on localhost. Avoid public DNS and TLS for admin RPCs.
export const rooms = new RoomServiceClient(LIVEKIT_INTERNAL_URL ?? LIVEKIT_URL.replace(/^ws/, 'http'), LIVEKIT_API_KEY, LIVEKIT_API_SECRET);

/** Room metadata doesn't need a second RPC for the participant list. */
export async function doorOf(room: string) {
	const [found] = await rooms.listRooms([room]);
	return found ? readDoor(found.metadata) : undefined;
}

/** The same, with who is in it, and whether the server has room for more. */
export async function callOf(room: string) {
	const [found] = await rooms.listRooms([room]);
	if (!found) return;
	// The count that comes with a room is some seconds old; a room can also end between RPCs.
	try {
		const here = (await rooms.listParticipants(room)).map((person) => person.identity);
		const most = found.maxParticipants;
		return { door: readDoor(found.metadata), here, most, full: !!most && here.length >= most };
	} catch (e) {
		if (e instanceof ServerError && e.code === 'not_found') return;
		throw e;
	}
}

// A crowd of incoming guests can ask at the same time. Share only in-flight public previews;
// token issuance always gets its own fresh snapshot, and nothing survives a completed read.
const looking = new Map<string, ReturnType<typeof callOf>>();
export function previewOf(room: string) {
	const pending = looking.get(room);
	if (pending) return pending;
	const next = callOf(room).finally(() => looking.delete(room));
	looking.set(room, next);
	return next;
}
