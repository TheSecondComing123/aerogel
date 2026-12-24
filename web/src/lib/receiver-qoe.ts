/** Opt-in receiver diagnostics for the synthetic lab fixture. No recording, uploads,
 * per-frame logging, private identifiers, or automatic pixel reads. */
const MOD = 1 << 20;
const COUNTERS = [
	'framesReceived', 'framesDecoded', 'framesDropped', 'bytesReceived',
	'packetsLost', 'freezeCount', 'totalFreezesDuration', 'totalDecodeTime',
	'jitterBufferDelay', 'jitterBufferEmittedCount', 'jitterBufferTargetDelay',
	'packetsReceived', 'nackCount', 'pliCount', 'firCount', 'keyFramesDecoded',
	'retransmittedPacketsReceived', 'retransmittedBytesReceived',
	'fecPacketsReceived', 'fecPacketsDiscarded', 'fecBytesReceived'
] as const;
type Counter = typeof COUNTERS[number];
type Rtp = {
	id: string;
	at: number;
	codec?: string;
	width?: number;
	height?: number;
	powerEfficientDecoder?: boolean;
	jitterMs?: number;
	counts: Partial<Record<Counter, number>>;
};
type Marker = { firstX: number; lastX: number; y: number };
type Presentation = {
	callbacks: number;
	frames?: number;
	valid: number;
	advanced: number;
	repeated: number;
	older: number;
	invalid: number;
	lastMarker?: number;
};
type Moment = { at: number; hidden: boolean; picture: Presentation; rtp?: Rtp };

export function receiverQoeEnabled(url: Pick<Location, 'hostname' | 'search'>) {
	return ['127.0.0.1', 'localhost', '[::1]'].includes(url.hostname)
		&& new URLSearchParams(url.search).get('receiver-qoe') === '1';
}

export function markerCrc(value: number) {
	let rem = value << 4;
	for (let bit = 23; bit >= 4; bit--) if (rem & (1 << bit)) rem ^= 0b10011 << (bit - 4);
	return rem & 15;
}

/** Compatible with the existing synthetic fixture/optical analyzer. */
export function decodeMarker(levels: number[]) {
	if (levels.length !== 30 || !levels.every(Number.isFinite)) return;
	const median3 = (a: number, b: number, c: number) => a + b + c - Math.max(a, b, c) - Math.min(a, b, c);
	const dark = median3(levels[0], levels[2], levels[29]);
	const light = median3(levels[1], levels[3], levels[28]);
	if (light - dark < 100) return;
	const bits = levels.map((value) => +(value > (dark + light) / 2));
	if (bits[0] || !bits[1] || bits[2] || !bits[3] || !bits[28] || bits[29]) return;
	let payload = 0;
	for (let i = 4; i < 28; i++) payload = (payload << 1) | bits[i];
	const stamp = payload >> 4;
	return markerCrc(stamp) === (payload & 15) ? stamp : undefined;
}

export function emptyPresentation(): Presentation {
	return { callbacks: 0, valid: 0, advanced: 0, repeated: 0, older: 0, invalid: 0 };
}

export function observeMarker(picture: Presentation, stamp?: number) {
	if (stamp === undefined) { picture.invalid++; return; }
	picture.valid++;
	if (picture.lastMarker === undefined) {
		picture.lastMarker = stamp;
		return;
	}
	const delta = (stamp - picture.lastMarker + MOD) % MOD;
	if (!delta) picture.repeated++;
	else if (delta < MOD / 2) {
		picture.advanced++;
		picture.lastMarker = stamp;
	} else picture.older++;
}

const number = (value: unknown): number | undefined => typeof value === 'number' && Number.isFinite(value) ? value : undefined;

/** Never export unfiltered RTC stats or IDs. Multiple candidate video reports
 * are ambiguous, so reject them rather than sum or pick the largest. */
export function inbound(report?: RTCStatsReport): Rtp | undefined {
	if (!report) return;
	const candidates = [...report.values()].filter((value) => value.type === 'inbound-rtp'
		&& (value.kind ?? value.mediaType) === 'video' && number(value.framesDecoded) !== undefined);
	if (candidates.length !== 1) return;
	const s = candidates[0], at = number(s.timestamp);
	if (typeof s.id !== 'string' || at === undefined) return;
	const codec = report.get(s.codecId)?.mimeType;
	return {
		id: s.id, at, codec: typeof codec === 'string' && /^video\/(H264|H265|HEVC|VP8|VP9|AV1)$/i.test(codec) ? codec : undefined,
		width: number(s.frameWidth), height: number(s.frameHeight),
		powerEfficientDecoder: typeof s.powerEfficientDecoder === 'boolean' ? s.powerEfficientDecoder : undefined,
		jitterMs: number(s.jitter) === undefined ? undefined : s.jitter * 1000,
		counts: Object.fromEntries(COUNTERS.flatMap((key) => number(s[key]) === undefined ? [] : [[key, s[key]]]))
	};
}

