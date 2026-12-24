import { error, json } from '@sveltejs/kit';
import { readDoor, waits } from '#lib/door.ts';
import { hosts } from '#lib/entry.ts';
import { guard, needed } from '#lib/guard.ts';
import { ROOM } from '#lib/link.ts';
import { previewOf } from '#lib/livekit.ts';
import { waiting } from '#lib/queue.ts';
import type { RequestHandler } from './$types';

/**
 * How many people are in a call, to show before joining. No names: anything a link was pasted into
 * can ask this, without anyone in the call noticing.
 */
export const GET: RequestHandler = async ({ params, request }) => {
	if (!ROOM.test(params.room)) error(400, 'not a call link');
	try {
		const call = await previewOf(params.room);
		// We may have started again since it was locked.
		const door = call?.door ?? readDoor();
		if (needed(params.room, door)) void guard(params.room);
		const everything = { here: call?.here.length ?? 0, locked: door.locked, full: !!call?.full };
		const waited = waits(params.room, door);
		// Not in the address, which ends up in logs.
		const host = hosts(request.headers.get('authorization')?.replace(/^Bearer /, ''), params.room);
		// Who waits learns nothing of who is inside.
		const told = !waited
			? everything
			: { ...everything, waits: true, ...(host ? { waiting: waiting(params.room).length } : { here: 0, full: false }) };
		return json(told, { headers: { 'cache-control': 'no-store' } });
	} catch (e) {
		console.error(e);
		error(503, 'the call server is down');
	}
};
