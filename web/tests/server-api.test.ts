// Tests the built HTTP server with a deterministic RoomService stand-in, not a media server.
// Check actual RPC counts, lock recovery after a process restart and the public/private URL split.
import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import { spawn } from 'node:child_process';
import { once } from 'node:events';
import { createServer, type Server } from 'node:http';
import { setTimeout as wait } from 'node:timers/promises';
import { test } from 'node:test';
import { TokenVerifier } from 'livekit-server-sdk';

async function listen(server: Server) {
	server.listen(0, '127.0.0.1');
	await once(server, 'listening');
	const address = server.address();
	assert(address && typeof address !== 'string');
	return address.port;
}
async function close(server: Server) {
	server.closeAllConnections();
	await new Promise<void>((resolve, reject) => server.close((e) => e ? reject(e) : resolve()));
}
async function until(check: () => Promise<boolean>, timeout = 8_000) {
	const end = Date.now() + timeout;
	while (Date.now() < end) {
		if (await check()) return;
		await wait(50);
	}
	throw new Error('timed out');
}

test('room service is local, lock recovery works, and host changes avoid duplicate RPCs', async () => {
	const publicUrl = 'wss://public.invalid';
	const secret = 'host-secret-for-test';
	const room = createHash('sha256').update(secret).digest('hex').slice(0, 20);
	const guarded = 'guardedroom';
	const vanished = 'vanishedroom';
	const broken = 'brokenroom';
	const call = { name: room, metadata: '{}', maxParticipants: 12 };
	const saved = { name: guarded, metadata: JSON.stringify({ locked: true, inside: ['owner', 'friend'], removed: ['blocked'] }), maxParticipants: 12 };
	// Where people wait to be let in, and the host is there.
	const lesson = `w${room}`;
	const waits = { name: lesson, metadata: '{}', maxParticipants: 3 };
	const people = new Map([
		[lesson, [{ identity: 'owner', attributes: { host: 'yes' } as Record<string, string> }]],
		[room, [{ identity: 'owner', attributes: { host: 'yes' } }]],
		[guarded, [{ identity: 'owner', attributes: { host: 'yes' } }, { identity: 'friend', attributes: {} }, { identity: 'blocked', attributes: {} }, { identity: 'late', attributes: {} }]]
	]);
	const calls: { method: string, room?: string }[] = [];
	const removed: string[] = [];
	const permitted: [string, string[]][] = [];
	// Hold a host revocation before the SFU commits it. A concurrent co-host
	// action must wait for the same room turn before checking its authority.
	let revokeGate: { id: string; paused: boolean; entered: () => void; release: Promise<void>; read: () => void } | undefined;
	const mock = createServer(async (req, res) => {
		try {
			let data = '';
			for await (const chunk of req) data += chunk;
			const body = JSON.parse(data);
			await wait(30); // Make overlapping previews deterministic.
			const method = req.url!.split('/').at(-1)!;
			calls.push({ method, room: body.room ?? body.names?.[0] });
			res.setHeader('content-type', 'application/json');
			const respond = (value: unknown) => res.end(JSON.stringify(value));
			const rpcError = (status: number, code: string) => {
				res.statusCode = status;
				respond({ code, msg: 'test failure' });
			};
			const rooms = [call, waits, saved, { name: vanished, metadata: '{}' }, { name: broken, metadata: '{}' }];
			switch (method) {
				case 'ListRooms':
					return respond({ rooms: body.names?.length ? rooms.filter((r) => body.names.includes(r.name)) : rooms });
				case 'ListParticipants':
					if (body.room === lesson && revokeGate?.paused) revokeGate.read();
					if (body.room === vanished) return rpcError(404, 'not_found');
					if (body.room === broken) return rpcError(503, 'unavailable');
					return respond({ participants: people.get(body.room) ?? [] });
				case 'UpdateRoomMetadata':
					assert.ok([room, lesson].includes(body.room));
					const changed = body.room === room ? call : waits;
					changed.metadata = body.metadata;
					return respond(changed);
				case 'UpdateParticipant':
					if (revokeGate && body.room === lesson && body.identity === revokeGate.id && body.attributes?.cohost === '') {
						const held = revokeGate;
						held.paused = true;
						held.entered();
						await held.release;
						held.paused = false;
					}
					// Whatever isn't said here is taken away.
					assert.deepEqual([body.permission.canSubscribe, body.permission.canPublish, body.permission.canPublishData], [true, true, true]);
					permitted.push([body.identity, body.permission.canPublishSources]);
					Object.assign(people.get(body.room)!.find((p) => p.identity === body.identity)!.attributes, body.attributes);
					return respond({ identity: body.identity });
				case 'RemoveParticipant':
					removed.push(body.identity);
					people.set(body.room, (people.get(body.room) ?? []).filter((p) => p.identity !== body.identity));
					return respond({});
				default:
					return rpcError(404, 'not_found');
			}
		} catch (e) {
			res.statusCode = 500;
			res.end(JSON.stringify({ code: 'internal', msg: String(e) }));
		}
	});
	const sf = await listen(mock);
	const probe = createServer();
	const port = await listen(probe);
	await close(probe);
	const site = `http://127.0.0.1:${port}`;
	const app = spawn(process.execPath, ['build'], {
		env: { ...process.env, HOST: '127.0.0.1', PORT: String(port), ORIGIN: site,
			LIVEKIT_URL: publicUrl, LIVEKIT_INTERNAL_URL: `http://127.0.0.1:${sf}`,
			LIVEKIT_API_KEY: 'devkey', LIVEKIT_API_SECRET: 'secret' },
		stdio: ['ignore', 'pipe', 'pipe']
	});
	let logs = '';
	app.stdout.on('data', (d) => logs += d);
	app.stderr.on('data', (d) => logs += d);
	const post = (path: string, body: unknown) => fetch(site + path, {
		method: 'POST', headers: { 'content-type': 'application/json', accept: 'application/json' }, body: JSON.stringify(body)
	});
	try {
		await until(async () => fetch(site).then((r) => r.ok).catch(() => false));
		// A guarded room isn't visited through either public API. Recovery must still happen.
		await until(async () => removed.includes('blocked') && removed.includes('late'));
		assert.deepEqual(people.get(guarded)?.map((p) => p.identity), ['owner', 'friend']);
		assert.equal(calls.some((r) => r.method === 'ListRooms' && !r.room), true);
		// Exactly one participant list per poll, not the old metadata+participants+participants.
		const recovery = calls.filter((r) => r.room === guarded);
		assert.equal(recovery.filter((r) => r.method === 'ListParticipants').length,
			recovery.filter((r) => r.method === 'ListRooms').length);

		// Simultaneous public previews share one pair of SFU RPCs. No result is cached after it finishes.
		const previewStart = calls.length;
		const answers = await Promise.all(Array.from({ length: 10 }, async () =>
			(await fetch(site + '/api/room/' + room)).json()));
		assert.deepEqual(answers, Array.from({ length: 10 }, () => ({ here: 1, locked: false, full: false })));
		assert.deepEqual(calls.slice(previewStart).filter((r) => r.room === room).map((r) => r.method),
			['ListRooms', 'ListParticipants']);
		const count = calls.length;
		const locked = await post('/api/host', { host: secret, locked: true });
		assert.equal(locked.status, 204);
		assert.deepEqual(calls.slice(count).filter((r) => r.room === room).map((r) => r.method),
			['ListRooms', 'ListParticipants', 'UpdateRoomMetadata']);
		assert.equal((await post('/api/token', { room, name: 'Late' })).status, 423);
		const granted = await post('/api/token', { room, name: 'Host', host: secret });
		assert.equal(granted.status, 200);
		const token = await granted.json();
		assert.equal(token.url, publicUrl, 'the internal address must never reach the browser');
		const claims = await new TokenVerifier('devkey', 'secret').verify(token.token);
		assert.equal(claims.video?.room, room);
		const twoLines = await post('/api/token', { room, name: 'Eve\n[00:01] Maya', host: secret });
		assert.equal((await new TokenVerifier('devkey', 'secret').verify((await twoLines.json()).token)).name, 'Eve [00:01] Maya');

		// Waiting to be let in.
		const verify = async (response: Response) =>
			(await new TokenVerifier('devkey', 'secret').verify((await response.json()).token)).sub!;
		const host = (body: object, its = secret) => post('/api/host', { host: its, room: lesson, ...body });
		const queue = async () => (await (await host({ queue: true })).json()) as { id: string; name: string }[];
		const knock = (name: string, ticket?: string) => post('/api/token', { room: lesson, name, wait: true, ticket });
		assert.deepEqual(await (await fetch(site + '/api/room/' + lesson)).json(), { here: 0, locked: false, full: false, waits: true });
		assert.equal((await post('/api/token', { room: lesson, name: 'Old app' })).status, 423);
		const asked = await knock('Maya');
		assert.equal(asked.status, 202);
		const { ticket, ...rest } = await asked.json();
		assert.deepEqual(rest, {}, 'only a ticket');
		assert.equal((await host({ queue: true }, 'another secret')).status, 403);
		assert.equal((await host({ admit: 'all' }, 'another secret')).status, 403);
		const [maya] = await queue();
		assert.equal(maya.name, 'Maya');
		// The host's app hears that the queue changed.
		await until(async () => JSON.parse(waits.metadata).knocks > 0);
		const look = async (secret: string) =>
			(await fetch(`${site}/api/room/${lesson}`, { headers: { authorization: `Bearer ${secret}` } })).json();
		assert.deepEqual(await look(secret), { here: 1, locked: false, full: false, waits: true, waiting: 1 });
		assert.deepEqual(await look('another secret'), { here: 0, locked: false, full: false, waits: true });
		const held = knock('Maya', ticket);
		await wait(200);
		assert.equal((await host({ admit: maya.id })).status, 204);
		const letIn = await held;
		assert.equal(letIn.status, 200);
		const passed = letIn.clone();
		assert.equal(await verify(letIn), maya.id);
		assert.deepEqual(JSON.parse(waits.metadata).admitted, [maya.id]);
		people.get(lesson)!.push({ identity: maya.id, attributes: {} } as never, { identity: 'uninvited', attributes: {} } as never);
		await until(async () => removed.includes('uninvited'));
		assert.equal(removed.includes(maya.id), false);
		// Coming back, she needn't ask again.
		const again = (await passed.json()).token;
		assert.equal(await verify(await post('/api/token', { room: lesson, name: 'Maya', again })), maya.id);

		const theo = (await (await knock('Theo')).json()).ticket;
		assert.equal((await host({ deny: (await queue())[0].id })).status, 204);
		assert.equal((await knock('Theo', theo)).status, 410);
		assert.deepEqual(await queue(), []);
		assert.equal((await host({ admit: 'all' })).status, 404);
		await knock('Ben');
		await knock('Cleo');
		assert.equal((await host({ admit: 'all' })).status, 409, 'two more than fit');
		assert.equal((await queue()).length, 2);
		// Nobody has to wait any more.
		assert.equal((await host({ waits: false })).status, 204);
		assert.equal((await post('/api/token', { room: lesson, name: 'Dana' })).status, 200);
		assert.deepEqual(await queue(), []);

		// Who shows their screen.
		const [some, all] = [['CAMERA', 'MICROPHONE'], ['CAMERA', 'MICROPHONE', 'SCREEN_SHARE', 'SCREEN_SHARE_AUDIO']];
		const maySend = async (token: string) =>
			(await new TokenVerifier('devkey', 'secret').verify(token)).video!.canPublishSources!.length;
		assert.equal((await host({ show: 'hosts' })).status, 204);
		assert.deepEqual(permitted.splice(0).sort(), [[maya.id, some], ['owner', all]].sort());
		assert.equal(JSON.parse(waits.metadata).show, 'hosts');
		const back = async () => (await (await post('/api/token', { room: lesson, name: 'Maya', again })).json()).token;
		assert.equal(await maySend(await back()), 2, 'coming back is no way around it');
		assert.equal((await host({ show: maya.id })).status, 204);
		assert.deepEqual(permitted.splice(0).sort(), [[maya.id, all], ['owner', all]].sort());
		assert.equal(await maySend(await back()), 4);
		assert.equal((await host({ stop: maya.id })).status, 204);
		assert.deepEqual(permitted.splice(0), [[maya.id, some], [maya.id, all]], 'she may again, but has to start it');
		assert.equal((await host({ show: 'anyone' })).status, 204);
		assert.equal('show' in JSON.parse(waits.metadata), false);
		assert.equal((await host({ stop: maya.id }, 'another secret')).status, 403);

		// A co-host lets people in too, and only while they are in the call.
		const helper = (body: object) => post('/api/host', { again, room: lesson, ...body });
		assert.equal((await host({ waits: true })).status, 204);
		assert.equal((await host({ show: 'hosts' })).status, 204);
		permitted.splice(0);
		assert.equal((await helper({ queue: true })).status, 403, 'only a guest yet');
		assert.equal((await helper({ cohost: maya.id, on: true })).status, 403);
		assert.equal((await host({ cohost: maya.id, on: true })).status, 204);
		assert.deepEqual(permitted.splice(0), [[maya.id, all]]);
		waits.maxParticipants = 12;
		await knock('Eli');
		const [eli] = await (await helper({ queue: true })).json();
		assert.equal((await helper({ admit: eli.id })).status, 204);
		assert.ok(JSON.parse(waits.metadata).admitted.includes(eli.id));
		await knock('Fay');
		assert.equal((await helper({ deny: (await queue())[0].id })).status, 204);
		for (const no of [{ locked: true }, { remove: eli.id }, { waits: false }, { show: 'anyone' }, { cohost: eli.id, on: true }, { stop: 'owner' }])
			assert.equal((await helper(no)).status, 403, JSON.stringify(no));
		assert.equal((await helper({ stop: maya.id })).status, 204);
		assert.deepEqual(permitted.splice(0), [[maya.id, some], [maya.id, all]]);
		assert.equal((await post('/api/host', { again, room, queue: true })).status, 403, 'in another call');
		assert.equal((await post('/api/host', { again: 'made up', room: lesson, queue: true })).status, 403);
		assert.equal((await host({ cohost: maya.id, on: false })).status, 204);
		assert.deepEqual(permitted.splice(0), [[maya.id, some]]);
		assert.equal((await helper({ queue: true })).status, 403, 'taken back');
		assert.equal((await host({ cohost: maya.id, on: true })).status, 204);
		people.set(lesson, people.get(lesson)!.filter((p) => p.identity !== maya.id));
		assert.equal((await helper({ queue: true })).status, 403, 'she left');
		people.get(lesson)!.push({ identity: maya.id, attributes: {} });
		assert.equal((await helper({ queue: true })).status, 403, 'and came back as a guest');
		assert.equal((await host({ cohost: 'nobody', on: true })).status, 404);

		// Reproduction: the host's revoke has taken its room turn but the SFU RPC
		// has not returned. If helps() runs outside the turn, the co-host is
		// authenticated against the old role and later admitted after revocation.
		assert.equal((await host({ cohost: maya.id, on: true })).status, 204);
		await knock('Racing guest');
		const [racing] = await queue();
		assert.equal(racing.name, 'Racing guest');
		let entered!: () => void, release!: () => void, read!: () => void;
		const stopped = new Promise<void>(resolve => entered = resolve);
		const gate = new Promise<void>(resolve => release = resolve);
		const staleRead = new Promise<void>(resolve => read = resolve);
		revokeGate = { id: maya.id, paused: false, entered, release: gate, read };
		try {
			const revoking = host({ cohost: maya.id, on: false });
			await Promise.race([stopped, wait(5_000).then(() => { throw Error('revocation never reached its held SFU RPC'); })]);
			const admitting = helper({ admit: racing.id });
			// The old implementation reads participants here. In the fixed one
			// it cannot until the host's room turn completes.
			await Promise.race([staleRead, wait(500)]);
			release();
			assert.equal((await revoking).status, 204);
			assert.equal((await admitting).status, 403, 'admit must recheck role after queued revocation');
			assert.equal(JSON.parse(waits.metadata).admitted.includes(racing.id), false);
			assert.ok((await queue()).some(row => row.id === racing.id), 'rejected request did not answer guest');
		} finally {
			release();
			revokeGate = undefined;
		}

		assert.deepEqual(await (await fetch(site + '/api/room/' + vanished)).json(), { here: 0, locked: false, full: false });
		assert.equal((await fetch(site + '/api/room/' + broken)).status, 503);
	} catch (err) {
		throw new Error(`${String(err)}\nserver log:\n${logs}`, { cause: err });
	} finally {
		app.kill();
		if (app.exitCode === null) await once(app, 'exit');
		await close(mock);
	}
});

