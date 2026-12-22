import { error } from '@sveltejs/kit';
import { roomOf } from '#lib/entry.ts';
import { doorOf, rooms } from '#lib/livekit.ts';
import type { RequestHandler } from './$types';

/** Changes still being made, by room. One at a time, or the later would undo the earlier. */
const busy = new Map<string, Promise<unknown>>();

/** What only whoever started a call can do: lock it, and remove someone, which locks it too. */
export const POST: RequestHandler = async ({ request }) => {
	const body = await request.json().catch(() => null);
	if (typeof body?.host !== 'string') error(400, 'no secret');
	const room = roomOf(body.host);
	const turn = (busy.get(room) ?? Promise.resolve()).catch(() => {}).then(() => change(room, body));
	busy.set(room, turn);
	try {
		await turn;
	} finally {
		if (busy.get(room) === turn) busy.delete(room);
	}
	return new Response(null, { status: 204 });
};

async function change(room: string, { locked, remove }: { locked?: unknown; remove?: unknown }) {
	const door = await doorOf(room);
	if (!door) error(404, 'no such call');

	const was = door.locked;
	if (typeof locked === 'boolean') door.locked = locked;
	if (typeof remove === 'string') {
		// Otherwise they'd walk back in with the link they still have.
		door.locked = true;
		if (!door.removed.includes(remove)) door.removed.push(remove);
	}
	if (door.locked && !was)
		door.inside = (await rooms.listParticipants(room)).map((person) => person.identity);
	// Locked first, so there is no moment to slip back in.
	await rooms.updateRoomMetadata(room, JSON.stringify(door));
	if (typeof remove === 'string')
		await rooms.removeParticipant(room, remove).catch((e) => console.error(e));
}
