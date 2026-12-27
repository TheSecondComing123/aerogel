import type { ScreenShareCaptureOptions, TrackPublishOptions } from 'livekit-client';

export const captureScreen: ScreenShareCaptureOptions = {
	contentHint: 'text',
	selfBrowserSurface: 'exclude',
	resolution: { width: 2560, height: 1440, frameRate: 15 }
};

/** As it is: this isn't someone talking. */
export const captureSound = { echoCancellation: false, noiseSuppression: false, autoGainControl: false };

/** LiveKit's E2EE and Firefox/WebKit checks fall back to only the full size where needed.
 * With 10 Mbit a page scrolls more smoothly, but someone on 2 Mbit often never gets to read it. */
export const publishScreen: TrackPublishOptions = {
	videoCodec: 'h264',
	simulcast: true,
	backupCodec: false,
	degradationPreference: 'maintain-resolution',
	screenShareEncoding: { maxBitrate: 6_000_000, maxFramerate: 15 },
	audioPreset: { maxBitrate: 128_000 },
	dtx: false
};

/** The size for viewers whose line can't carry the full one: at most 1280 on its longest side, as in the app. */
export function smallScreen({ width = 2560, height = 1440 }: MediaTrackSettings) {
	const less = Math.min(1, 1280 / Math.max(width, height));
	return [Math.round(width * less), Math.round(height * less), 750_000, 15] as const;
}

/** Chrome on a Mac takes over a second to start the video chip the first time, and every picture we
 * send waits for it, the camera's too. So it starts at the door, where nobody sees us yet. */
export async function wakeChip() {
	const encoder = new VideoEncoder({ output() {}, error() {} });
	try {
		encoder.configure({ codec: 'avc1.42001f', width: 640, height: 400, hardwareAcceleration: 'prefer-hardware', latencyMode: 'realtime' });
		const frame = new VideoFrame(new Uint8Array(640 * 400 * 1.5), { format: 'I420', codedWidth: 640, codedHeight: 400, timestamp: 0 });
		try { encoder.encode(frame); } finally { frame.close(); }
		await encoder.flush();
	} finally {
		if (encoder.state !== 'closed') encoder.close();
	}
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
