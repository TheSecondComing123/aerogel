import type { ScreenShareCaptureOptions, TrackPublishOptions, VideoPreset } from 'livekit-client';

/** Explicit choice before sharing. Keep text as the default until the other modes pass real media tests. */
type ShareMode = 'text' | 'motion' | 'clarity' | 'motion-1440';

export function screenProfile(Preset: typeof VideoPreset, profile: ShareMode | boolean = 'text') {
	// Preserve the original experimental 1440p60 boolean for existing lab scripts.
	const mode = profile === true ? 'motion-1440' : profile === false ? 'text' : profile;
	const motion = mode === 'motion' || mode === 'motion-1440';
	const frameRate = motion ? 60 : mode === 'clarity' ? 30 : 15;
	const fullBitrate = mode === 'motion' ? 9_000_000 : mode === 'motion-1440' ? 16_000_000 :
		mode === 'clarity' ? 6_000_000 : 3_000_000;
	const capture: ScreenShareCaptureOptions = {
		contentHint: motion ? 'motion' : 'text',
		selfBrowserSurface: 'exclude',
		resolution: {
			width: mode === 'motion' ? 1920 : 2560,
			height: mode === 'motion' ? 1080 : 1440,
			frameRate
		}
	};
	const publish: TrackPublishOptions = {
		videoCodec: 'h264',
		simulcast: true,
		backupCodec: false,
		degradationPreference: motion ? 'maintain-framerate' : 'maintain-resolution',
		screenShareEncoding: { maxBitrate: fullBitrate, maxFramerate: frameRate },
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
