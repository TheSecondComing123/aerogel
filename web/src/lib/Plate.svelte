<script lang="ts">
	import type { Snippet } from 'svelte';
	import { fade } from 'svelte/transition';

	/** What a button has to say for a moment, above it. */
	let { children }: { children: Snippet } = $props();
</script>

<div class="plate" out:fade={{ duration: 300 }}>{@render children()}</div>

<style>
	.plate {
		position: absolute;
		bottom: calc(100% + 6px);
		left: 0;
		z-index: 3;
		display: flex;
		gap: 6px;
		width: max-content;
		max-width: min(340px, 100vw - 16px);
		padding: 5px 10px;
		border: 1px solid rgb(from var(--ink) r g b / 0.14);
		border-radius: var(--corner-large);
		background: var(--base);
		text-align: left;
		pointer-events: none;
	}

	@media (prefers-reduced-motion: no-preference) {
		.plate {
			transition:
				opacity 160ms cubic-bezier(0.23, 1, 0.32, 1),
				translate 160ms cubic-bezier(0.23, 1, 0.32, 1);

			@starting-style {
				opacity: 0;
				translate: 0 6px;
			}
		}
	}

	/* The button may be at the edge of a phone: above the whole bar then. */
	@media (max-width: 800px) {
		.plate {
			inset-inline: 8px;
			width: fit-content;
			margin-inline: auto;
		}
	}
</style>
