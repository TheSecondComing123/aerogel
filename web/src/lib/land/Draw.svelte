<script lang="ts">
	import Game from './Game.svelte';
	import { book, leaf } from './pages.svelte.ts';
	import Person from './Person.svelte';

	const all = book();
	const page = leaf();
	type Line = { id: number; points: string; done: boolean };
	let lines = $state<Line[]>([]);
	/** The one being drawn. */
	let line: Line | undefined;
	let count = 0;
	let canvas: HTMLElement;

	/** Where on the shared screen the pointer is, which is cut to fit. */
	function at(e: PointerEvent) {
		const box = canvas.getBoundingClientRect();
		const k = Math.max(box.width / 1600, box.height / 1000);
		return `${(e.clientX - box.x - box.width / 2) / k + 800},${(e.clientY - box.y - box.height / 2) / k + 500} `;
	}

	function down(e: PointerEvent) {
		lines.push({ id: count++, points: at(e) + at(e), done: false });
		line = lines.at(-1);
		canvas.setPointerCapture(e.pointerId);
	}

	function up() {
		const drawn = line;
		line = undefined;
		if (!drawn || all.calm) return;
		drawn.done = true;
		setTimeout(() => lines.splice(lines.indexOf(drawn), 1), 3600);
	}
</script>

<!-- A thick marker in the color of whoever holds it. Theirs draw themselves, ours follows the hand. -->
<div
	class="canvas"
	bind:this={canvas}
	role="img"
	aria-label="a shared screen with a game on it. ben and ana have drawn on it with markers, and so can you."
	onpointerdown={down}
	onpointermove={(e) => line && (line.points += at(e))}
	onpointerup={up}
	onpointercancel={up}
>
	<Game cam={0.62} />
	<svg class={['ink', { live: page.live }]} viewBox="0 0 1600 1000" preserveAspectRatio="xMidYMid slice">
		<path class={{ go: page.heard > 1 }} pathLength="1" d="M452 612C520 452 770 436 872 640" style:--m="var(--ana)" stroke-width="20" />
		<path
			class={{ go: page.heard > 0 }}
			pathLength="1"
			d="M1012 574C930 566 838 600 818 664C800 728 884 778 984 772C1086 766 1168 716 1146 650C1126 596 1010 584 900 622C872 632 850 648 838 672"
			style:--m="var(--ben)"
			stroke-width="18"
		/>
		{#each lines as { id, points, done } (id)}
			<polyline class={{ done }} {points} style:--m="var(--you)" stroke-width="18" />
		{/each}
	</svg>
</div>
<div class="side">
	<h2>just circle it.</h2>
	<p class="big">when someone shows their screen, everyone can draw right on it. no more “up a bit, no, left.” the marks fade by themselves. go on, draw on this one.</p>
	<div class="cast">
		<Person who="ben" say="people quit here." look={[-1, -0.6]} pop s={0.7} i={0} right />
		<Person who="ana" hat say="they jump too early." look={[-1, -0.4]} pop s={1.2} i={1} right />
	</div>
</div>

<style>
	:global(.pg.draw) {
		display: grid;
		grid-template-columns: minmax(0, 1.55fr) minmax(0, 1fr);
		gap: 0 clamp(28px, 4vw, 64px);
		padding-bottom: 0;
		background: var(--priya);
	}

	.canvas {
		position: relative;
		align-self: center;
		aspect-ratio: 16 / 10;
		overflow: hidden;
		margin: 0 0 var(--x) calc(var(--x) * -1);
		border-radius: 0 5px 5px 0;
		cursor: crosshair;
		touch-action: pan-y;
	}

	.ink {
		position: absolute;
		inset: 0;
		width: 100%;
		height: 100%;
	}

	.ink > * {
		fill: none;
		stroke: var(--m);
		stroke-linecap: round;
		stroke-linejoin: round;
		filter: drop-shadow(9px -8px 0 var(--m));
		transition: stroke 0.6s;
	}

	:global(.js) path {
		stroke-dasharray: 1;
		stroke-dashoffset: 1;
		opacity: 0;
	}

	:global(.js) path.go {
		animation: pen 9s infinite;
	}

	.ink:not(.live) path {
		animation-play-state: paused;
	}

	@keyframes pen {
		0% {
			stroke-dashoffset: 1;
			opacity: 1;
		}

		9%,
		70% {
			stroke-dashoffset: 0;
			opacity: 1;
		}

		80%,
		100% {
			stroke-dashoffset: 0;
			opacity: 0;
		}
	}

	/* As long as in the app, crates/app/src/draw.rs. */
	polyline.done {
		opacity: 0;
		transition: opacity 0.5s 3s;
	}

	.side {
		display: flex;
		flex-direction: column;
		min-width: 0;
	}

	h2 {
		margin-top: auto;
	}

	.cast {
		--u: min(24svh, 18vw);
		margin-top: auto;
		padding-top: 110px;
	}

	@media (max-width: 760px) {
		:global(.pg.draw) {
			display: flex;
			flex-direction: column;
		}

		.canvas {
			order: 2;
			align-self: stretch;
			margin: 24px calc(var(--x) * -1) 0;
			border-radius: 0;
		}

		.side {
			display: contents;
		}

		h2 {
			margin-top: 0;
		}

		.cast {
			--u: 30vw;
			order: 3;
			padding-top: 90px;
		}
	}

	@media (prefers-reduced-motion: reduce) {
		path {
			stroke-dashoffset: 0 !important;
			opacity: 1 !important;
		}
	}
</style>