test('a full server takes nobody new, and says when the call server is down', async () => {
	const all = [{ name: 'runningcall', metadata: '{}', numParticipants: 2 }];
	const mock = createServer(async (req, res) => {
		let data = '';
		for await (const chunk of req) data += chunk;
		const { names } = JSON.parse(data);
		res.setHeader('content-type', 'application/json');
		res.end(JSON.stringify(req.url!.endsWith('ListRooms') ? { rooms: all.filter(({ name }) => !names?.length || names.includes(name)) } : { participants: [] }));
	});
	const sf = await listen(mock);
	const probe = createServer();
	const port = await listen(probe);
	await close(probe);
	const site = `http://127.0.0.1:${port}`;
	const app = spawn(process.execPath, ['build'], {
		env: { ...process.env, HOST: '127.0.0.1', PORT: String(port), ORIGIN: site, LIVEKIT_URL: `ws://127.0.0.1:${sf}`,
			LIVEKIT_API_KEY: 'devkey', LIVEKIT_API_SECRET: 'secret', MAX_CALLS: '1', MAX_PEOPLE: '3' },
		stdio: 'ignore'
	});
	const enter = async (room: string) => (await fetch(`${site}/api/token`, {
		method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify({ room, name: 'Ana' })
	})).status;
	try {
		await until(async () => fetch(site).then((r) => r.ok).catch(() => false));
		assert.equal(await enter('anothercall'), 507, 'one call is all there can be');
		assert.equal(await enter('runningcall'), 200);
		all[0].numParticipants = 3;
		assert.equal(await enter('runningcall'), 507, 'three people are all there can be');
		all.pop();
		assert.equal(await enter('anothercall'), 200);
		assert.equal((await fetch(`${site}/api/health`)).status, 200);
		await close(mock);
		assert.equal((await fetch(`${site}/api/health`)).status, 503);
	} finally {
		app.kill();
		if (app.exitCode === null) await once(app, 'exit');
		mock.close();
	}
});
