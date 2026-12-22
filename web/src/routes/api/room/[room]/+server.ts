import { error, json } from '@sveltejs/kit';
import { ROOM } from '#lib/link.ts';
import { doorOf, rooms } from '#lib/livekit.ts';
import type { RequestHandler } from './$types';

/**
 * How many people are in a call, to show before joining. No names: anything a link was pasted into
 * can ask this, without anyone in the call noticing.
 */
export const GET: RequestHandler = async ({ params }) => {
	if (!ROOM.test(params.room)) error(400, 'not a call link');
	try {
		const door = await doorOf(params.room);
		// The count that comes with a room is some seconds old.
		const here = door ? (await rooms.listParticipants(params.room)).length : 0;
		return json({ here, locked: !!door?.locked }, { headers: { 'cache-control': 'no-store' } });
	} catch (e) {
		console.error(e);
		error(503, 'the call server is down');
	}
};
