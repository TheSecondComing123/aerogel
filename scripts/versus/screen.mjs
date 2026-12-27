/** Runs in the page of a call, after probe.mjs. Shares a made-up screen instead of a real one, and reads what arrives of it. */
export function screen(SHARE) {
	const BITS = 10, words = 'the line each word of this page is small enough that only a clear picture lets you read it return const await async value index length window share number total while under over 0 1 2 3 5 8 () {} [] => == != +'.split(' ');
	/** What there is to show, by kind, always the same for the same number. */
	const KINDS = {
		text: { w: 2560, h: 1440, each: 8000 }, slides: { w: 2560, h: 1440, each: 4000 }, large: { w: 5120, h: 2880, each: 8000 },
		small: { w: 900, h: 600, each: 8000 }, scroll: { w: 2560, h: 1440 }, moving: { w: 2560, h: 1440 }
	};
	const random = (seed) => () => ((seed = (seed * 48271) % 2147483647) / 2147483647);
	function lines(pen, from, to, y, size, x, wide, page) {
		for (let row = from; row < to; row++) {
			const r = random(1 + ((page * 1009 + row) % 100000) * 7919); r();
			let at = x + Math.floor(r() * 4) * size * 2; const end = x + wide * (0.4 + 0.6 * r());
			while (at < end) { const word = words[Math.floor(r() * words.length)]; pen.fillStyle = ['#1d1f28', '#1d1f28', '#8a2b52', '#1f5fa8', '#2f7a4d'][Math.floor(r() * 5)]; pen.fillText(word, at, y + (row - from) * size * 1.5); at += pen.measureText(word + ' ').width; }
		}
	}
	function draw(pen, kind, n) {
		const { width: w, height: h } = pen.canvas, edge = w / 40;
		pen.fillStyle = '#fdfdfd'; pen.fillRect(0, 0, w, h); pen.textBaseline = 'top';
		const size = kind === 'small' ? 13 : kind === 'large' ? 26 : 22;
		if (kind === 'slides') {
			const r = random(n * 7919 + 3); r();
			pen.fillStyle = `hsl(${Math.floor(r() * 360)} 45% 88%)`; pen.fillRect(0, 0, w, h);
			pen.font = '600 110px Helvetica'; pen.fillStyle = '#1d1f28'; pen.fillText('what we saw in part ' + n, edge * 3, 130);
			pen.font = '42px Helvetica'; lines(pen, 0, 9, 380, 42, edge * 3, w / 2.4, n);
			for (let i = 0; i < 7; i++) { pen.fillStyle = `hsl(${Math.floor(r() * 360)} 60% 50%)`; const tall = 150 + r() * 700; pen.fillRect(w * 0.55 + i * 140, h - 180 - tall, 100, tall); }
		} else {
			pen.font = `${size}px Menlo`;
			const step = size * 1.5, off = kind === 'scroll' ? n * 24 : 0;
			// A page that scrolls goes on for 1024 pictures.
			lines(pen, Math.floor(off / step), Math.floor(off / step) + Math.ceil(h / step) + 1, 8 - (off % step), size, edge * 2, w - edge * 4, kind === 'scroll' ? 0 : n);
			if (kind === 'moving') {
				const film = pen.createLinearGradient(1500, 100, 2400, 700);
				for (let i = 0; i <= 8; i++) film.addColorStop(i / 8, `hsl(${(i * 47 + n * 5) % 360} 70% ${40 + 20 * Math.sin(i + n / 7)}%)`);
				pen.fillStyle = film; pen.fillRect(1500, 100, 900, 600);
				for (let i = 0; i < 30; i++) { pen.fillStyle = `hsl(${i * 40} 80% 60%)`; pen.fillRect(1500 + ((i * 97 + n * (3 + (i % 5))) % 860), 100 + ((i * 61 + n * (2 + (i % 3))) % 560), 40, 40); }
				const [x, y] = [200 + 500 * (1 + Math.sin(n / 40)), 250 + 300 * (1 + Math.cos(n / 55))];
				pen.fillStyle = '#e9ebf2'; pen.fillRect(x, y, 900, 560); pen.fillStyle = '#3b3f51'; pen.fillRect(x, y, 900, 44);
				pen.save(); pen.beginPath(); pen.rect(x, y + 44, 900, 516); pen.clip(); lines(pen, 0, 15, y + 60, size, x + 20, 850, 7); pen.restore();
			}
		}
		// The number down the left, and turned around down the right.
		for (let bit = 0; bit < BITS; bit++) for (const side of [0, 1]) {
			pen.fillStyle = ((n >> bit) & 1) ^ side ? '#fff' : '#000';
			pen.fillRect(side ? w - edge : 0, Math.floor((bit * h) / BITS), edge, Math.ceil(h / BITS));
		}
	}
	window.screenKind = SHARE.kind;
	const record = (window.shared = { sent: [], got: [] });
	const mine = new Set();
	/**
	 * `text` and the like change by the page and stand still between. A tab that is really shared was seen to send its
	 * picture once a second while it stands still, so this does too. (Chrome without a window can't share a real one.)
	 */
	navigator.mediaDevices.getDisplayMedia = async ({ video }) => {
		const { w, h, each } = KINDS[window.screenKind], canvas = Object.assign(document.createElement('canvas'), { width: w, height: h }), pen = canvas.getContext('2d');
		const track = canvas.captureStream().getVideoTracks()[0], fits = Math.min(1, 2560 / w);
		await track.applyConstraints({ width: w * fits, height: h * fits, frameRate: video.frameRate?.ideal ?? video.frameRate });
		mine.add(track.id);
		const settings = track.getSettings.bind(track);
		track.getSettings = () => ({ ...settings(), displaySurface: 'window' });
		const from = performance.now();
		let was = -1, drew = 0;
		const next = () => {
			if (track.readyState === 'ended') return;
			requestAnimationFrame(next);
			const now = performance.now(), past = now - from, n = (each ? 1 + Math.floor(past / each) : Math.floor((past * 60) / 1000)) % 1024;
			if (n === was && now - drew < 1000) return;
			drew = now;
			draw(pen, window.screenKind, n);
			if (n !== was) record.sent.push([Date.now(), n]);
			was = n;
		};
		next();
		return new MediaStream([track]);
	};

	const small = new OffscreenCanvas(320, 180).getContext('2d', { willReadFrequently: true });
	const number = (video) => {
		small.drawImage(video, 0, 0, 320, 180);
		const cols = [2, 314].map((x) => small.getImageData(x, 0, 4, 180).data);
		let n = 0;
		for (let bit = 0; bit < BITS; bit++) {
			const [left, right] = cols.map((col) => { let sum = 0; for (let y = 6; y < 12; y++) for (let x = 0; x < 4; x++) sum += col[4 * ((bit * 18 + y) * 4 + x) + 1]; return sum / 24; });
			if (Math.abs(left - right) < 90) return -1;
			if (left > right) n |= 1 << bit;
		}
		return n;
	};
	// A piece in the middle at the size it was sent, as someone who reads it sees it.
	const [CW, CH] = [480, 240];
	const crop = () => new OffscreenCanvas(CW, CH).getContext('2d', { willReadFrequently: true });
	const [theirs, right] = [crop(), crop()];
	let whole, last = '', gray;
	const grays = (pen) => { const { data } = pen.getImageData(0, 0, CW, CH), out = new Uint8Array(CW * CH); for (let i = 0; i < out.length; i++) out[i] = 0.299 * data[4 * i] + 0.587 * data[4 * i + 1] + 0.114 * data[4 * i + 2]; return out; };
	/** As good as it can get: a screen larger than what is sent has lost some already. */
	const ask = (from, w, h, x, y) => {
		const fits = Math.min(1, 2560 / w), sent = new OffscreenCanvas(w * fits, h * fits), pen = sent.getContext('2d');
		pen.imageSmoothingQuality = right.imageSmoothingQuality = 'high'; pen.drawImage(from, 0, 0, sent.width, sent.height);
		right.drawImage(sent, x * fits, y * fits, CW * fits, CH * fits, 0, 0, CW, CH);
	};
	function clear(video, n) {
		const kind = window.screenKind, { w, h } = KINDS[kind], [x, y] = kind === 'small' ? [200, 150] : kind === 'slides' ? [240, 380] : [w * 0.2, h * 0.4];
		if (last !== kind + n) { if (whole?.canvas.width !== w) whole = new OffscreenCanvas(w, h).getContext('2d'); draw(whole, kind, n); ask(whole.canvas, w, h, x, y); gray = grays(right); last = kind + n; }
		const [sx, sy] = [(video.videoWidth ?? video.naturalWidth) / w, (video.videoHeight ?? video.naturalHeight) / h];
		theirs.imageSmoothingQuality = 'high'; theirs.drawImage(video, x * sx, y * sy, CW * sx, CH * sy, 0, 0, CW, CH);
		return SHARE.sharp(gray, grays(theirs), CW, CH, 0);
	}
	window.piece = async () => { const both = new OffscreenCanvas(CW, CH * 2), pen = both.getContext('2d'); pen.drawImage(right.canvas, 0, 0); pen.drawImage(theirs.canvas, 0, CH); const bytes = new Uint8Array(await (await both.convertToBlob()).arrayBuffer()); let s = ''; for (const b of bytes) s += String.fromCharCode(b); return btoa(s); };
	const watched = new WeakSet();
	let looked = 0, best = [-1, 0];
	const watch = (video) => {
		const look = () => {
			video.requestVideoFrameCallback?.(look);
			// Under a still picture nobody sees the video.
			if (video.srcObject && document.querySelector('img.glimpse')?.naturalWidth) return;
			if (video.srcObject?.getVideoTracks().some((track) => mine.has(track.id))) return;
			const now = Date.now(), n = number(video);
			if (n < 0) return;
			// Of a page that stands still each picture until it is sharp, of what moves some.
			const due = KINDS[window.screenKind].each ? n !== best[0] || best[1] < 0.97 : now - looked > 400;
			let how = null;
			if (due) { how = clear(video, n); looked = now; best = [n, how]; }
			record.got.push([now, n, video.videoWidth ?? video.naturalWidth, how]);
		};
		if (video.requestVideoFrameCallback) video.requestVideoFrameCallback(look);
		else video.addEventListener('load', look), video.naturalWidth && look();
	};
	setInterval(() => { for (const video of document.querySelectorAll('video, img.glimpse')) if (!watched.has(video)) { watched.add(video); watch(video); } }, 20);
}
