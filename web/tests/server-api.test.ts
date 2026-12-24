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
	const people = new Map([
		[room, [{ identity: 'owner', attributes: { host: 'yes' } }]],
		[guarded, [{ identity: 'owner', attributes: { host: 'yes' } }, { identity: 'friend', attributes: {} }, { identity: 'blocked', attributes: {} }, { identity: 'late', attributes: {} }]]
	]);
	const calls: { method: string, room?: string }[] = [];
	const removed: string[] = [];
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
			const rooms = [call, saved, { name: vanished, metadata: '{}' }, { name: broken, metadata: '{}' }];
			switch (method) {
				case 'ListRooms':
					return respond({ rooms: body.names?.length ? rooms.filter((r) => body.names.includes(r.name)) : rooms });
				case 'ListParticipants':
					if (body.room === vanished) return rpcError(404, 'not_found');
					if (body.room === broken) return rpcError(503, 'unavailable');
					return respond({ participants: people.get(body.room) ?? [] });
				case 'UpdateRoomMetadata':
					assert.equal(body.room, room);
					call.metadata = body.metadata;
					return respond(call);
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
