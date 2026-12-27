const kit={Track:{Source:{Camera:'camera'}}}; const GENTLE=30_000, FULL=3000;
export class C { #held = new Set<string>(); #least?: number; #gentle = -FULL;
async hold(pictures: any[], none: Set<string>, small: Set<string>, middle: Set<string>) {
		for (const { source, sender } of pictures) {
			const gentle = source === kit.Track.Source.Camera && small.has(source);
			if (gentle) this.#gentle = performance.now();
			const full = source === kit.Track.Source.Camera && performance.now() - this.#gentle < FULL;
			const most = none.has(source) ? 0 : small.has(source) || (full && middle.has(source)) ? 1 : middle.has(source) ? 2 : 3;
			if (most === 3 && !this.#held.delete(source)) continue;
			if (most < 3) this.#held.add(source);
			const how = sender!.getParameters();
			// The smallest comes first.
			const [least] = how.encodings ?? [];
			if (source === kit.Track.Source.Camera) this.#least ??= least?.maxBitrate;
			const rate = gentle ? GENTLE : source === kit.Track.Source.Camera ? this.#least : least?.maxBitrate;
			if (!least || (least.maxBitrate === rate && !how.encodings.some((size, i) => size.active !== i < most))) continue;
			how.encodings.forEach((size, i) => (size.active = i < most));
			least.maxBitrate = rate;
			await sender!.setParameters(how);
		}
}}
