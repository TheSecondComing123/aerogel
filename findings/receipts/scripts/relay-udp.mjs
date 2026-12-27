import dgram from 'node:dgram';
import { relay } from '../../../scripts/versus/relay.mjs';
let got = [];
const sink = dgram.createSocket('udp4').on('message', (d) => got.push(d.readUInt32BE())).bind(18903, '127.0.0.1');
const n = relay({ tcp: 18900, tcpTo: 18901, udp: 18902, udpTo: 18903 });
const wait = (ms) => new Promise((r) => setTimeout(r, ms));
const src = dgram.createSocket('udp4'); n.now('bad');
await wait(100);
for (const [delay, jitter, per, gap] of [[0, 0, 3, 1], [20, 0, 3, 1], [20, 5, 3, 1], [20, 5, 1, 4]]) {
	n.set({ delay, jitter }); got = [];
	for (let i = 0; i < 1500; i += per) { for (let k = 0; k < per; k++) { const b = Buffer.alloc(100); b.writeUInt32BE(i + k); src.send(b, 18902, '127.0.0.1'); } await wait(gap); }
	await wait(500);
	console.log(`delay ${delay} jitter ${jitter}, ${per} packets every ${gap} ms: got ${got.length}, late after a later one ${got.filter((x, i) => i && x < got[i - 1]).length}`);
}
process.exit(0);
