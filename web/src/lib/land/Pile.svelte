<script lang="ts">
	import Block from '#lib/Block.svelte';
	import { book } from './pages.svelte.ts';

	const all = book();
	const COLORS = ['you', 'ben', 'ana', 'priya', 'coral'];
	/** Fourteen in rows from the ground up, each a block further right and up than the last. */
	const pile = $derived(
		(all.tall ? [3, 3, 3, 3, 2] : [5, 4, 3, 2]).flatMap((n, row) =>
			Array.from({ length: n }, (_, k) => ({
				color: COLORS[(k * 2 + row * 3) % 5],
				x: (all.tall ? (n === 2 ? 0.5 : 0) + k : row * 0.5 + k) * 540,
				y: row * 540
			}))
		)
	);
</script>

<div class="head">
	<div>
		<h2>it's tiny. fourteen fit in one zoom.</h2>
		<p class="big">zoom also does email, calendars and documents. aerogel only does calls, so it takes up very little of your mac and it's ready as soon as you open it.</p>
	</div>
	<div>
		<div class="stats">
			<p><b>35 mb</b><span>of space.<br />zoom takes 501.</span></p>
			<p><b>0.20 s</b><span>to open.<br />zoom 2.12,<br />facetime 0.50.</span></p>
			<p><b>0.35 s</b><span>to join<br />a call.</span></p>
		</div>
		<p class="note">measured on one m5 macbook, with zoom 7.2.5 and facetime 36. opening is the middle of ten tries, after a first one. joining was timed on that mac alone, without the internet in between.</p>
	</div>
</div>
<!-- To scale by volume: one zoom is 2.44 times as wide. The numbers above say the same. -->
<div class="pile" aria-hidden="true">
	{#each pile as { color, x, y }, i (i)}
		<span class="drop" style:--color="var(--{color})" style:--px={x} style:--py={y} style:--i={i}><Block cube x={86 / 90} /></span>
	{/each}
	<p class="tag"><b>14 aerogels</b>35 mb each</p>
</div>
<div class="zoom" aria-hidden="true">
	<span class="up">
		<Block cube eyes={false}>
			<text x="228" y="748" font-size="100" font-weight="300">zoom</text>
			<text x="228" y="862" font-size="100" font-weight="750">501 mb</text>
		</Block>
	</span>
</div>

<style>
	:global(.pg.pile-up) {
		/* How wide one block is. The pile is four of them high, and needs that much room. */
		--b: min(7vw, 11.5svh);
		padding-bottom: calc(var(--b) * 4.3);
		background: var(--paper);
	}

	.head {
		position: relative;
		z-index: 1;
		display: grid;
		grid-template-columns: minmax(0, 1.15fr) minmax(0, 1fr);
		gap: 24px clamp(32px, 6vw, 96px);
	}

	.stats {
		display: grid;
		grid-template-columns: repeat(3, auto);
		justify-content: space-between;
		gap: 0 20px;
	}

	.stats b {
		display: block;
		font-size: clamp(34px, 4.3vw, 62px);
		font-weight: 750;
		line-height: 1;
		letter-spacing: -0.03em;
		white-space: nowrap;
	}

	.stats span {
		display: block;
		margin-top: 0.5em;
		font-size: clamp(16px, 1.35vw, 19px);
		line-height: 1.3;
	}

	.pile {
		--u: calc(var(--b) / 540);
		position: absolute;
		left: var(--x);
		bottom: 0;
		width: calc(var(--u) * 2840);
		height: calc(var(--u) * 2280);
	}

	.pile span {
		position: absolute;
		left: calc(var(--u) * var(--px));
		bottom: calc(var(--u) * var(--py));
		width: calc(var(--u) * 680);
		height: calc(var(--u) * 660);
	}

	:is(.pile, .zoom) :global(svg) {
		width: 100%;
		height: 100%;
		overflow: visible;
	}

	.tag {
		position: absolute;
		left: calc(100% + 1.2vw);
		bottom: 24px;
		font-size: clamp(18px, 1.6vw, 23px);
		line-height: 1.25;
		white-space: nowrap;
	}

	.tag b {
		display: block;
		font-weight: 800;
	}

	.zoom {
		--u: calc(var(--b) * 2.44 / 540);
		--color: #6b7f8c;
		--top: #b5bfc6;
		--side: #3b4a54;
		position: absolute;
		right: calc(var(--x) + 6vw);
		bottom: 0;
	}

	.zoom span {
		display: block;
		width: calc(var(--u) * 680);
		height: calc(var(--u) * 660);
	}

	text {
		fill: #eaf2fc;
	}

	:global(.js) .up {
		translate: 0 105%;
	}

	:global(.js .on) .up {
		translate: 0 0;
		transition: translate 0.8s var(--spring) 1.2s;
	}

	:global(.js) .drop {
		translate: 0 -90svh;
		opacity: 0;
	}

	:global(.js .on) .drop {
		translate: 0 0;
		opacity: 1;
		transition:
			translate 0.6s cubic-bezier(0.3, 1.25, 0.55, 1) calc(var(--i) * 70ms + 200ms),
			opacity 0.1s calc(var(--i) * 70ms + 200ms);
	}

	@media (max-width: 760px) {
		:global(.pg.pile-up) {
			--b: 13.5vw;
			min-height: max(100svh, 800px);
			padding-bottom: calc(var(--b) * 5.3);
		}

		.stats b {
			font-size: clamp(26px, 8.7vw, 34px);
		}

		.head {
			grid-template-columns: 1fr;
			gap: 20px;
		}

		.tag {
			display: none;
		}

		.zoom {
			right: var(--x);
		}
	}

	@media (prefers-reduced-motion: reduce) {
		.drop,
		.up {
			translate: 0 0 !important;
			opacity: 1 !important;
		}
	}
</style>
