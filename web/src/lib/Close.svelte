<script lang="ts">
	import x from '@phosphor-icons/core/assets/regular/x.svg?raw';
	import Icon from '#lib/Icon.svelte';

	let { onclick }: { onclick: () => void } = $props();
</script>

<button type="button" title="close" aria-label="close" {onclick}><Icon svg={x} /></button>

<style>
	button {
		flex: none;
		aspect-ratio: 1;
		padding: 8px;
	}
</style>
