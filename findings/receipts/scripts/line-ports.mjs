// A UDP socket per address, as WebRTC has them, then line.sh's own pipeline on this process (verbatim).
import dgram from 'node:dgram'; import { execSync } from 'node:child_process'; import os from 'node:os';
const addrs = ['::1', Object.values(os.networkInterfaces()).flat().find((a) => a.family === 'IPv6' && !a.internal && a.scopeid === 0)?.address, '127.0.0.1'].filter(Boolean);
const socks = [];
for (const a of addrs) await new Promise((r) => { const s = dgram.createSocket(a.includes(':') ? 'udp6' : 'udp4').on('error', () => r()); s.bind(0, a, () => { socks.push(s); r(); }); });
const raw = execSync(`lsof -nP -a -p ${process.pid} -iUDP -Fn`).toString().split('\n').filter((l) => l[0] === 'n');
const mask = (l) => l.replace(/\[(?!::1)([0-9a-f]{1,4}):[0-9a-f:]+\]/, '[$1:…masked…]');
console.log('bound ports', socks.map((s) => s.address().port).sort().join(','));
console.log(raw.map(mask).join('\n'));
const ports = execSync(`lsof -nP -a -p ${process.pid} -iUDP -Fn | sed -nE 's/^n[^:]*:([0-9]+).*/\\1/p' | sort -un | paste -sd, -`).toString().trim();
console.log('line.sh would shape ports:', ports);
process.exit(0);
