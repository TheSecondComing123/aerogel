import { error } from '@sveltejs/kit';
import { roomOf } from '#lib/entry.ts';
import { doorOf, rooms } from '#lib/livekit.ts';
import type { RequestHandler } from './$types';

/** What only whoever started a call can do: lock it, and remove someone, which locks it too. */
export const POST: RequestHandler = async ({ request }) => {
	const body = await request.json().catch(() => null);
	if (typeof body?.host !== 'string') error(400, 'no secret');
	const room = roomOf(body.host);
	const door = await doorOf(room);
	if (!door) error(404, 'no such call');

	if (typeof body.locked === 'boolean') door.locked = body.locked;
	if (typeof body.remove === 'string') {
		// Otherwise they'd walk back in with the link they still have.
		door.locked = true;
		if (!door.removed.includes(body.remove)) door.removed.push(body.remove);
	}
	// Locked first, so there is no moment to slip back in.
	await rooms.updateRoomMetadata(room, JSON.stringify(door));
	if (typeof body.remove === 'string')
		await rooms.removeParticipant(room, body.remove).catch((e) => console.error(e));
	return new Response(null, { status: 204 });
};