/** Reject reset/wrapped counters and report switches; missing means unknown,
 * never zero. Use the RTC report's independent clock for its rates. */
export function rtpDelta(before?: Rtp, after?: Rtp) {
	if (!after) return;
	const ms = before?.id === after.id ? after.at - before.at : 0;
	const same = ms > 0 && before?.codec === after.codec;
	const delta = (key: Counter) => {
		const start = before?.counts[key], end = after.counts[key];
		return same && start !== undefined && end !== undefined && end >= start ? end - start : undefined;
	};
	const rate = (key: Counter, factor: number) => {
		const value = delta(key);
		return value === undefined ? undefined : factor * value / ms;
	};
	const weightedMs = (sum: Counter, count: Counter) => {
		const amount = delta(sum), n = delta(count);
		return amount !== undefined && n !== undefined && n > 0 ? amount * 1000 / n : undefined;
	};
	return {
		intervalMs: same ? ms : undefined, codec: after.codec, width: after.width, height: after.height,
		powerEfficientDecoder: after.powerEfficientDecoder, jitterMs: after.jitterMs,
		receivedFps: rate('framesReceived', 1000), decodedFps: rate('framesDecoded', 1000),
		kbps: rate('bytesReceived', 8), dropped: delta('framesDropped'), lostPackets: delta('packetsLost'),
		freezes: delta('freezeCount'), freezeSeconds: delta('totalFreezesDuration'),
		// Repair traffic and feedback are observations, not recovered frames.
		// Omitted or reset counters stay undefined (unsupported is not zero).
		packetsReceived: delta('packetsReceived'), nackCount: delta('nackCount'),
		pliCount: delta('pliCount'), firCount: delta('firCount'),
		keyFramesDecoded: delta('keyFramesDecoded'),
		retransmittedPacketsReceived: delta('retransmittedPacketsReceived'),
		retransmittedBytesReceived: delta('retransmittedBytesReceived'),
		fecPacketsReceived: delta('fecPacketsReceived'),
		fecPacketsDiscarded: delta('fecPacketsDiscarded'), fecBytesReceived: delta('fecBytesReceived'),
		decodeMsPerFrame: weightedMs('totalDecodeTime', 'framesDecoded'),
		jitterBufferMsPerFrame: weightedMs('jitterBufferDelay', 'jitterBufferEmittedCount'),
		jitterBufferTargetMsPerFrame: weightedMs('jitterBufferTargetDelay', 'jitterBufferEmittedCount')
	};
}

export function presentationDelta(before: Moment, after: Moment) {
	const ms = after.at - before.at, a = before.picture, b = after.picture;
	const subtract = (start?: number, end?: number) => start !== undefined && end !== undefined && end >= start ? end - start : undefined;
	const rate = (count?: number) => count !== undefined && ms > 0 ? 1000 * count / ms : undefined;
	const callbacks = subtract(a.callbacks, b.callbacks);
	const valid = subtract(a.valid, b.valid), invalid = subtract(a.invalid, b.invalid);
	const attempts = (valid ?? 0) + (invalid ?? 0);
	const coverage = attempts ? (valid ?? 0) / attempts : undefined;
	return {
		intervalMs: ms, visibleThroughout: !after.hidden,
		callbackFps: rate(callbacks), compositorFps: rate(subtract(a.frames, b.frames)),
		// Observed forward marker transitions, a lower bound (unobserved callbacks
		// and invalid/old IDs contribute zero). Not a decoded or source FPS claim.
		observedMarkerFps: attempts ? rate(subtract(a.advanced, b.advanced)) : undefined,
		markerCoverage: coverage, markerAttempts: attempts, validMarkers: valid,
		repeatedMarkers: subtract(a.repeated, b.repeated), olderMarkers: subtract(a.older, b.older),
		// A stale lastMarker is not proof the current video still shows that ID.
		lastCallbackMarker: b.lastMarker
	};
}

type ProbeApi = {
	sample: () => Promise<object>;
	setMarker: (firstX: number, lastX: number, y: number) => void;
	clearMarker: () => void;
	reset: () => void;
};

type ProbeWindow = Window & { aerogelReceiverQoe?: ProbeApi };

/** Call only from the remote screen tile, local dev URL, explicit opt-in.
 * Sampling a still picture is explicit and restricted to the calibrated 30 bars.
 * The marker must be disabled before sharing anything except the synthetic fixture.
 */
