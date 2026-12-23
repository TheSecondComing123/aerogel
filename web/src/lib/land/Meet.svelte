<script lang="ts">
	import pause from '@phosphor-icons/core/assets/duotone/pause-duotone.svg?raw';
	import play from '@phosphor-icons/core/assets/duotone/play-duotone.svg?raw';
	import { onMount } from 'svelte';
	import Icon from '#lib/Icon.svelte';
	import { END, JUMPS, START } from './film.ts';
	import { book, leaf } from './pages.svelte.ts';
	import Stage from './Stage.svelte';

	const all = book();
	const page = leaf();
	/** Seconds into the call. Until it plays, a moment with two people in it. */
	let t = $state(24);
	let going = $state(false);
	const chapter = $derived(JUMPS.findLastIndex(([at]) => t >= at));

	onMount(() => {
		if (all.calm) return;
		t = START;
		going = true;
	});
	// Plays only while this page can be seen.
	$effect(() => {
		if (!going || !page.live) return;
		let last = performance.now();
		let frame = requestAnimationFrame(function tick(now) {
			t += Math.min(0.1, (now - last) / 1000);
			last = now;
			if (t >= END) t = START;
			frame = requestAnimationFrame(tick);
		});
		return () => cancelAnimationFrame(frame);
	});
</script>

<h2>the call follows the conversation.</h2>
<p class="big">most calls put everyone in the same small box and leave you to find who's talking. the mac app shows you the right person, the way a film does.</p>
<div class="jumps">
	<button class="play" aria-label={going ? 'pause' : 'play'} onclick={() => (going = !going)}><Icon svg={going ? pause : play} /></button>
	{#each JUMPS as [at, name], i (at)}
		<button
			aria-current={i === chapter ? 'true' : undefined}
			onclick={() => {
				t = at;
				going = true;
			}}>{name}</button
		>
	{/each}
</div>
<div class="duo">
	{#each ['grid', 'film'] as const as view, i (view)}
		<div class={view}>
			<h3 id={view}>{i ? 'the same call in aerogel' : 'a normal call'}</h3>
			<p class="why" id="why-{view}">{JUMPS[chapter][2 + i]}</p>
			<div class="fit" role="img" aria-labelledby={view} aria-describedby="why-{view}"><Stage {view} {t} tall={all.tall} /></div>
		</div>
	{/each}
</div>

<style>
	:global(.pg.meet) {
		display: flex;
		flex-direction: column;
		justify-content: center;
		padding-top: 84px;
		padding-bottom: 28px;
		background: var(--dark);
		color: var(--ink);
	}

	h2 {
		max-width: none;
		font-size: clamp(38px, 4.4vw, 64px);
	}

	.big {
		max-width: 44em;
		margin-top: 0.7em;
	}

	.jumps {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 6px clamp(18px, 2vw, 30px);
		margin: clamp(14px, 2.6svh, 26px) 0;
	}

	.jumps button {
		padding: 5px 0;
		background: none;
		font-size: clamp(17px, 1.4vw, 20px);
		font-weight: 400;
		transition: font-weight 0.3s var(--ease);
	}

	.jumps button:not(.play):is(:hover, :active) {
		background: none;
	}

	.jumps button:not(.play):hover {
		text-decoration: underline;
		text-underline-offset: 5px;
	}

	.jumps button[aria-current] {
		font-weight: 800;
	}

	.jumps .play {
		flex: none;
		width: 44px;
		height: 44px;
		padding: 0;
		background: var(--ink);
		color: var(--dark);
	}

	.jumps .play:active {
		scale: 0.95;
	}

	.duo {
		display: grid;
		grid-template-columns: 2fr 3fr;
		gap: 0 clamp(24px, 3vw, 44px);
		/* As big as leaves the whole page in the window, but never too small to read. */
		width: min(100%, max(640px, calc((100svh - 300px - 10.5vw) * 2.72)));
	}

	h3 {
		font-size: clamp(22px, 2vw, 29px);
		font-weight: 400;
		line-height: 1.1;
	}

	.film h3 {
		font-weight: 800;
	}

	.why {
		min-height: 2.64em;
		margin: 0.35em 0 0.8em;
		font-size: clamp(16px, 1.35vw, 19px);
		line-height: 1.32;
		text-wrap: balance;
	}

	.fit {
		position: relative;
		aspect-ratio: 1000 / 625;
		overflow: hidden;
		container-type: inline-size;
		border-radius: 5px;
		background: var(--tile);
		transition: background-color 0.6s;
	}

	@media (max-width: 760px) {
		:global(.pg.meet) {
			padding-top: 80px;
		}

		.big {
			display: none;
		}

		.jumps {
			flex-wrap: nowrap;
			margin-right: calc(var(--x) * -1);
			overflow-x: auto;
			scrollbar-width: none;
		}

		.jumps button {
			flex: none;
			white-space: nowrap;
		}

		.duo {
			grid-template-columns: 1fr;
			width: 100%;
		}

		.why {
			margin-bottom: 0.5em;
		}

		.film {
			margin-top: 12px;
		}

		.grid .fit {
			aspect-ratio: 560 / 240;
		}

		.film .fit {
			aspect-ratio: 560 / 380;
		}
	}
</style>
