import { error, json } from '@sveltejs/kit';
import { ROOM } from '#lib/link.ts';
import { callOf } from '#lib/livekit.ts';
import type { RequestHandler } from './$types';

/**
 * How many people are in a call, to show before joining. No names: anything a link was pasted into
 * can ask this, without anyone in the call noticing.
 */
export const GET: RequestHandler = async ({ params }) => {
	if (!ROOM.test(params.room)) error(400, 'not a call link');
	try {
		const call = await callOf(params.room);
		const told = { here: call?.here.length ?? 0, locked: !!call?.door.locked, full: !!call?.full };
		return json(told, { headers: { 'cache-control': 'no-store' } });
	} catch (e) {
		console.error(e);
		error(503, 'the call server is down');
	}
};