export function attachReceiverQoe(video: HTMLVideoElement, stats: () => Promise<RTCStatsReport | undefined>) {
	const host = window as ProbeWindow;
	const actualTrack = () => (video.srcObject instanceof MediaStream ? video.srcObject.getVideoTracks()[0] : undefined);
	let picture = emptyPresentation(), callback = 0, active = true, sampling = false, revision = 0;
	let before: Moment | undefined;
	let hidden = document.hidden;
	let marker: Marker | undefined, markerTrack: MediaStreamTrack | undefined, context: CanvasRenderingContext2D | undefined;
	const changedVisibility = () => { if (document.hidden) hidden = true; };
	document.addEventListener('visibilitychange', changedVisibility);
	function reset() {
		revision++;
		before = undefined;
		picture = emptyPresentation();
		hidden = document.hidden;
	}
	function clearMarker() {
		marker = undefined;
		markerTrack = undefined;
		context?.clearRect(0, 0, 30, 1);
		context = undefined;
		reset();
	}
	function setMarker(firstX: number, lastX: number, y: number) {
		if (!active || ![firstX, lastX, y].every(Number.isFinite) || firstX <= 0 || firstX >= lastX || lastX >= 1 || y <= 0 || y >= 1)
			throw Error('Choose first and last bar centers and vertical midpoint as normalized fractions of the intrinsic fixture video.');
		const track = actualTrack(), width = video.videoWidth;
		const step = (lastX - firstX) / 29;
		if (!track || track.readyState !== 'live' || !width || step * width < 2 || firstX < step / 2 || lastX + step / 2 > 1)
			throw Error('No current video or fixture bars too narrow/outside the image.');
		const canvas = Object.assign(document.createElement('canvas'), { width: 30, height: 1 });
		context = canvas.getContext('2d', { alpha: false, willReadFrequently: true }) ?? undefined;
		if (!context) throw Error('2D marker sampler unavailable.');
		context.imageSmoothingEnabled = false;
		marker = { firstX, lastX, y };
		markerTrack = track;
		reset();
	}
	function readMarker() {
		if (!marker || !context || !active) return;
		// A new media track must be explicitly recalibrated. No pixel reads
		// until the chosen fixture is attached and has nonzero dimensions.
		const media = actualTrack();
		if (media !== markerTrack || media?.readyState !== 'live') { clearMarker(); return; }
		if (media.muted || !video.videoWidth || !video.videoHeight || video.readyState < 2) return;
		const { firstX, lastX, y } = marker, w = video.videoWidth, h = video.videoHeight;
		const step = (lastX - firstX) * w / 29;
		if (step < 2) return;
		try {
			context.drawImage(video, firstX * w - step / 2, Math.min(h - 1, Math.floor(y * h)), 30 * step, 1, 0, 0, 30, 1);
			const data = context.getImageData(0, 0, 30, 1).data;
			return decodeMarker(Array.from({ length: 30 }, (_, i) => data[i * 4]));
		} catch {
			return;
		} finally {
			context.clearRect(0, 0, 30, 1);
		}
	}
	function onFrame(_now: number, meta: VideoFrameCallbackMetadata) {
		if (!active) return;
		picture.callbacks++;
		if (picture.frames !== undefined && meta.presentedFrames < picture.frames) reset();
		picture.frames = meta.presentedFrames;
		if (marker) {
			const stamp = readMarker();
			if (marker) observeMarker(picture, stamp);
		}
		callback = video.requestVideoFrameCallback(onFrame);
	}
	const supported = typeof video.requestVideoFrameCallback === 'function';
	if (supported) callback = video.requestVideoFrameCallback(onFrame);
	const api: ProbeApi = {
		reset, setMarker, clearMarker,
		async sample() {
			if (!active || sampling) throw Error('Receiver probe detached or a sample is already in progress.');
			sampling = true;
			const version = revision;
			try {
				const rtp = await stats().then(inbound, () => undefined);
				if (!active || version !== revision) throw Error('Receiver changed during sample; take a new baseline.');
				const currentMarker = readMarker(); // explicit snapshot, not counted as a presentation
				if (version !== revision) throw Error('Receiver track changed; recalibrate the fixture.');
				const current: Moment = { at: performance.now(), hidden: hidden || document.hidden, picture: { ...picture }, rtp };
				const previous = before;
				before = current;
				// Capture hidden state from the sampling boundaries as well as events.
				hidden = document.hidden;
				return {
					baseline: !previous,
					rvfcSupported: supported,
					markerEnabled: !!marker,
					// Decoded video snapshot only (not compositor proof). For static
					// and late join, compare to the intentionally selected fixture stamp.
					videoSnapshotMarker: currentMarker,
					videoWidth: video.videoWidth, videoHeight: video.videoHeight,
					presentation: previous && supported ? presentationDelta(previous, current) : undefined,
					rtp: rtpDelta(previous?.rtp, rtp)
				};
			} finally { sampling = false; }
		}
	};
	host.aerogelReceiverQoe = api;
	return () => {
		active = false;
		if (supported && typeof video.cancelVideoFrameCallback === 'function') video.cancelVideoFrameCallback(callback);
		document.removeEventListener('visibilitychange', changedVisibility);
		clearMarker();
		if (host.aerogelReceiverQoe === api) delete host.aerogelReceiverQoe;
	};
}
