<script lang="ts">
	import { COLORS, curve, type Point } from './draw.ts';
	import type { Stroke } from './call.svelte.ts';

	type Props = { strokes: Stroke[]; draw: (point: Point) => void; lift: () => void };
	let { strokes, draw, lift }: Props = $props();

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
	viewBox="0 0 1 1"
	preserveAspectRatio="none"
	onmousedown={(event) => event.preventDefault()}
	onpointerdown={press}
	onpointermove={(event) => down && event.isPrimary && point(event)}
	onlostpointercapture={end}
>
	{#each strokes.map((stroke) => ({ ...stroke, d: curve(stroke.points) })) as { id, d, color, fading } (id)}
		<g class={{ fading }}>
			<path {d} class="edge" />
			<path {d} stroke={COLORS[color % COLORS.length]} />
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
		stroke-width: 4px;
		stroke-linecap: round;
		stroke-linejoin: round;
		vector-effect: non-scaling-stroke;
	}

	/* Or orange is lost on orange. */
	.edge {
		stroke: #fff;
		stroke-width: 7px;
	}

	g {
		transition: opacity 0.5s ease;
	}

	.fading {
		opacity: 0;
	}
</style>
