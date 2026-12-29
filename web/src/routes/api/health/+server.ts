import { error, text } from '@sveltejs/kit';
import { rooms } from '#lib/livekit.ts';
import type { RequestHandler } from './$types';

/** For whatever watches the server. */
export const GET: RequestHandler = async () => {
	await rooms.listRooms(['none']).catch((e) => {
		console.error(e);
		error(503, 'the call server is down');
	});
	return text('ok', { headers: { 'cache-control': 'no-store' } });
};
