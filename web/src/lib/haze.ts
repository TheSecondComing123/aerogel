/**
 * Paints a slab of aerogel, which is nearly smoke: thin enough to see through where it is dark,
 * whiter where it is thick, lit from the top left. The same every time, because it is frozen.
 */
export function haze(canvas: HTMLCanvasElement, [r, g, b]: number[], thin: number, thick: number, seed: number) {
	const w = (canvas.width = canvas.clientWidth);
	const h = (canvas.height = canvas.clientHeight);
	if (!w || !h) return;
	const at = (x: number, y: number) => {
		const n = Math.sin(x * 127.1 + y * 311.7 + seed) * 43758.5453;
		return n - Math.floor(n);
	};
	const ease = (t: number) => t * t * (3 - 2 * t);
	const noise = (x: number, y: number) => {
		const [i, j] = [Math.floor(x), Math.floor(y)];
		const [u, v] = [ease(x - i), ease(y - j)];
		return (at(i, j) * (1 - u) + at(i + 1, j) * u) * (1 - v) + (at(i, j + 1) * (1 - u) + at(i + 1, j + 1) * u) * v;
	};
	const paint = canvas.getContext('2d')!;
	const image = paint.createImageData(w, h);
	for (let y = 0; y < h; y++)
		for (let x = 0; x < w; x++) {
			const [px, py] = [x / w, y / w];
			// Bent by more of itself, so that it curls instead of lying in bands.
			const bend = noise(px * 2.2 + 5, py * 2.2) - 0.5;
			const [sx, sy] = [px * 1.7 + bend * 0.9, py * 3.2 + bend * 1.6];
			const smoke = noise(sx, sy) * 0.55 + noise(sx * 2.3 + 9, sy * 2.1) * 0.3 + noise(sx * 5 + 3, sy * 4.6) * 0.15;
			const light = 1 - (x / w) * 0.5 - (y / h) * 0.5;
			// Light catches the two edges that face it.
			const edge = Math.exp(-Math.min(x, y) / 1.6) * 0.3 * light;
			const grain = (at(x, y) - 0.5) * 0.03;
			const density = thin + (thick - thin) * (light * 0.55 + ease(smoke) * 0.45) + grain;
			const white = Math.max(0, density - 0.5) * 0.5 + edge;
			image.data.set(
				[r + (255 - r) * white, g + (255 - g) * white, b + (255 - b) * white, 255 * Math.min(1, density + edge)],
				(y * w + x) * 4
			);
		}
	paint.putImageData(image, 0, 0);
}
