import { LIVEKIT_API_KEY, LIVEKIT_API_SECRET, LIVEKIT_INTERNAL_URL, LIVEKIT_URL } from '$app/env/private';
import { RoomServiceClient, ServerError, TokenVerifier, TrackSource } from 'livekit-server-sdk';
import { readDoor } from './door.ts';

// In the bundled deployment the SFU is on localhost. Avoid public DNS and TLS for admin RPCs.
export const rooms = new RoomServiceClient(LIVEKIT_INTERNAL_URL ?? LIVEKIT_URL.replace(/^ws/, 'http'), LIVEKIT_API_KEY, LIVEKIT_API_SECRET);

/** All that both ends show. Anything else would be there without anyone knowing. */
export const sources = (shows: boolean) => [TrackSource.CAMERA, TrackSource.MICROPHONE, ...(shows ? [TrackSource.SCREEN_SHARE, TrackSource.SCREEN_SHARE_AUDIO] : [])];

/** Who a token was for. It is ours or it isn't, but it may have run out during a long call. */
export async function identityIn(token: string, room: string) {
	try {
		const claims = await new TokenVerifier(LIVEKIT_API_KEY, LIVEKIT_API_SECRET).verify(token, '12h');
		if (claims.video?.room === room) return claims.sub;
	} catch {
		// Someone new, then.
	}
}

/** Lets someone in the call show their screen, or takes it down. The rest has to be said again too. */
export const permit = (room: string, id: string, shows: boolean, attributes?: Record<string, string>) =>
	rooms.updateParticipant(room, id, {
		attributes,
		permission: { canSubscribe: true, canPublish: true, canPublishData: true, canPublishSources: sources(shows) }
	});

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
		const people = await rooms.listParticipants(room);
		const here = people.map((person) => person.identity);
		const most = found.maxParticipants;
		return { door: readDoor(found.metadata), people, here, most, full: !!most && here.length >= most };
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
