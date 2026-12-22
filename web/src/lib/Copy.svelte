<script lang="ts">
	import icon from '@phosphor-icons/core/assets/duotone/copy-duotone.svg?raw';
	import check from '@phosphor-icons/core/assets/regular/check.svg?raw';
	import Icon from '#lib/Icon.svelte';

	let { link, main = false }: { link: string; main?: boolean } = $props();

	/** Set while the button says the link was copied. */
	let copied = $state<ReturnType<typeof setTimeout>>();
	const name = $derived(copied ? 'copied' : 'copy link');

	async function copy() {
		await navigator.clipboard.writeText(link);
		clearTimeout(copied);
		copied = setTimeout(() => (copied = undefined), 1500);
	}
</script>

<button type="button" class={{ main }} title={name} aria-label={name} onclick={copy}><Icon svg={copied ? check : icon} /></button>

<style>
	.main {
		flex: none;
		aspect-ratio: 1;
		padding: 8px;
	}
</style>
