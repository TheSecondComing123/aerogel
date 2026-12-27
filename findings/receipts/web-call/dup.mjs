import { devices, tick } from './env.mjs';
const { Call } = await import('../../../web/src/lib/call.svelte.ts');
const { Room, Track } = await import('./fake-kit.mjs');
const call = new Call('abcdefgh', 'k'.repeat(22));
await call.prepare(); await call.join('guest'); await tick();
await call.toggleCamera(); // stop camera
devices.videoinput = [];   // unplugged while off (the track is already stopped, so no 'ended')
await call.toggleCamera(); await tick();
console.log('start camera with none there: camera =', !!call.camera);
devices.videoinput = ['cam2'];
await call.change({ kind: 'videoinput', deviceId: 'cam2' }); await tick(); // picked in the camera menu
const us = Room.last.localParticipant;
console.log('we show: cameraOn =', call.cameraOn);
console.log('camera publications:', [...us.trackPublications.values()].filter((p) => p.source === 'camera').map((p) => ({ muted: p.isMuted, state: p.track.mediaStreamTrack.readyState })));
console.log('what others read, getTrackPublication(camera).isMuted =', us.getTrackPublication(Track.Source.Camera).isMuted);
process.exit(0);
