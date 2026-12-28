<script lang="ts">
	import pause from '@phosphor-icons/core/assets/duotone/pause-duotone.svg?raw';
	import play from '@phosphor-icons/core/assets/duotone/play-duotone.svg?raw';
	import { onMount } from 'svelte';
	import Icon from '#lib/Icon.svelte';
	import { END, SHOTS, shotAt } from './film.ts';
	import { book, leaf } from './pages.svelte.ts';
	import Stage from './Stage.svelte';

	const all = book();
	const page = leaf();
	/** Seconds into the call. Until it plays, a moment with two people in it. */
	let t = $state(12);
	let going = $state(false);
	/** Everyone in a box of their own, whatever is said. */
	let grid = $state(false);
	const shot = $derived(shotAt(Math.max(0, t)));
	const line = $derived(grid ? "like the boxes better? they're one button away." : shot.line);

	onMount(() => {
		if (all.calm) return;
		// The page is still turning, and the first sentence takes a moment to read.
		t = -1.8;
		going = true;
	});
	$effect(() => {
		if (all.calm) going = false;
	});
	// Plays only while this page can be seen, and not before it has come up.
	$effect(() => {
		if (!going || !page.live || !page.on) return;
		let last = performance.now();
		let frame = requestAnimationFrame(function tick(now) {
			if (now - last >= 30) {
				t += Math.min(0.1, (now - last) / 1000);
				last = now;
				if (t >= END) t = -1;
			}
			frame = requestAnimationFrame(tick);
		});
		return () => cancelAnimationFrame(frame);
	});
</script>

<h2>the call follows the conversation.</h2>
<p class="big">{#key line}<span>{line}</span>{/key}</p>
<!-- The sentence says what is in it. -->
<div class="fit" aria-hidden="true"><Stage t={Math.max(0, t)} {grid} /></div>
<div class="shots">
	<button class="play" aria-label={going ? 'pause the demo' : 'play the demo'} onclick={() => (going = !going)}><Icon svg={going ? pause : play} /></button>
	{#each SHOTS.filter((shot) => shot.name) as { at, name } (at)}
		<button
			data-bold={name}
			aria-current={!grid && at === shot.at ? 'true' : undefined}
			onclick={() => {
				t = at;
				grid = false;
			}}>{name}</button
		>
	{/each}
	<button class="all" data-bold="show the grid" aria-pressed={grid} onclick={() => (grid = !grid)}>show the grid</button>
</div>

<style>
	:global(.pg.meet) {
		display: flex;
		flex-direction: column;
		padding-bottom: 24px;
		color: var(--ink);
	}

	h2 {
		max-width: none;
	}

	.big {
		max-width: none;
		margin-top: 0.5em;
		font-size: clamp(19px, 1.9vw, 30px);
	}

	.big span {
		display: block;
		transition: opacity 0.35s var(--ease);

		@starting-style {
			opacity: 0;
		}
	}

	/* All the page has left. */
	.fit {
		position: relative;
		flex: 1 0 180px;
		margin: clamp(16px, 2.8svh, 28px) 0 14px;
		overflow: hidden;
		border-radius: var(--corner);
		background: var(--tile);
		transition: background-color 0.6s;
	}

	.shots {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 6px clamp(18px, 2vw, 30px);
	}

	.shots button:not(.play) {
		display: block;
	}

	.shots button {
		padding: 10px 0;
		min-height: 44px;
		background: none;
		font-size: clamp(17px, 1.4vw, 20px);
		font-weight: 400;
		text-align: left;
		transition: font-weight 0.3s var(--ease);
	}

	/* As wide as it gets, so the rest stay put when it does. */
	.shots button::after {
		content: attr(data-bold);
		display: block;
		height: 0;
		overflow: hidden;
		font-weight: 800;
		visibility: hidden;
	}

	.shots button:not(.play):is(:hover, :active) {
		background: none;
	}

	.shots button:not(.play):hover {
		text-decoration: underline;
		text-underline-offset: 5px;
	}

	.shots :is([aria-current], [aria-pressed='true']) {
		font-weight: 800;
	}

	.shots .play {
		flex: none;
		width: 44px;
		height: 44px;
		padding: 0;
		background: var(--ink);
		color: var(--dark);
	}

	.shots .play:active {
		scale: 0.95;
	}

	.shots .all {
		margin-left: auto;
		text-align: right;
	}

	@media (max-width: 760px) {
		/* Room for the longest, so the picture holds still. */
		.big {
			min-height: 2.76em;
		}

		.shots {
			gap: 4px 16px;
		}

		.shots .all {
			margin-left: 0;
			text-align: left;
		}
	}
</style>
