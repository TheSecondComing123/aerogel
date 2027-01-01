import type { Room, ScreenShareCaptureOptions, TrackPublishOptions } from 'livekit-client';

/** Told that it is text, Chrome leaves out more pictures of a page that scrolls. What stands still is as sharp either way. */
export const captureScreen: ScreenShareCaptureOptions = {
	contentHint: 'motion',
	selfBrowserSurface: 'exclude',
	resolution: { width: 2560, height: 1440, frameRate: 30 }
};

/** As it is: this isn't someone talking. */
export const captureSound = { echoCancellation: false, noiseSuppression: false, autoGainControl: false };

/** LiveKit's E2EE and Firefox/WebKit checks fall back to only the full size where needed. */
export const publishScreen: TrackPublishOptions = {
	videoCodec: 'h264',
	simulcast: true,
	backupCodec: false,
	degradationPreference: 'maintain-resolution',
	screenShareEncoding: { maxBitrate: 10_000_000, maxFramerate: 30 },
	audioPreset: { maxBitrate: 128_000 },
	dtx: false
};

/** The size for viewers whose line can't carry the full one: at most 1280 on its longest side, as in the app. */
export function smallScreen({ width = 2560, height = 1440 }: MediaTrackSettings) {
	const less = Math.min(1, 1280 / Math.max(width, height));
	return [Math.round(width * less), Math.round(height * less), 750_000, 15] as const;
}

/** Chrome goes on from what our camera needed, and takes half a minute to find that the line carries a screen too.
 * LiveKit tells it to start higher, but once for each connection. Not where the camera had filled the line. */
export async function hurry(room: Room) {
	const publisher = room.engine.pcManager?.publisher;
	const stats = [...(await publisher?.getStats())?.values() ?? []];
	if (stats.some((stat) => stat.type === 'candidate-pair' && stat.availableOutgoingBitrate >= 2_500_000))
		Object.assign(publisher!, { hasAppliedVideoStartBitrate: false });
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

type OwnedPublication = { publication: Publication; participantId: string };

/** Keep one screen and its sound together until the picture ends. */
export function subscriptions(tracks: OwnedPublication[], previous: string | undefined, screenSource: string, soundSource: string) {
	const screens = tracks.filter(({ publication }) => publication.source === screenSource && publication.isEncrypted && !publication.isMuted);
	const selected = screens.find(({ publication }) => publication.trackSid === previous) ?? screens[0];
	const screen = selected?.publication.trackSid;
	return {
		screen,
		wants: ({ publication, participantId }: OwnedPublication) => publication.isEncrypted && (
			publication.source === screenSource ? publication.trackSid === screen :
			publication.source === soundSource ? !!selected && participantId === selected.participantId : true
		)
	};
}
