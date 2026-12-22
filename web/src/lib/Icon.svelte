<script lang="ts">
	let { svg }: { svg: string } = $props();
</script>

<!-- Only ever our own files, from the icon package. -->
<span aria-hidden="true">{@html svg}</span>

<style>
	span {
		display: flex;
	}

	span :global(svg) {
		width: 1.25em;
		height: 1.25em;
	}
</style>
