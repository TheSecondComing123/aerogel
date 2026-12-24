<script lang="ts">
	import { prefersReducedMotion } from 'svelte/motion';
	import { fade } from 'svelte/transition';
	import type { Call } from './call.svelte.ts';
	import { color } from './color.ts';
	import { pages, split } from './words.ts';

	/** `most` is how many people's words there is room for. */
	let { call, most }: { call: Call; most: number } = $props();

	const said = $derived(
		pages(call.said, most).flatMap((page) => {
			const who = call.others.find(({ id }) => id === page.id);
			return who ? [{ ...page, who }] : [];
		})
	);
	const quick = $derived({ duration: prefersReducedMotion.current ? 0 : 250 });
</script>

<!-- Not read out by itself: whoever hears that hears the call too. -->
<div class="words" role="log" aria-live="off" aria-label="what people say">
	{#each said as { id, who, phrases } (id)}
		<p transition:fade={quick}>
			<b style:color={color(who.tint)}>{who.name}</b>
			{#each phrases as { text, unsure }}
				<span in:fade={quick}>{#each split(text) as word, i}<span class={{ unsure: unsure.includes(i) }}>{word}</span>{' '}{/each}</span>
			{/each}
		</p>
	{/each}
</div>

<style>
	.words {
		pointer-events: none;
		overflow-wrap: anywhere;
	}

	b {
		font-weight: 650;
	}

	.unsure {
		opacity: 0.55;
	}
</style>
