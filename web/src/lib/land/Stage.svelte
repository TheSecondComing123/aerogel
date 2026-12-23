<script lang="ts">
	import { fade } from 'svelte/transition';
	import Block from '#lib/Block.svelte';
	import { scene, type View, WIDER } from './film.ts';
	import Game from './Game.svelte';

	let { view, t, tall }: { view: View; t: number; tall: boolean } = $props();

	const now = $derived(scene(view, t, tall));
	const grid = $derived(view === 'grid');
	/** A length of the stage, whatever size it is shown at. */
	const u = (n: number) => `calc(var(--u) * ${+n.toFixed(2)})`;
</script>

<div class="stage" style:--w={now.W}>
	<div class="share" style:left={u(now.share.x)} style:top={u(now.share.y)} style:width={u(now.share.w)} style:height={u(now.share.h)} style:opacity={now.shared ? 1 : 0}>
		<Game cam={t >= WIDER ? 0.62 : 1.25} slow />
	</div>
	<div class="lines">
		{#each now.lines as line (line.said)}
			<p class={{ up: line.up }} style:left={u(line.x)} style:top={u(line.y)} style:width={u(line.w)} transition:fade={{ duration: 300 }}>
				{#if line.away}<b style:color="var(--{line.who})">{line.who}</b>{/if}
				{line.text}
			</p>
		{/each}
	</div>
	{#each now.people as p (p.who)}
		<div
			class={['panel', { tile: grid, room: !grid && !p.small, slim: grid && p.w < 300, ring: p.ring }]}
			style:--color="var(--{p.who})"
			style:left={u(p.x)}
			style:top={u(p.y)}
			style:width={u(p.w)}
			style:height={u(p.h)}
			style:z-index={p.small ? 3 : 1}
		>
			<div class="block" style:height={u(p.block)} style:bottom={u(-p.sink)} style:scale={p.loud ? `${1 - p.loud * 0.012} ${1 + p.loud * 0.03}` : null}>
				<Block hat={p.who === 'ana'} room x={(p.eyes[0] * 88) / 90} y={(p.eyes[1] * 44) / 45} />
			</div>
			<b class={{ heard: p.loud > 0, hidden: p.small && !grid }}>{p.who}</b>
		</div>
	{/each}
</div>

<style>
	.stage {
		--u: calc(100cqw / var(--w));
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
			background-color var(--t);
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

	.slim .block {
		left: 72%;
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

	.tile b {
		font-size: calc(var(--u) * 34);
		font-weight: 400;
	}

	.ring::after {
		content: '';
		position: absolute;
		inset: 0;
		border: calc(var(--u) * 6) solid var(--color);
	}

	.share {
		z-index: 2;
		overflow: hidden;
		background: #1b3345;
		transition:
			left var(--t) var(--move),
			width var(--t) var(--move),
			height var(--t) var(--move),
			opacity 0.4s;
	}

	.lines {
		inset: 0;
		z-index: 4;
		pointer-events: none;
	}

	.lines p {
		position: absolute;
		font-size: calc(var(--u) * 27);
		line-height: 1.3;
		font-weight: 450;
		transition:
			left var(--t) var(--move),
			top var(--t) var(--move),
			width var(--t) var(--move);
	}

	.lines p.up {
		translate: 0 -100%;
	}

	.lines b {
		font-weight: 750;
	}
</style>
