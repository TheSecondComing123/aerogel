import type { ScreenShareCaptureOptions, TrackPublishOptions } from 'livekit-client';

/** Keep the full text layer; LiveKit adds one half-resolution layer for limited viewers.
 * Its E2EE and Firefox/WebKit checks fall back to a single layer where needed. */
export const captureScreen: ScreenShareCaptureOptions = {
	contentHint: 'text',
	selfBrowserSurface: 'exclude',
	resolution: { width: 2560, height: 1440, frameRate: 15 }
};

/** As it is: this isn't someone talking. */
export const captureSound = { echoCancellation: false, noiseSuppression: false, autoGainControl: false };

export const publishScreen: TrackPublishOptions = {
	videoCodec: 'h264',
	simulcast: true,
	backupCodec: false,
	degradationPreference: 'maintain-resolution',
	screenShareEncoding: { maxBitrate: 3_000_000, maxFramerate: 15 },
	audioPreset: { maxBitrate: 128_000 },
	dtx: false
};

type Publication = {
	trackSid: string;
	source: string;
	isEncrypted: boolean;
	isMuted: boolean;
};

/** Keep the first visible screen until it ends, rather than subscribing to every screen
 * or changing the displayed screen whenever the active speaker changes. */
export function subscriptions(tracks: Publication[], previous: string | undefined, screenSource: string) {
	const screens = tracks.filter((track) => track.source === screenSource && track.isEncrypted && !track.isMuted);
	const screen = (screens.find((track) => track.trackSid === previous) ?? screens[0])?.trackSid;
	return {
		screen,
		wants: (track: Publication) => track.isEncrypted && (track.source !== screenSource || track.trackSid === screen)
	};
}
