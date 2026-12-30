<script lang="ts">
	import { COLORS, hits, letters, type Look, type Point, shapeCache, type Tool, width } from './draw.ts';
	import type { Stroke } from './call.svelte.ts';
	import { label, wheel } from './rules.ts';

	type Props = {
		strokes: Stroke[];
		/** How big the picture is. */
		w: number;
		h: number;
		/** The tools are out. */
		open: boolean;
		/** What the next mark looks like, and what makes it. */
		look: Look;
		tool: Tool | 'eraser';
		/** Those the eraser can take. */
		ours: Stroke[];
	 	draw: (point: Point) => void;
		lift: () => void;
		resize: (by: number) => void;
		write: (point: Point, text: string) => void;
		erase: (marks: Stroke[]) => void;
	};
	let { strokes, w, h, open, look, tool, ours, draw, lift, resize, write, erase }: Props = $props();
	const shape = shapeCache();

	/** A mouse moves this far before it draws with the tools away, or a click would leave a dot. */
	const SLACK = 4;
	/** How long the ring that shows a new size stays. */
	const RING = 1000;
	/** The most letters in a text. The rules cut what is longer. */
	const LETTERS = 80;

	let down = false;
	let from: PointerEvent | undefined;
	/** Where on the picture the ring is, in pixels. */
	let ring = $state<Point>();
	let ringed: ReturnType<typeof setTimeout>;
	/** Where the words being typed go. */
	let writing = $state<Point>();
	let words = $state('');

	function place(event: MouseEvent, sheet = event.currentTarget as Element): Point {
		const box = sheet.getBoundingClientRect();
		return [(event.clientX - box.x) / box.width, (event.clientY - box.y) / box.height];
	}

	function point(event: PointerEvent, sheet = event.currentTarget as Element) {
		const [x, y] = place(event, sheet);
		if (tool === 'eraser') erase(ours.filter((mark) => hits(mark, [x * w, y * h], w, h)));
		else draw([x, y]);
	}

	function press(event: PointerEvent) {
		if (event.button || !event.isPrimary) return;
		// A finger may only want to scroll.
		if (!open && event.pointerType === 'touch') return;
		ring = undefined;
		if (open && tool === 'text') {
			// A press beside the words puts them down, and only that.
			if (writing) return put();
			return void (writing = place(event));
		}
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

	/** Scrolling over the picture makes what we hold thicker or thinner. Not with the tools away: people scroll a shared page by habit. */
	function roll(event: WheelEvent) {
		// A pinch comes as a wheel with ctrl.
		if (!open || event.ctrlKey) return;
		event.preventDefault();
		if (down || tool === 'eraser') return;
		// A mouse wheel counts in lines, or on a Mac in parts of a pixel.
		const by = wheel(-event.deltaY, event.deltaMode !== 0 || !Number.isInteger(event.deltaY), performance.now());
		if (!by) return;
		resize(by);
		const [x, y] = place(event);
		ring = [x * w, y * h];
		clearTimeout(ringed);
		ringed = setTimeout(() => (ring = undefined), RING);
	}

	function put() {
		const text = label(words) ?? '';
		if (writing && text) write(writing, text);
		writing = undefined;
		words = '';
	}

	function type(event: KeyboardEvent) {
		if (event.isComposing) return;
		if (event.key !== 'Enter' && event.key !== 'Escape') return;
		// Escape puts the tools away otherwise.
		event.stopPropagation();
		event.preventDefault();
		if (event.key === 'Escape') words = '';
		put();
	}

	$effect(() => end);
	$effect(() => () => clearTimeout(ringed));
	$effect(() => {
		if (!open || tool !== 'text') put();
	});
	const high = $derived(look.tool === 'text' ? letters(look.size, h) : width(look));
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
	onwheel={roll}
>
	{#each strokes.map((stroke) => ({ ...stroke, d: shape(stroke.look, stroke.points, w, h) })) as { id, d, look, text, points, fading } (id)}
		<g class={{ fading }}>
			{#if look.tool === 'text'}
				{#if points[0]}<text x={points[0][0] * w} y={points[0][1] * h} font-size={letters(look.size, h)} fill={COLORS[look.color]}>{text}</text>{/if}
			{:else}
				<!-- A laser is the other way round: white, in its color. -->
				{#if look.keep && look.tool !== 'marker'}<path {d} class="edge" stroke-width={width(look) + 3} />{/if}
				<path {d} class={look.tool} stroke={COLORS[look.color]} stroke-width={width(look) + (look.keep ? 0 : 3)} />
				{#if !look.keep}<path {d} class="edge" stroke-width={width(look) / 2} />{/if}
			{/if}
		</g>
	{/each}
	{#if ring}
		<circle class="ring edge" cx={ring[0]} cy={ring[1]} r={high / 2} stroke-width="4" />
		<circle class="ring" cx={ring[0]} cy={ring[1]} r={high / 2} stroke={COLORS[look.color]} stroke-width="2" />
	{/if}
</svg>
{#if writing}
	<!-- svelte-ignore a11y_autofocus -->
	<input
		autofocus
		aria-label="text on the screen"
		maxlength={LETTERS}
		size={Math.max(words.length + 1, 4)}
		style:left="{writing[0] * 100}%"
		style:top="{writing[1] * 100}%"
		style:font-size="{letters(look.size, h)}px"
		style:color={COLORS[look.color]}
		bind:value={words}
		onkeydown={type}
		onblur={put}
	/>
{/if}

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

	path,
	circle {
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

	.ring {
		pointer-events: none;
	}

	text,
	input {
		font-family: inherit;
		font-weight: 600;
		line-height: 1;
	}

	/* Its point is where its left end is, halfway up. White around it, as around the lines. */
	text {
		dominant-baseline: central;
		stroke: #fff;
		stroke-width: 3px;
		stroke-linejoin: round;
		paint-order: stroke;
		user-select: none;
	}

	input {
		position: absolute;
		translate: 0 -50%;
		box-sizing: content-box;
		min-height: 0;
		height: 1em;
		padding: 0;
		border: 0;
		border-bottom: 2px solid currentColor;
		border-radius: 0;
		background: none;
		outline: none;
		caret-color: currentColor;
		-webkit-text-stroke: 3px #fff;
		paint-order: stroke;
	}

	g {
		transition: opacity 0.5s ease;
	}

	.fading {
		opacity: 0;
	}
</style>
