/** Stands between callers and the call server, and makes one caller's connection as bad as told. */
import dgram from 'node:dgram';
import net from 'node:net';
const GOOD = { loss: 0, kbps: 0, delay: 0, jitter: 0, cut: false };
export function relay({ udp, udpTo, tcp, tcpTo }) {
	const ways = { good: { ...GOOD }, bad: { ...GOOD } };
	const lanes = {}, order = {};
	const bytes = { 'good up': 0, 'good down': 0, 'bad up': 0, 'bad down': 0 };
	let next = 'good';
	const QUEUE = 300; let shut = false;
	// The first bytes of what is about the packets stay readable: 205/15 how packets arrived, 205/1 asks again, 200/201 reports.
	const told = {};
	const tell = (who, dir, data, what) => { const p = data[1]; if (process.env.TOLD && data[0] >> 6 === 2 && p >= 200 && p <= 206) { const s = Math.floor(performance.now() / 1000), k = `${who} ${dir} ${p}/${data[0] & 31} ${what}`; ((told[s] ??= {})[k] ??= 0, told[s][k]++); } };
	function pass(who, dir, size, send, data) {
		const way = ways[who];
		const at0 = lanes[who + ' ' + dir] ?? 0;
		if (data) tell(who, dir, data, way.kbps && at0 - performance.now() > QUEUE ? 'lost' : 'ok');
		if (way.cut || Math.random() < way.loss) return;
		const now = performance.now();
		const key = who + ' ' + dir;
		let at = now;
		if (way.kbps) {
			const free = Math.max(lanes[key] ?? 0, now);
			if (free - now > QUEUE) return;
			at = lanes[key] = free + (size * 8) / way.kbps;
		}
		at += way.delay + Math.random() * way.jitter;
		// Late, but in order, as on real lines.
		if (!process.env.SHUFFLE) at = order[key] = Math.max(at, (order[key] ?? 0) + 0.001);
		bytes[key] += size;
		if (at - now < 0.5) send();
		else setTimeout(() => !way.cut && send(), at - now);
	}
	const front = dgram.createSocket('udp4');
	const flows = new Map();
	front.on('message', (data, from) => {
		const key = from.port;
		let flow = flows.get(key);
		if (!flow) {
			const back = dgram.createSocket('udp4');
			flow = { who: next, back, up: 0, down: 0, at: Date.now() };
			flows.set(key, flow);
			back.on('error', () => {});
			back.on('message', (data) => !flow.dead && (flow.down += data.length, pass)(flow.who, 'down', data.length, () => !shut && front.send(data, from.port, from.address), data));
		}
		if (flow.dead) return;
		flow.up += data.length;
		pass(flow.who, 'up', data.length, () => flow.back.send(data, udpTo, '127.0.0.1'), data);
	});
	front.bind(udp, '127.0.0.1');
	// A cut holds what is on its way, as TCP would, and passes it on afterwards.
	const held = new Set(), lines = new Set();
	const server = net.createServer((a) => {
		const who = next;
		const b = net.connect(tcpTo, '127.0.0.1');
		const line = { who, dead: false }; lines.add(line);
		for (const [x, y] of [[a, b], [b, a]]) {
			x.on('data', (d) => {
				if (line.dead) return;
				const go = () => (ways[who].cut ? held.add(go) : !y.destroyed && y.write(d));
				setTimeout(go, ways[who].delay);
			});
			x.on('error', () => y.destroy());
			x.on('close', () => { const go = () => (line.dead || (ways[who].cut ? held.add(go) : y.destroy())); go(); });
		}
	});
	server.listen(tcp, '127.0.0.1');
	return {
		bytes, ways, flows, told,
		/** New connections are this one's. */
		now: (who) => (next = who),
		set(way) {
			Object.assign(ways.bad, GOOD, way);
			if (!ways.bad.cut) { const all = [...held]; held.clear(); for (const go of all) go(); }
		},
		/** Another connection: what was open before says nothing any more, also not that it is over. */
		move() { for (const x of [...flows.values(), ...lines]) if (x.who === 'bad') x.dead = true; held.clear(); },
		close() { shut = true; front.close(); server.close(); for (const f of flows.values()) f.back.close(); }
	};
}
