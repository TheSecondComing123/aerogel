<script lang="ts">
	import icon from '@phosphor-icons/core/assets/duotone/copy-duotone.svg?raw';
	import check from '@phosphor-icons/core/assets/regular/check.svg?raw';
	import Icon from '#lib/Icon.svelte';

	/** `word` if it says so too. */
	let { link, main = false, word = false }: { link: string; main?: boolean; word?: boolean } = $props();

	/** Set while the button says the link was copied. */
	let copied = $state<ReturnType<typeof setTimeout>>();
	const name = $derived(copied ? 'copied' : 'copy link');

	async function copy() {
		await navigator.clipboard.writeText(link);
		clearTimeout(copied);
		copied = setTimeout(() => (copied = undefined), 1500);
	}
</script>

<button type="button" class={{ main, word }} title={word ? undefined : name} aria-label={name} onclick={copy}>
	<Icon svg={copied ? check : icon} />
	{#if word}<span>{name}</span>{/if}
</button>

<style>
	.word {
		flex: none;
	}

	/* As wide as with its longer word. */
	span {
		min-width: 4.4em;
		text-align: left;
	}

	.main:not(.word) {
		flex: none;
		aspect-ratio: 1;
		padding: 8px;
	}
</style>
