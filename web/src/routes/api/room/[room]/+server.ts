import { error, json } from '@sveltejs/kit';
import { readDoor, waits } from '#lib/door.ts';
import { guard, needed } from '#lib/guard.ts';
import { ROOM } from '#lib/link.ts';
import { previewOf } from '#lib/livekit.ts';
import type { RequestHandler } from './$types';

/**
 * How many people are in a call, to show before joining. No names: anything a link was pasted into
 * can ask this, without anyone in the call noticing.
 */
export const GET: RequestHandler = async ({ params }) => {
	if (!ROOM.test(params.room)) error(400, 'not a call link');
	try {
		const call = await previewOf(params.room);
		// We may have started again since it was locked.
		const door = call?.door ?? readDoor();
		if (needed(params.room, door)) void guard(params.room);
		// Who waits learns nothing of who is inside.
		if (waits(params.room, door)) return json({ here: 0, locked: door.locked, full: false, waits: true }, { headers: { 'cache-control': 'no-store' } });
		const told = { here: call?.here.length ?? 0, locked: door.locked, full: !!call?.full };
		return json(told, { headers: { 'cache-control': 'no-store' } });
	} catch (e) {
		console.error(e);
		error(503, 'the call server is down');
	}
};
