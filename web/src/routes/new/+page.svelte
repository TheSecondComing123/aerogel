<script lang="ts">
	import { onMount } from 'svelte';
	import { start } from '#lib/link.ts';

	// A page of its own, so "start a call" is a link: it works before the front page's script does.
	onMount(start);
</script>
