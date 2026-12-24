import { LIVEKIT_API_KEY, LIVEKIT_API_SECRET, LIVEKIT_URL } from '$app/env/private';
import { error, json } from '@sveltejs/kit';
import { AccessToken, TokenVerifier, TrackSource } from 'livekit-server-sdk';
import { guard, needed } from '#lib/guard.ts';
import { readDoor } from '#lib/door.ts';
import { hosts, refusal } from '#lib/entry.ts';
import { ROOM } from '#lib/link.ts';
import { callOf } from '#lib/livekit.ts';
import { hear, knock } from '#lib/queue.ts';
import type { RequestHandler } from './$types';

/** How long someone who waits hangs on before asking again. Proxies often cut a line at 30 s. */
const PATIENCE = 25_000;

/**
 * `again` is the last token someone had for this call, and `host` the secret of who started it.
 * `wait` says they know what to do with a ticket, and `ticket` is the one they have.
 */
export const POST: RequestHandler = async ({ request }) => {
	const body = await request.json().catch(() => null);
	const room = body?.room;
	const name = typeof body?.name === 'string' ? body.name.trim() : '';
	if (typeof room !== 'string' || !ROOM.test(room)) error(400, 'not a call link');
	if (!name || name.length > 40) error(400, 'a name has 1 to 40 letters');

	const before = typeof body.again === 'string' ? await identityIn(body.again, room) : undefined;
	const host = hosts(body.host, room);
	const call = await callOf(room).catch((e) => {
		console.error(e);
		error(503, 'the call server is down');
	});
	const door = call?.door ?? readDoor();
	if (needed(room, door)) void guard(room);
	const refused = refusal(room, door, before, host);
	let admitted: string | undefined;
	if (refused?.status === 202) {
		// An older app can't wait. Locked is the nearest it knows.
		if (body.wait !== true) error(423, refused.message);
		const heard = typeof body.ticket === 'string' ? await hear(room, body.ticket, PATIENCE, request.signal) : undefined;
		if (heard?.answer === 'no') error(410, 'the host said no');
		if (heard?.answer === 'in') admitted = heard.id;
		else {
			const ticket = heard ? body.ticket : knock(room, name);
			if (!ticket) error(409, 'too many people are waiting');
			return json({ ticket }, { status: 202 });
		}
	} else if (refused) error(refused.status, refused.message);
	// Someone coming back takes their own place.
	if (!admitted && call?.full && !(before && call.here.includes(before))) error(409, 'the call is full');

	const token = new AccessToken(LIVEKIT_API_KEY, LIVEKIT_API_SECRET, {
		identity: admitted ?? before ?? crypto.randomUUID(),
		name,
		// For all to see, and nobody can say it of themselves.
		attributes: host ? { host: 'yes' } : {},
		// Only to get in. LiveKit renews it for as long as someone stays.
		ttl: '10m'
	});
	token.addGrant({
		roomJoin: true,
		room,
		// All that both ends show. Anything else would be there without anyone knowing.
		canPublishSources: [TrackSource.CAMERA, TrackSource.MICROPHONE, TrackSource.SCREEN_SHARE],
		// For the chat. Both ends drop what isn't encrypted.
		canPublishData: true
	});
	return json({ url: LIVEKIT_URL, token: await token.toJwt() });
};

/** Who a token was for. It is ours or it isn't, but it may have run out during a long call. */
async function identityIn(token: string, room: string) {
	try {
		const claims = await new TokenVerifier(LIVEKIT_API_KEY, LIVEKIT_API_SECRET).verify(token, '12h');
		if (claims.video?.room === room) return claims.sub;
	} catch {
		// Someone new, then.
	}
}
