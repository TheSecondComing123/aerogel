<script lang="ts">
	import { page } from '$app/state';
	import Front from '#lib/Front.svelte';
	import Start from '#lib/Start.svelte';
</script>

<svelte:head><title>aerogel</title></svelte:head>

{#if page.status === 404}
	<Front title="nothing here" detail="that isn't a call link. ask for it again, or start a call of your own." scene="empty">
		<div class="acts"><Start text="start a call" main /></div>
	</Front>
{:else}
	<Front title="something broke" detail="it's on our side. try again in a moment." scene="empty">
		<div class="acts"><button class="main" onclick={() => location.reload()}>try again</button></div>
	</Front>
{/if}
