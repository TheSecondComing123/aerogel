/** Runs in the page of any call. Writes down what comes out of it, and what goes into our microphone and camera, without asking the app. */
export function probe() {
	const RATE = 8000, BITS = 10;
	const seen = (window.seen = { sent: [], shown: [], stills: [], mic: [], heard: [], offset: Infinity, first: 0, pcs: [] });
	const mine = new Set();
	const small = new OffscreenCanvas(320, 180).getContext('2d', { willReadFrequently: true });
	const still = new OffscreenCanvas(640, 360).getContext('2d', { willReadFrequently: true });
	/** The number in the picture: ten blocks along the top, and the same turned around along the bottom. */
	const number = (picture) => {
		small.drawImage(picture, 0, 0, 320, 180);
		const rows = [2, 170].map((y) => small.getImageData(0, y, 320, 8).data);
		let n = 0;
		for (let bit = 0; bit < BITS; bit++) {
			const [top, bottom] = rows.map((row) => { let sum = 0; for (let y = 0; y < 8; y += 2) for (let x = 12; x < 20; x += 2) sum += row[4 * (y * 320 + bit * 32 + x) + 1]; return sum / 16; });
			if (Math.abs(top - bottom) < 60) return -1;
			if (top > bottom) n |= 1 << bit;
		}
		return n;
	};

	let context;
	const write = (track, into) => {
		context ??= (async () => {
			const c = new AudioContext({ sampleRate: RATE });
			const code = `registerProcessor('tape', class extends AudioWorkletProcessor {
				constructor() { super(); this.part = new Float32Array(1024); this.n = 0; }
				process([input]) { this.at ??= currentTime; for (let i = 0; i < 128; i++) this.part[this.n + i] = input[0]?.[i] ?? 0; this.n += 128;
					if (this.n === 1024) { this.port.postMessage([this.at, this.part]); this.part = new Float32Array(1024); this.n = 0; this.at = undefined; } return true; } })`;
			await c.audioWorklet.addModule(URL.createObjectURL(new Blob([code], { type: 'text/javascript' })));
			const nodes = {};
			for (const name of ['mic', 'heard']) {
				const node = (nodes[name] = new AudioWorkletNode(c, 'tape', { channelCount: 1, channelCountMode: 'explicit' }));
				node.port.onmessage = ({ data: [at, part] }) => {
					// The smallest is the one that waited least on its way here.
					seen.offset = Math.min(seen.offset, Date.now() - at * 1000 - 128);
					seen[name].push([at, part]);
				};
				node.connect(c.destination);
			}
			await c.resume();
			return { c, nodes };
		})();
		context.then(({ c, nodes }) => c.createMediaStreamSource(new MediaStream([track])).connect(nodes[into]));
	};

	/** A camera that shows the clip. Chrome's own way to play a file as the camera stood still after half a second on some pages. */
	const camera = async () => {
		const video = Object.assign(document.createElement('video'), { muted: true, loop: true, src: URL.createObjectURL(await (await fetch('/clip.mp4')).blob()) });
		const canvas = Object.assign(document.createElement('canvas'), { width: 1280, height: 720 }), pen = canvas.getContext('2d');
		video.style.cssText = 'position:fixed;width:1px;height:1px;opacity:0.01;pointer-events:none';
		document.documentElement.append(video);
		clip = video;
		const draw = () => {
			video.requestVideoFrameCallback(draw);
			pen.drawImage(video, 0, 0);
			const n = number(canvas);
			if (n >= 0) seen.sent.push([Date.now(), n]);
		};
		video.requestVideoFrameCallback(draw);
		await video.play();
		return canvas.captureStream().getVideoTracks()[0];
	};
	let clip;
	const media = navigator.mediaDevices, get = media.getUserMedia.bind(media);
	media.getUserMedia = async (wants) => {
		const stream = await get(wants);
		for (const track of stream.getAudioTracks()) write(track.clone(), 'mic');
		for (const track of stream.getVideoTracks()) {
			const ours = await camera(), settings = track.getSettings();
			ours.getSettings = () => settings;
			stream.removeTrack(track);
			track.stop();
			stream.addTrack(ours);
			mine.add(ours.id);
		}
		return stream;
	};
	const Real = RTCPeerConnection;
	window.RTCPeerConnection = class extends Real {
		constructor(...a) {
			super(...a);
			seen.pcs.push(this);
			this.addEventListener('track', ({ track }) => track.kind === 'audio' && write(track, 'heard'));
		}
	};

	const watched = new WeakSet();
	let photo = 0;
	const watch = (video) => {
		const look = () => {
			video.requestVideoFrameCallback(look);
			if (video === clip || video.srcObject?.getVideoTracks().some((track) => mine.has(track.id))) return;
			const now = Date.now(), n = number(video);
			if (n < 0) return;
			seen.first ||= now;
			seen.shown.push([now, n, video.videoWidth]);
			if (now - photo < 500) return;
			photo = now;
			still.drawImage(video, 0, 0, 640, 360);
			const { data } = still.getImageData(0, 0, 640, 360), gray = new Uint8Array(640 * 360);
			for (let i = 0; i < gray.length; i++) gray[i] = 0.299 * data[4 * i] + 0.587 * data[4 * i + 1] + 0.114 * data[4 * i + 2];
			seen.stills.push([now, n, gray]);
		};
		video.requestVideoFrameCallback(look);
	};
	setInterval(() => { for (const video of document.querySelectorAll('video')) if (!watched.has(video)) { watched.add(video); watch(video); } }, 20);

	/** Everything so far, with sound as 16 bit numbers and a time for its first. */
	window.tell = () => {
		const base64 = (bytes) => { let s = ''; for (let i = 0; i < bytes.length; i += 32768) s += String.fromCharCode(...bytes.subarray(i, i + 32768)); return btoa(s); };
		const tape = (parts) => {
			if (!parts.length) return { at: 0, pcm: '' };
			const from = parts[0][0], end = parts.at(-1)[0], pcm = new Int16Array(Math.round((end - from) * RATE) + 1024);
			for (const [at, part] of parts) for (let i = 0, j = Math.round((at - from) * RATE); i < 1024; i++) pcm[i + j] = 32767 * Math.max(-1, Math.min(1, part[i]));
			return { at: from * 1000 + seen.offset, pcm: base64(new Uint8Array(pcm.buffer)) };
		};
		return { sent: seen.sent, shown: seen.shown, first: seen.first, stills: seen.stills.map(([at, n, gray]) => [at, n, base64(gray)]), mic: tape(seen.mic), heard: tape(seen.heard) };
	};
}
