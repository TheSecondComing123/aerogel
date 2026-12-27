/**
 * How a shared screen gets through, by what is on it and the line it goes over.
 * node share.mjs <folder of clips.sh> <out.jsonl> <runs> <kinds, or all> <lines, or all> [viewer|sharer]
 * The last says whose line is bad.
 */
import { appendFileSync, writeFileSync } from 'node:fs';
import { LINES, LOOK, start, tell, wait } from './call.mjs';
import { median, sharp, voice } from './judge.mjs';
import { screen } from './screen.mjs';

const [clips, out, runs, kinds, lines, whose = 'viewer'] = process.argv.slice(2);
/** From looking at pieces next to what they should be: small letters can be made out, and look as sent. */
export const READ = 0.75, SHARP = 0.93;
const PAGED = { text: 1, slides: 1, large: 1, small: 1 };

const call = await start(clips);
const about = `{ kind: 'text', sharp: ${sharp} }`;

/** `sent` and `got` between two times. */
function judgeScreen(kind, sent, got, from, to) {
	const seen = got.filter(([at]) => at >= from && at < to), fresh = seen.filter(([, n], i) => !i || n !== seen[i - 1][1]);
	const width = median(seen.map(([, , w]) => w)), hows = seen.map(([, , , how]) => how).filter((how) => how !== null);
	if (PAGED[kind]) {
		const pages = sent.filter(([at], i) => at >= from && at < to && (sent[i + 1]?.[0] ?? to) - at > 3000);
		const until = (least) => pages.map(([at, n]) => { const hit = got.find(([t, m, , how]) => t >= at && m === n && how >= least); return hit ? (hit[0] - at) / 1000 : Infinity; });
		return { width, pages: pages.length, read: until(READ), sharp: until(SHARP), best: Math.max(...hows, 0) };
	}
	let freeze = 0, before = from;
	for (const [at] of [...fresh, [to]]) { freeze = Math.max(freeze, at - before); before = at; }
	return { width, fps: (fresh.length * 1000) / (to - from), freeze: freeze / 1000, late: median(fresh.map(([at, n]) => { const was = sent.findLast(([t, m]) => m === n && t <= at); return was ? at - was[0] : NaN; })), how: median(hows) };
}

/** What a viewer has got of the largest picture so far. */
const came = (who) => who.page.evaluate(async () => {
	const all = [];
	for (const pc of window.seen.pcs) for (const s of (await pc.getStats()).values()) if (s.type === 'inbound-rtp' && s.kind === 'video') all.push(s);
	const s = all.sort((a, b) => (b.frameWidth ?? 0) - (a.frameWidth ?? 0))[0];
	return s && { at: s.timestamp, received: s.framesReceived, decoded: s.framesDecoded, dropped: s.framesDropped, bytes: s.bytesReceived, decoding: s.totalDecodeTime, by: s.decoderImplementation, lost: s.packetsLost, asked: s.pliCount };
});

async function once(kind, name) {
	const { way, early, bad } = LINES[name], { net } = call;
	net.set(early ? way : {});
	const url = call.url(), init = `(${screen})(${about.replace("'text'", `'${kind}'`)})`;
	const [sharer, viewer] = [await call.join(whose === 'sharer' ? 'bad' : 'good', url, init), await call.join(whose === 'sharer' ? 'good' : 'bad', url, init)];
	await wait(+(process.env.EARLIER ?? 3000));
	const press = (text) => sharer.page.locator('button', { hasText: text }).first().click({ timeout: 8000 });
	await press('share');
	const pressed = Date.now();
	await press('choose what to show');
	await wait(9000);
	const began = Date.now();
	net.set(way);
	if (bad) { await wait(bad); net.set({}); }
	const from = Date.now(), before = await came(viewer);
	await wait(LOOK);
	const to = Date.now(), after = await came(viewer);
	await wait(1000);
	const [{ sent }, { got }] = [await sharer.page.evaluate(() => window.shared), await viewer.page.evaluate(() => window.shared)];
	if (process.env.PIECES) writeFileSync(`${process.env.PIECES}${kind}-${name.replace(/\W/g, '')}.png`, Buffer.from(await viewer.page.evaluate(() => window.piece()), 'base64'));
	if (process.env.RAW) writeFileSync(`${process.env.RAW}${kind}-${name.replace(/\W/g, '')}.json`, JSON.stringify({ sent, got, from, to, began }));
	const [s, v] = [await tell(sharer), await tell(viewer)], said = voice(s.mic, v.heard, from, to);
	if (process.env.STATS && before && after) {
		const secs = (after.at - before.at) / 1000, each = (key) => ((after[key] - before[key]) / secs).toFixed(1);
		console.log(`   came a second: received ${each('received')} decoded ${each('decoded')} dropped ${each('dropped')} kbit ${((after.bytes - before.bytes) / secs / 125).toFixed(0)} | ms/decode ${((1000 * (after.decoding - before.decoding)) / (after.decoded - before.decoded)).toFixed(1)} ${after.by} | lost ${after.lost - before.lost} asked anew ${after.asked - before.asked}`);
	}
	if (process.env.STATS) console.log(kind, name, 'drawn a second', (sent.filter(([at]) => at >= from && at < to).length * 1000) / (to - from), await sharer.page.evaluate(async () => { const out = []; for (const pc of window.seen.pcs) for (const s of (await pc.getStats()).values()) if (s.type === 'media-source' && s.kind === 'video') out.push(`source ${s.width} ${s.framesPerSecond}`); else if (s.type === 'outbound-rtp' && s.kind === 'video') out.push(`out ${s.rid} ${s.frameWidth} fps ${s.framesPerSecond} ${s.active} target ${Math.round(s.targetBitrate / 1000)} ${s.qualityLimitationReason} ms/frame ${(1000 * s.totalEncodeTime / s.framesEncoded).toFixed(1)} qp ${(s.qpSum / s.framesEncoded).toFixed(0)} key ${s.keyFramesEncoded} ${s.encoderImplementation}`); else if (s.type === 'candidate-pair' && s.nominated) out.push('line ' + Math.round(s.availableOutgoingBitrate / 1000)); return '\n   ' + out.join('\n   '); }));
	net.set({});
	for (const { page } of [sharer, viewer]) await page.context().close();
	return { kind, name, whose, at: new Date().toISOString(), first: got.length ? (got[0][0] - pressed) / 1000 : Infinity, ...judgeScreen(kind, sent, got, from, to), missing: (100 * said.filter(([, , ok]) => !ok).length) / said.length, gone: said.filter(([, , ok]) => !ok).map(([at]) => (at - from) / 1000) };
}

const pick = (all, some) => (some === 'all' ? all : some.split(','));
const todo = Array.from({ length: Number(runs) }, () => pick(['text', 'slides', 'large', 'small', 'scroll', 'moving'], kinds).flatMap((kind) => pick(Object.keys(LINES), lines).map((name) => [Math.random(), kind, name])).sort((a, b) => a[0] - b[0])).flat();
const show = (x) => (Array.isArray(x) ? x.map((y) => y.toFixed(1)).join(' ') : typeof x === 'number' ? +x.toFixed(3) : x);
for (const [, kind, name] of todo) {
	try {
		const got = await once(kind, name);
		appendFileSync(out, JSON.stringify(got, (_, x) => (x === Infinity ? 'never' : x)) + '\n');
		console.log(Object.entries(got).filter(([k]) => k !== 'at').map(([k, x]) => `${k} ${show(x)}`).join(' | '));
	} catch (e) {
		console.log(kind, name, 'FAILED', String(e).slice(0, 300));
		call.net.set({});
	}
}
await call.close();
process.exit(0);
