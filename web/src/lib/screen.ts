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
