import { readFile } from 'node:fs/promises';
const lib = '../../../web/src/lib/';
const { load, spare } = await import('../../../web/src/lib/rules.ts');
const wasm = await readFile(lib + 'rules.wasm');
// As call.svelte.ts #hold asks: counts go on across calls, the camera is always called "camera".
function run(label, badRounds) {
  let now = 0, lost = 0, all = 0, sent = 0;
  const ask = (bad, camera = true) => {
    now += 500; all += 1000; sent += 25; if (bad) lost += 600;
    const [none, small, middle] = spare(now, [['sound', 'us', lost, all, 0, sent], ...(camera ? [['picture', 'camera', 'us', 0, 0, 0]] : [])], true);
    return none.size ? 'away' : small.size ? 'small' : middle.size ? 'middle' : 'whole';
  };
  for (let i = 0; i < 6; i++) ask(false);
  for (let r = 0; r < badRounds; r++) { while (ask(true) !== 'away'); if (r < badRounds - 1) while (ask(false) === 'away'); }
  const last = ask(true);
  // Call over; a minute's pause would not matter to the map, take 5 s. New call on a good line.
  for (const gap of [false, true]) {
    now += 5000;
    if (gap) ask(false, false); // one tick before the camera is published
    const start = now; let was, log = [];
    for (let i = 0; i < 1400; i++) { const is = ask(false); if (is !== was) log.push(`${(now - start) / 1000}s ${is}`); was = is; if (is === 'whole') break; }
    console.log(label, gap ? '| camera published after first tick:' : '| camera published before first tick:', log.join(', '));
    if (!gap) { while (ask(true) !== 'away'); }
  }
}
await load(wasm); run('call 1 broke up once ', 1);
await load(wasm); run('call 1 broke up 4 times', 4);
await load(wasm); run('fresh, no earlier trouble', 0 );
