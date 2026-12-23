<script lang="ts">
	import { book } from './pages.svelte.ts';
	import Person from './Person.svelte';
	import { type Theme, THEMES } from './themes.ts';

	const all = book();
</script>

<div class="top">
	<h2>your call, your colors.</h2>
	<p class="big">pick one and this whole page changes with it, just like the app. or make your own.</p>
</div>
<div class="sws">
	{#each Object.entries(THEMES) as [name, { base, ink, you }], i (name)}
		<button class="sw" aria-pressed={all.theme === name} style:--c={base} style:--k={ink} style:--you={you} style:--i={i} onclick={() => (all.theme = name as Theme)}>
			{name}
			<span class="stand"><Person who="you" follow /></span>
		</button>
	{/each}
</div>

<style>
	:global(.pg.themes) {
		display: flex;
		flex-direction: column;
		padding: max(96px, var(--x)) 0 0;
		background: var(--base);
		color: var(--ink);
	}

	.top {
		padding: 0 var(--x) clamp(24px, 5svh, 56px);
	}

	.sws {
		flex: 1;
		display: grid;
		grid-template-columns: repeat(4, 1fr);
		min-height: 48svh;
	}

	.sws .sw {
		position: relative;
		display: grid;
		align-content: start;
		justify-content: stretch;
		overflow: hidden;
		padding: clamp(18px, 2.4vw, 32px) clamp(18px, 2.4vw, 32px) 0;
		border-radius: 0;
		background: var(--c);
		color: var(--k);
		font-size: clamp(28px, 3.4vw, 48px);
		font-weight: 250;
		line-height: 1;
		letter-spacing: -0.015em;
		text-align: left;
		scale: none;
		transition: font-weight 0.4s var(--ease);
	}

	.sws .sw:first-child {
		padding-left: var(--x);
	}

	.sws .sw[aria-pressed='true'] {
		font-weight: 800;
	}

	.sws .sw:focus-visible {
		outline-offset: -8px;
	}

	.stand {
		position: absolute;
		left: 50%;
		bottom: 0;
		height: min(30svh, 17vw);
		translate: -50% 32%;
	}

	:global(.js) .stand {
		translate: -50% 115%;
	}

	:global(.js .on) .stand {
		translate: -50% 32%;
		transition: translate 0.6s var(--spring) calc(var(--i) * 90ms);
	}

	:global(.js .on) .sw:hover .stand {
		translate: -50% 20%;
		transition-delay: 0s;
	}

	:global(.js .on) .sw[aria-pressed='true'] .stand {
		translate: -50% 0;
		transition-delay: 0s;
	}

	@media (max-width: 760px) {
		.sws {
			grid-template-columns: 1fr 1fr;
			min-height: 60svh;
		}

		.sws .sw {
			padding-left: var(--x);
		}

		.stand {
			height: min(22svh, 38vw);
		}
	}

	@media (prefers-reduced-motion: reduce) {
		.stand {
			translate: -50% 32% !important;
		}

		.sw[aria-pressed='true'] .stand {
			translate: -50% 0 !important;
		}
	}
</style>
