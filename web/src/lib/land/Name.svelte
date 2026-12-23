<script lang="ts">
	import { book, leaf } from './pages.svelte.ts';
	import Person from './Person.svelte';

	const all = book();
	const page = leaf();
	/** She talks on every other one, by herself. Pressing anywhere on the page makes her. */
	let beat = $state(0);
	const loud = $derived(page.held || (!all.calm && page.live && beat % 2 === 1));

	$effect(() => {
		const tick = setInterval(() => beat++, 2600);
		return () => clearInterval(tick);
	});
	const release = () => (page.held = false);
</script>

<h2>you always know who's talking.</h2>
<p class="big">their name gets bolder while they speak. you'll notice it without looking for it.</p>
<!-- It gets heavy when she starts talking and stays heavy until she stops. -->
<div class={['giant', { loud }]} aria-hidden="true">priya</div>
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
	<Person who="priya" say="press and hold me." look={[-0.9, 0.5]} pop />
</button>

<style>
	:global(.pg.scene.name) {
		/* Room for her name. */
		padding-bottom: 21vw;
		background: var(--ben);
		user-select: none;
		-webkit-user-select: none;
	}

	.giant {
		position: absolute;
		left: var(--x);
		bottom: 0.17em;
		font-size: 21vw;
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

	.stand {
		position: absolute;
		right: 3vw;
		bottom: 0;
		display: block;
		height: min(56svh, 36vw);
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
			padding-bottom: calc(var(--tall) + 100px);
		}

		.giant {
			position: static;
			margin-top: max(14px, 30svh - 239px);
			font-size: 30vw;
		}

		.stand {
			height: var(--tall);
		}
	}
</style>
