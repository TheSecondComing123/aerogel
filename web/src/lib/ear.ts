/** How many steps of loudness there are, as in the app. */
export const STEPS = 7;
/** From here on it is someone talking, and not the room. */
export const TALKING = 2;

/** Says ten times a second how loud a microphone is, in steps. Another one may take its place on the way. */
export function listen(mic: () => MediaStreamTrack, hear: (step: number, fresh: boolean) => void) {
	const context = new AudioContext();
	const ear = context.createAnalyser();
	const samples = new Float32Array(ear.fftSize);
	let track: MediaStreamTrack | undefined;
	let source: MediaStreamAudioSourceNode | undefined;
	const timer = setInterval(() => {
		const fresh = track !== mic();
		if (fresh) {
			source?.disconnect();
			track = mic();
			source = context.createMediaStreamSource(new MediaStream([track]));
			source.connect(ear);
		}
		ear.getFloatTimeDomainData(samples);
		const loud = Math.sqrt(samples.reduce((sum, x) => sum + x * x, 0) / samples.length);
		// -50 dB is silence and -18 dB is full, as in the app.
		hear(Math.round(STEPS * Math.min(1, Math.max(0, (20 * Math.log10(loud) + 50) / 32))), fresh);
	}, 100);
	return () => {
		clearInterval(timer);
		context.close();
	};
}
