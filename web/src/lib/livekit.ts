import { LIVEKIT_API_KEY, LIVEKIT_API_SECRET, LIVEKIT_URL } from '$app/env/private';
import { RoomServiceClient } from 'livekit-server-sdk';
import { readDoor } from './door.ts';

export const rooms = new RoomServiceClient(LIVEKIT_URL.replace(/^ws/, 'http'), LIVEKIT_API_KEY, LIVEKIT_API_SECRET);

/** Whether a call is locked, and who was removed from it. Undefined if nobody is in it. */
export async function doorOf(room: string) {
	return (await callOf(room))?.door;
}

/** The same, with who is in it, and whether the server has room for more. */
export async function callOf(room: string) {
	const [found] = await rooms.listRooms([room]);
	if (!found) return;
	// The count that comes with a room is some seconds old.
	const here = (await rooms.listParticipants(room)).map((person) => person.identity);
	return { door: readDoor(found.metadata), here, full: !!found.maxParticipants && here.length >= found.maxParticipants };
}
