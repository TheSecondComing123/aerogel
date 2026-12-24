import type { ScreenShareCaptureOptions, TrackPublishOptions, VideoPreset } from 'livekit-client';

/** Progressive low/mid/full ladder. Motion is experimental; do not enable by default. */
export function screenProfile(Preset: typeof VideoPreset, motion = false) {
	const capture: ScreenShareCaptureOptions = {
		contentHint: motion ? 'motion' : 'text',
		selfBrowserSurface: 'exclude',
		resolution: { width: 2560, height: 1440, frameRate: motion ? 60 : 15 }
	};
	const publish: TrackPublishOptions = {
		videoCodec: 'h264',
		simulcast: true,
		backupCodec: false,
		degradationPreference: motion ? 'maintain-framerate' : 'maintain-resolution',
		screenShareEncoding: { maxBitrate: motion ? 16_000_000 : 3_000_000, maxFramerate: motion ? 60 : 15 },
		screenShareSimulcastLayers: [
			new Preset(640, 360, 200_000, 15),
			new Preset(1280, 720, motion ? 1_500_000 : 750_000, motion ? 30 : 15)
		]
	};
	return { capture, publish };
}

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
