<script lang="ts">
	import Block from '#lib/Block.svelte';
	import { scene, SHOTS, WIDER } from './film.ts';
	import Game from './Game.svelte';

	let { t, grid }: { t: number; grid: boolean } = $props();

	/** How high it is, in its own lengths. */
	const H = 625;
	// About what it is on a laptop, until it is measured.
	let w = $state(1296);
	let h = $state(580);
	const W = $derived((H * w) / Math.max(1, h));
	const all = $derived(grid || t < SHOTS[1].at);
	const now = $derived(scene(t, W, H, all));
	/** A length of the stage, whatever size it is shown at. */
	const u = (n: number) => `calc(var(--u) * ${+n.toFixed(2)})`;
</script>

<div class="stage" bind:clientWidth={w} bind:clientHeight={h} style:--u="{h / H}px">
	<div class="share" style:left={u(now.share.x)} style:top={u(now.share.y)} style:width={u(now.share.w)} style:height={u(now.share.h)} style:opacity={now.shared ? 1 : 0}>
		<Game cam={t >= WIDER ? 0.62 : 1.25} slow />
	</div>
	{#each now.people as p (p.who)}
		<div
			class={['panel', { tile: all, room: !all && !p.small, slim: all && now.shared, ring: p.ring }]}
			style:--color="var(--{p.who})"
			style:left={u(p.x)}
			style:top={u(p.y)}
			style:width={u(p.w)}
			style:height={u(p.h)}
			style:z-index={p.small || (all && now.shared) ? 3 : 1}
		>
			<div class="block" style:height={u(p.block)} style:bottom={u(-p.sink)} style:scale={p.loud && !all ? `${1 - p.loud * 0.012} ${1 + p.loud * 0.03}` : null}>
				<Block hat={p.who === 'ana'} room x={(p.eyes[0] * 88) / 90} y={(p.eyes[1] * 44) / 45} />
			</div>
			<b class={{ heard: p.loud > 0 && !all, hidden: p.small }}>{p.who}</b>
		</div>
	{/each}
</div>

<style>
	.stage {
		--t: 0.85s;
		position: absolute;
		inset: 0;
	}

	.stage > * {
		position: absolute;
	}

	.panel {
		overflow: hidden;
		transition:
			left var(--t) var(--move),
			top var(--t) var(--move),
			width var(--t) var(--move),
			height var(--t) var(--move),
			background-color 0.2s;
	}

	.room {
		background: color-mix(in srgb, var(--color) 30%, var(--dark));
	}

	.tile {
		background: var(--base);
	}

	.block {
		position: absolute;
		left: 50%;
		translate: -50% 0;
		transform-origin: 50% 100%;
		transition:
			height var(--t) var(--move),
			bottom var(--t) var(--move);
	}

	.block :global(svg) {
		height: 100%;
		overflow: visible;
	}

	.stage .block :global(.eyes) {
		transition-duration: 0.32s;
	}

	.panel b {
		position: absolute;
		left: calc(var(--u) * 24);
		top: calc(var(--u) * 16);
		font-size: calc(var(--u) * 30);
		font-weight: 300;
		white-space: nowrap;
		transition:
			opacity 0.3s,
			font-weight 0.4s var(--ease),
			color 0.4s;
	}

	.panel b.heard {
		color: var(--color);
		font-weight: 750;
	}

	.panel b.hidden {
		opacity: 0;
	}

	/* Beside a shared screen there is no room for it. */
	.slim b {
		opacity: 0;
	}

	.panel::after {
		content: '';
		position: absolute;
		inset: 0;
		border: calc(var(--u) * 6) solid var(--color);
		opacity: 0;
		transition: opacity 0.25s;
	}

	.ring::after {
		opacity: 1;
	}

	.share {
		z-index: 2;
		overflow: hidden;
		background: #1b3345;
		transition:
			left var(--t) var(--move),
			top var(--t) var(--move),
			width var(--t) var(--move),
			height var(--t) var(--move),
			opacity 0.4s;
	}
</style>
