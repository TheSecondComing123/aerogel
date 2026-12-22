import { LIVEKIT_API_KEY, LIVEKIT_API_SECRET, LIVEKIT_URL } from '$app/env/private';
import { RoomServiceClient } from 'livekit-server-sdk';
import { readDoor } from './door.ts';

export const rooms = new RoomServiceClient(LIVEKIT_URL.replace(/^ws/, 'http'), LIVEKIT_API_KEY, LIVEKIT_API_SECRET);

/** Whether a call is locked, and who was removed from it. Undefined if nobody is in it. */
export async function doorOf(room: string) {
	const [found] = await rooms.listRooms([room]);
	return found && readDoor(found.metadata);
}
