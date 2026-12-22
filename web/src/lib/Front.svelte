<script lang="ts">
	import type { Snippet } from 'svelte';
	import Picture, { type Scene } from './Picture.svelte';

	type Props = { title: string; detail?: string; scene: Scene; children: Snippet };
	let { title, detail, scene, children }: Props = $props();
</script>

<!-- What the site says outside of a call: at its door, and after. -->
<div class="page">
	<header>
		<a href="/">
			<svg viewBox="172 286 694 466" aria-hidden="true">
				<rect x="172" y="286" width="592" height="400" rx="70" fill="#8cc4f0" />
				<rect x="556" y="514" width="296" height="224" rx="60" fill="#dce4ec" stroke="#121820" stroke-width="44" />
			</svg>
			aerogel
		</a>
	</header>
	<main class="front">
		<div>
			<div id="said">
				<h1>{title}</h1>
				{#if detail}<p>{detail}</p>{/if}
			</div>
			{@render children()}
		</div>
		<div class="picture"><Picture {scene} /></div>
	</main>
	<footer>calls are encrypted. the key is the end of the link, and the server never gets it.</footer>
</div>

<style>
	.page {
		min-height: 100dvh;
		display: grid;
		grid-template-rows: auto 1fr auto;
	}

	header,
	footer {
		padding: 16px 24px;
		color: var(--quiet);
	}

	a {
		display: inline-flex;
		align-items: center;
		gap: 8px;
		border-radius: 5px;
		color: var(--ink);
		font-size: 15px;
		font-weight: 600;
		letter-spacing: -0.01em;
		text-decoration: none;
	}

	svg {
		width: 22px;
		height: 15px;
	}

	main {
		display: grid;
		grid-template-columns: minmax(0, 27em) minmax(0, clamp(260px, 33vw, 620px));
		justify-content: center;
		align-items: center;
		gap: clamp(32px, 6vw, 120px);
		padding: 8px 24px 24px;
		font-size: 15px;
	}

	h1 {
		font-size: clamp(27px, 15px + 1.7vw, 46px);
		font-weight: 560;
		line-height: 1.08;
		letter-spacing: -0.025em;
		text-wrap: balance;
	}

	p {
		max-width: 30em;
		margin-top: 0.9em;
		color: var(--quiet);
		text-wrap: pretty;
	}

	main :global {
		button {
			padding: 8px 14px;
		}

		button.main {
			padding-inline: 16px;
			font-weight: 500;
		}

		.acts {
			display: flex;
			flex-wrap: wrap;
			gap: 8px;
			margin-top: 28px;
		}
	}

	/* A phone held upright: the picture first, small, then the words. */
	@media (max-width: 559px) {
		main {
			grid-template-columns: minmax(0, 1fr);
			align-content: center;
			gap: 28px;
		}

		.picture {
			order: -1;
			width: min(58%, 240px);
		}
	}

	/* A phone on its side. */
	@media (max-height: 460px) {
		header,
		footer {
			padding-block: 8px;
		}

		main {
			padding-block: 0 8px;
		}

		h1 {
			font-size: 25px;
		}

		main :global(.acts) {
			margin-top: 14px;
		}
	}
</style>
