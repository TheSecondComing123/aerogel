<script lang="ts">
	import { COLORS, type Point, shapeCache, width } from './draw.ts';
	import type { Stroke } from './call.svelte.ts';

	type Props = {
		strokes: Stroke[];
		/** How big the picture is. */
		w: number;
		h: number;
	 	draw: (point: Point) => void;
		lift: () => void;
	};
	let { strokes, w, h, draw, lift }: Props = $props();
	const shape = shapeCache();

	let down = false;

	function point(event: PointerEvent) {
		const box = (event.currentTarget as Element).getBoundingClientRect();
		draw([(event.clientX - box.x) / box.width, (event.clientY - box.y) / box.height]);
	}

	function press(event: PointerEvent) {
		if (event.button || !event.isPrimary) return;
		(event.currentTarget as Element).setPointerCapture(event.pointerId);
		down = true;
		point(event);
	}

	function end() {
		if (down) lift();
		down = false;
	}

	$effect(() => end);
</script>

<!-- A click here leaves the keyboard where it was. -->
<svg
	role="presentation"
	viewBox="0 0 {w} {h}"
	onmousedown={(event) => event.preventDefault()}
	onpointerdown={press}
	onpointermove={(event) => down && event.isPrimary && point(event)}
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
