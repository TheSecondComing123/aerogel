// The real SDK (patched dist), with a Room that needs no server. Tracks, createLocalTracks, mute/unmute are real.
export * from '../../../web/node_modules/livekit-client/dist/livekit-client.esm.mjs';
import * as real from '../../../web/node_modules/livekit-client/dist/livekit-client.esm.mjs';
export class ExternalE2EEKeyProvider { async setKey() {} }
export class Room {
	static last;
	handlers = new Map(); remoteParticipants = new Map(); canPlaybackAudio = true; isE2EEEnabled = true;
	engine = { e2eeManager: { isDataChannelEncryptionEnabled: true }, pcManager: undefined };
	constructor() {
		Room.last = this;
		const pubs = new Map();
		this.localParticipant = {
			identity: 'us', attributes: {}, trackPublications: pubs, isSpeaking: false, audioLevel: 0,
			get isScreenShareEnabled() { return !!this.getTrackPublication(real.Track.Source.ScreenShare); },
			getTrackPublication: (source) => [...pubs.values()].find((p) => p.source === source),
			publishTrack: async (track) => {
				pubs.set(track.sid ?? 'TR' + Math.random(), { source: track.source, track, get isMuted() { return track.isMuted; } });
				this.emit(real.RoomEvent.LocalTrackPublished);
			},
			sendText: async () => {},
		};
	}
	on(e, f) { this.handlers.set(e, [...(this.handlers.get(e) ?? []), f]); return this; }
	off() { return this; }
	emit(e, ...a) { for (const f of this.handlers.get(e) ?? []) f(...a); }
	async setE2EEEnabled() {}
	async connect() {}
	disconnect() { this.emit(real.RoomEvent.Disconnected, real.DisconnectReason.CLIENT_INITIATED); }
	streams = {}; registerTextStreamHandler(t, f) { this.streams[t] = f; } registerByteStreamHandler() {}
}
