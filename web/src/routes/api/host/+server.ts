import { error, json } from '@sveltejs/kit';
import { shows, waits } from '#lib/door.ts';
import { hosts, leads, roomOf, starter } from '#lib/entry.ts';
import { guard, inTurn } from '#lib/guard.ts';
import { callOf, doorOf, identityIn, permit, rooms } from '#lib/livekit.ts';
import { answer, waiting } from '#lib/queue.ts';
import type { RequestHandler } from './$types';

/**
 * What only whoever started a call can do: lock it, remove someone, which locks it too, let in
 * those who wait, say who shows their screen, and make someone a co-host. A co-host has no secret,
 * only `again`, the token they came with. They let people in, and end what someone shows.
 */
export const POST: RequestHandler = async ({ request }) => {
	const body = await request.json().catch(() => null);
	if (typeof body?.host !== 'string' && typeof body?.again !== 'string') error(400, 'no secret');
	const room = typeof body.room === 'string' ? body.room : roomOf(String(body.host));
	return inTurn(room, async () => {
		// Asked in turn, or someone who is no longer a co-host could still let people in.
		if (!hosts(body.host, room) && !(await helps(room, body))) error(403, 'not your call');
		if (body.queue === true) return json(waiting(room), { headers: { 'cache-control': 'no-store' } });
		if (typeof body.deny === 'string') answer(room, body.deny, 'no');
		else if (typeof body.admit === 'string') await admit(room, body.admit);
		else await change(room, body);
		void guard(room);
		return new Response(null, { status: 204 });
	});
};

/** Whether a co-host asks who is in the call right now, and for something they may do. */
async function helps(room: string, { again, queue, admit, deny, stop }: Record<string, unknown>) {
	if (typeof again !== 'string' || (queue !== true && ![admit, deny, stop].some((id) => typeof id === 'string'))) return false;
	const id = await identityIn(again, room);
	const here = (id && (await callOf(room))?.people) || [];
	// Not even they end what the host shows.
	return here.some((person) => person.identity === id && leads(person)) && !here.some((person) => person.identity === stop && starter(person));
}

/** Lets in one of those who wait, or `all` of them. */
async function admit(room: string, who: string) {
	const call = await callOf(room);
	if (!call) error(404, 'no such call');
	const { door, here, most } = call;
	const ids = waiting(room).map(({ id }) => id).filter((id) => who === 'all' || who === id);
	if (!ids.length) error(404, 'nobody is waiting');
	if (most && here.length + ids.length > most) error(409, 'the call is full');
	door.admitted.push(...ids);
	if (door.locked) door.inside.push(...ids);
	// Known before they come, or they'd be put out again.
	await rooms.updateRoomMetadata(room, JSON.stringify(door));
	for (const id of ids) answer(room, id, 'in');
}

type Change = { locked?: unknown; remove?: unknown; waits?: unknown; show?: unknown; stop?: unknown; cohost?: unknown; on?: unknown };

async function change(room: string, { locked, remove, waits: wait, show, stop, cohost, on }: Change) {
	const door = await doorOf(room);
	if (!door) error(404, 'no such call');
	if (typeof stop === 'string' || typeof cohost === 'string') {
		const person = (await rooms.listParticipants(room)).find(({ identity }) => identity === (stop ?? cohost));
		if (!person) error(404, 'they left');
		const id = person.identity;
		if (typeof stop === 'string') {
			await permit(room, id, false);
			if (shows(door, id, leads(person))) await permit(room, id, true);
		} else await permit(room, id, shows(door, id, on === true || starter(person)), { cohost: on === true ? 'yes' : '' });
		return;
	}

	const was = { locked: door.locked, waits: waits(room, door) };
	if (typeof locked === 'boolean') door.locked = locked;
	if (typeof wait === 'boolean') door.waits = wait;
	if (typeof show === 'string') door.show = show === 'anyone' ? undefined : show;
	if (typeof remove === 'string') {
		// Otherwise they'd walk back in with the link they still have.
		door.locked = true;
		if (!door.removed.includes(remove)) door.removed.push(remove);
	}
	const locks = door.locked && !was.locked;
	const holds = waits(room, door) && !was.waits;
	if (locks || holds) {
		const here = (await rooms.listParticipants(room)).map((person) => person.identity);
		if (locks) door.inside = here;
		if (holds) door.admitted = here;
	}
	// Locked first, so there is no moment to slip back in.
	await rooms.updateRoomMetadata(room, JSON.stringify(door));
	if (typeof remove === 'string')
		await rooms.removeParticipant(room, remove).catch((e) => console.error(e));
	if (typeof show === 'string') {
		const here = await rooms.listParticipants(room);
		// Someone may be leaving just now.
		await Promise.all(here.map((person) => permit(room, person.identity, shows(door, person.identity, leads(person))).catch((e) => console.error(e))));
	}
	// Nobody has to wait any more.
	if (was.waits && !waits(room, door) && !door.locked) for (const { id } of waiting(room)) answer(room, id, 'in');
}
