import dgram from 'node:dgram'; import net from 'node:net';
import { relay } from '../../../scripts/versus/relay.mjs';
const sink = dgram.createSocket('udp4'); let got = [];
sink.on('message', (d) => got.push(d.readUInt32BE()));
await new Promise((r) => sink.bind(18903, '127.0.0.1', r));
let tcpGot = '';
const echo = net.createServer((c) => c.on('data', (d) => (tcpGot += d))).listen(18901, '127.0.0.1');
const n = relay({ tcp: 18900, tcpTo: 18901, udp: 18902, udpTo: 18903 });
const wait = (ms) => new Promise((r) => setTimeout(r, ms));
const src = dgram.createSocket('udp4'); n.now('bad'); n.set({ delay: 20, jitter: 5 });
await wait(100);


const c = net.connect(18900, '127.0.0.1'); await wait(100);
n.set({ delay: 100 }); c.write('first,'); await wait(20); n.set({}); c.write('second,'); await wait(300);
console.log('tcp sent "first,second," server got', JSON.stringify(tcpGot));
process.exit(0);
