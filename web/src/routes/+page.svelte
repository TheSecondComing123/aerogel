<script lang="ts">
	import Front from '#lib/Front.svelte';
	import Paste from '#lib/Paste.svelte';
	import Start from '#lib/Start.svelte';
</script>

<svelte:head><title>aerogel</title></svelte:head>

<Front title="a video call for whoever has the link." scene="whole">
	<div class="acts"><Start text="start a call" main /></div>
	<Paste label="got a link?" />
</Front>
