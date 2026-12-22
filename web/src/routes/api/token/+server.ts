import { LIVEKIT_API_KEY, LIVEKIT_API_SECRET, LIVEKIT_URL } from '$app/env/private';
import { error, json } from '@sveltejs/kit';
import { AccessToken, TrackSource } from 'livekit-server-sdk';
import { ROOM } from '#lib/link.ts';
import type { RequestHandler } from './$types';

// ponytail: anyone can ask for any number of tokens; limit it by address before this is public.
export const POST: RequestHandler = async ({ request }) => {
	const body = await request.json().catch(() => null);
	const room = body?.room;
	const name = typeof body?.name === 'string' ? body.name.trim() : '';
	if (typeof room !== 'string' || !ROOM.test(room)) error(400, 'not a call link');
	if (!name || name.length > 40) error(400, 'a name has 1 to 40 letters');

	const token = new AccessToken(LIVEKIT_API_KEY, LIVEKIT_API_SECRET, {
		identity: crypto.randomUUID(),
		name,
		// Only to get in. LiveKit renews it for as long as someone stays.
		ttl: '10m'
	});
	token.addGrant({
		roomJoin: true,
		room,
		// Anything else would play without showing: only the microphone counts as someone's sound.
		canPublishSources: [TrackSource.CAMERA, TrackSource.MICROPHONE],
		canPublishData: false
	});
	return json({ url: LIVEKIT_URL, token: await token.toJwt() });
};
