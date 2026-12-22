<script lang="ts">
	import katex from 'katex';
	import 'katex/contrib/mhchem';
	import 'katex/dist/katex.min.css';
	import type { Piece } from './math.ts';

	let { text, pieces }: { text: string; pieces: Piece[] } = $props();

	/** None if there is one we can't read: then the message is shown as written. */
	const html = $derived.by(() => {
		try {
			return pieces.map((piece) =>
				'math' in piece
					? katex.renderToString(piece.math, { displayMode: piece.display, maxSize: 20, strict: false })
					: undefined
			);
		} catch {
			return;
		}
	});
</script>

{#if html}
	{#each pieces as piece, i (i)}
		{#if 'math' in piece}
			<!-- KaTeX escapes what it is given, and by default it makes no links or images. -->
			<!-- eslint-disable-next-line svelte/no-at-html-tags -->
			<span class={{ display: piece.display }}>{@html html[i]}</span>
		{:else}{piece.text.replaceAll('\\$', '$')}{/if}
	{/each}
{:else}{text}{/if}

<style>
	.display {
		display: block;
		overflow: auto hidden;
	}

	/* The line above and below is enough. */
	.display :global(.katex-display) {
		margin: 4px 0;
	}
</style>
