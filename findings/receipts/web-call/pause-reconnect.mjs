// Faked: the server connection, and the sender. Real: call.svelte.ts, still(), and the SDK's own republishAllTracks.
import { Track as Media, tick } from './env.mjs';
const { Call } = await import('../../../web/src/lib/call.svelte.ts');
const kit = await import('./fake-kit.mjs');
const screen = new Media('video', 'SCREEN'), frozen = new Media('video', 'STILL-PICTURE');
globalThis.document.createElement = (tag) => tag === 'video' ? { async play() {}, videoWidth: 8, videoHeight: 8 }
	: tag === 'canvas' ? { getContext: () => ({ drawImage() {} }), captureStream: () => ({ getVideoTracks: () => [frozen] }) }
	: { append() {}, remove() {} };
const call = new Call('abcdefgh', 'k'.repeat(22));
await call.prepare(); await call.join('guest'); await tick();
const us = kit.Room.last.localParticipant;
const sender = () => ({ track: screen, async replaceTrack(t) { this.track = t; }, async getStats() { return new Map(); }, getParameters: () => ({ encodings: [] }) });
const track = { source: kit.Track.Source.ScreenShare, mediaStreamTrack: screen, isMuted: false, kind: 'video', sender: sender() };
us.trackPublications.set('TRscreen', { source: track.source, track });
kit.Room.last.emit(kit.RoomEvent.LocalTrackPublished); await tick();
await call.pauseShare(); await tick();
console.log('paused: sharePaused =', call.sharePaused, '| others get:', track.sender.track.deviceId);

// full reconnect: the SDK republishes every local track
us.unpublishTrack = async (t) => {
	for (const [k, p] of us.trackPublications) if (p.track === t) us.trackPublications.delete(k);
	t.sender = undefined; kit.Room.last.emit(kit.RoomEvent.LocalTrackUnpublished, { source: t.source });
	await tick(); // engine.negotiate()
};
us.publishOrRepublishTrack = async (t) => {
	t.sender = sender(); t.sender.track = t.mediaStreamTrack; // addTransceiver(track.mediaStreamTrack)
	us.trackPublications.set('TR2' + t.source, { source: t.source, track: t, options: {} });
	kit.Room.last.emit(kit.RoomEvent.LocalTrackPublished);
};
kit.Room.last.emit(kit.RoomEvent.Reconnecting);
for (const p of [...us.trackPublications.values()]) if (p.source !== 'screen_share') us.trackPublications.delete([...us.trackPublications].find(([, v]) => v === p)[0]);
await kit.LocalParticipant.prototype.republishAllTracks.call(us, undefined, true);
kit.Room.last.emit(kit.RoomEvent.Reconnected); await tick();
console.log('after reconnect: sharing =', call.sharing, 'sharePaused =', call.sharePaused, '| others get:', us.getTrackPublication('screen_share').track.sender.track.deviceId);
process.exit(0);
