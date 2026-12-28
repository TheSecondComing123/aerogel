<script lang="ts">
	import Copy from './Copy.svelte';

	let { link }: { link: string } = $props();
	/** Without its key: anyone who sees our screen could come in with that. */
	const shown = $derived(link.replace(/^https?:\/\/|#.*$/g, '').replace(/(\/r\/.{8}).+/, '$1…'));
</script>

<div>
	<span>{shown}</span>
	<Copy {link} main />
</div>

<style>
	div {
		display: flex;
		flex: 1;
		align-items: center;
		gap: 8px;
		min-width: 0;
		padding: 4px 4px 4px 10px;
		border: 1px solid rgb(from var(--ink) r g b / 0.4);
		border-radius: var(--corner);
	}

	span {
		flex: 1;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}

	div :global(button.main) {
		padding: 6px;
		border-radius: var(--corner);
	}
</style>
