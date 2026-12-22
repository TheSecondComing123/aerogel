<script lang="ts">
	import Copy from '#lib/Copy.svelte';
	import Front from '#lib/Front.svelte';
	import { mine, renew } from '#lib/link.ts';
	import Paste from '#lib/Paste.svelte';
	import Start from '#lib/Start.svelte';

	let ours = $state(mine());
	let done = $state('');

	async function change() {
		if (!confirm("get a new link?\n\nthe one you've shared won't lead to you anymore.")) return;
		ours = await renew();
		done = 'you have a new link.';
	}
</script>

<svelte:head><title>aerogel</title></svelte:head>

<Front title="the world's fastest and lightest video call platform." scene="whole">
	<div class="acts"><Start text="start a call" main /></div>
	{#if ours}
		<p class="ours">
			<span role="status">{done || 'your link stays the same.'}</span>
			<Copy link={`${location.origin}/r/${ours.room}#${ours.key}`} />
			<button onclick={change}>get a new one</button>
		</p>
	{/if}
	<Paste label="got a link?" />
</Front>

<style>
	.ours {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		margin-top: 12px;
		color: var(--quiet);
		font-size: 13px;
	}

	.ours :global(button) {
		padding: 4px 6px;
		color: var(--accent);
	}

	.ours :global(button:first-of-type) {
		margin-left: 2px;
	}
</style>
