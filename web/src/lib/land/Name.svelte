<script lang="ts">
	import { book, leaf } from './pages.svelte.ts';
	import Person from './Person.svelte';

	const all = book();
	const page = leaf();
	/** She talks on every other one, by herself. Pressing anywhere on the page makes her. */
	let beat = $state(0);
	const loud = $derived(page.held || (!all.calm && page.live && beat % 2 === 1));

	$effect(() => {
		if (!page.live || all.calm) return;
		const tick = setInterval(() => beat++, 2600);
		return () => clearInterval(tick);
	});
	const release = () => (page.held = false);
</script>

<h2>you always know who's talking.</h2>
<p class="big">when someone speaks, their name gets bold. if your camera's off, your block turns to look at them, so it still feels like you're there.</p>
<!-- It gets heavy when she starts talking and stays heavy until she stops. -->
<div class={['giant', { loud }]} aria-hidden="true">priya</div>
<!-- Says his line first, but stands in front of her. -->
<div class="ben"><Person who="ben" follow look={loud ? [0.9, -0.45] : undefined} say="my hair's a mess." pop /></div>
<button
	class={['stand', { loud }]}
	aria-label="hold to make priya talk"
	onkeydown={(e) => {
		if (e.key !== ' ' && e.key !== 'Enter') return;
		e.preventDefault();
		page.held = true;
	}}
	onkeyup={release}
	onblur={release}
>
	<Person who="priya" say="we can't tell. press and hold me." look={[-0.9, 0.5]} pop i={1} />
</button>

<style>
	:global(.pg.scene.name) {
		--tall: min(56svh, 36vw);
		/* Room for her name. */
		padding-bottom: 19.5vw;
		user-select: none;
		-webkit-user-select: none;
	}

	.giant {
		position: absolute;
		left: var(--x);
		bottom: 0.17em;
		font-size: 19.5vw;
		font-weight: 230;
		line-height: 0.8;
		letter-spacing: -0.04em;
		white-space: nowrap;
		pointer-events: none;
		transition: font-weight 0.7s var(--move);
	}

	.giant.loud {
		font-weight: 860;
	}

	.stand,
	.ben {
		position: absolute;
		right: 3vw;
		bottom: 0;
		height: var(--tall);
	}

	/* Between her name at its boldest and her eyes. */
	.ben {
		--bub: 150px;
		z-index: 1;
		right: calc(3vw + var(--tall) * 0.87);
		height: calc(var(--tall) * 0.45);
		pointer-events: none;
	}

	.stand {
		display: block;
		padding: 0;
		border-radius: 0;
	}

	.stand:is(:hover, :active) {
		background: none;
		scale: none;
	}

	.stand.loud :global(svg) {
		transform: scale(0.985, 1.03);
	}

	@media (max-width: 760px) {
		:global(.pg.scene.name) {
			--tall: min(40svh, 74vw);
			/* Room for her and what she says. */
			padding-bottom: calc(var(--tall) + 126px);
		}

		.ben {
			--bub: 112px;
			right: calc(3vw + var(--tall) * 0.8);
		}

		.giant {
			position: static;
			margin-top: max(14px, 30svh - 239px);
			font-size: 30vw;
		}
	}
</style>
