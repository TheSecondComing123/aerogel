<script lang="ts">
	import { COLORS, type Point, shapeCache, width } from './draw.ts';
	import type { Stroke } from './call.svelte.ts';

	type Props = {
		strokes: Stroke[];
		/** How big the picture is. */
		w: number;
		h: number;
		/** The tools are out. */
		open: boolean;
	 	draw: (point: Point) => void;
		lift: () => void;
	};
	let { strokes, w, h, open, draw, lift }: Props = $props();
	const shape = shapeCache();

	/** A mouse moves this far before it draws with the tools away, or a click would leave a dot. */
	const SLACK = 4;

	let down = false;
	let from: PointerEvent | undefined;

	function point(event: PointerEvent, sheet = event.currentTarget as Element) {
		const box = sheet.getBoundingClientRect();
		draw([(event.clientX - box.x) / box.width, (event.clientY - box.y) / box.height]);
	}

	function press(event: PointerEvent) {
		if (event.button || !event.isPrimary) return;
		// A finger may only want to scroll.
		if (!open && event.pointerType === 'touch') return;
		(event.currentTarget as Element).setPointerCapture(event.pointerId);
		if (!open) return void (from = event);
		down = true;
		point(event);
	}

	function move(event: PointerEvent) {
		if (!event.isPrimary) return;
		if (from && Math.hypot(event.x - from.x, event.y - from.y) > SLACK) {
			point(from, event.currentTarget as Element);
			from = undefined;
			down = true;
		}
		if (down) point(event);
	}

	function end() {
		if (down) lift();
		down = false;
		from = undefined;
	}

	$effect(() => end);
</script>

<!-- A click here leaves the keyboard where it was. -->
<svg
	role="presentation"
	class={{ open }}
	viewBox="0 0 {w} {h}"
	onmousedown={(event) => event.preventDefault()}
	onpointerdown={press}
	onpointermove={move}
	onlostpointercapture={end}
>
	{#each strokes.map((stroke) => ({ ...stroke, d: shape(stroke.look, stroke.points, w, h) })) as { id, d, look, fading } (id)}
		<g class={{ fading }}>
			{#if look.tool !== 'marker'}<path {d} class="edge" stroke-width={width(look) + 3} />{/if}
			<path {d} class={look.tool} stroke={COLORS[look.color]} stroke-width={width(look)} />
		</g>
	{/each}
</svg>

<style>
	svg {
		position: absolute;
		inset: 0;
		width: 100%;
		height: 100%;
	}

	.open {
		cursor: crosshair;
		touch-action: none;
	}

	path {
		fill: none;
		stroke-linecap: round;
		stroke-linejoin: round;
	}

	/* Or orange is lost on orange. */
	.edge {
		stroke: #fff;
	}

	.marker {
		opacity: 0.4;
	}

	g {
		transition: opacity 0.5s ease;
	}

	.fading {
		opacity: 0;
	}
</style>
