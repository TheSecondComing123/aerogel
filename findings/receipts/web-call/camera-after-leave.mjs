import { devices, opened, tick } from './env.mjs';
const { Call } = await import('../../../web/src/lib/call.svelte.ts');
const { Room } = await import('./fake-kit.mjs');
const live = () => opened.filter((t) => t.readyState === 'live').map((t) => t.kind + ':' + t.deviceId);
const call = new Call('abcdefgh', 'k'.repeat(22));
await call.prepare();
await call.join('guest'); await tick();
console.log('in call, live:', live());
// unplug the only camera. What the SDK does then (handleTrackEnded): restartTrack() fails, so it mutes.
devices.videoinput = [];
const cam = call.camera; cam.mediaStreamTrack.unplug();
await cam.restartTrack().catch(() => cam.mute()); await tick();
console.log('unplugged, status:', call.failed);
call.leave(); await tick();
console.log('left, stage:', call.stage.title, '| live:', live());
devices.videoinput = ['cam1'];       // plug it back in
await call.findDevices(); await tick(); // the page's devicechange listener
console.log('camera plugged in after leaving, live:', live(), '| call.camera =', call.camera, '| stage:', call.stage.title);
call.close(); await tick();
console.log('after close() (link changed), live:', live());
process.exit(0);
