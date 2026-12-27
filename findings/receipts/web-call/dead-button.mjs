import { devices, opened, tick } from './env.mjs';
const { Call } = await import('../../../web/src/lib/call.svelte.ts');
const live = () => opened.filter((t) => t.readyState === 'live').map((t) => t.kind + ':' + t.deviceId);
const call = new Call('abcdefgh', 'k'.repeat(22));
await call.prepare();
devices.videoinput = []; call.camera.mediaStreamTrack.unplug(); await tick();
devices.videoinput = ['cam1']; await call.findDevices(); await tick();
console.log('at the door, plugged back in: camera =', !!call.camera, 'starting =', call.starting, 'missing =', call.missing);
await call.retry(); await tick(); // what the "no camera" button does: call.camera ? toggleCamera() : retry()
console.log('after pressing "no camera": camera =', !!call.camera, 'cameraOn =', call.cameraOn, 'live:', live());
await call.join('guest'); await tick();
await call.retry(); await tick();
console.log('in the call, pressed again: camera =', !!call.camera, 'live:', live());
process.exit(0);
