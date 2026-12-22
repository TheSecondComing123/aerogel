<script lang="ts">
	import Front from '#lib/Front.svelte';
	import { mine, renew } from '#lib/link.ts';
	import Paste from '#lib/Paste.svelte';
	import Start from '#lib/Start.svelte';

	let ours = $state(mine());
	let done = $state('');

	async function copy() {
		await navigator.clipboard.writeText(`${location.origin}/r/${ours!.room}#${ours!.key}`);
		done = 'copied.';
	}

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
			<button onclick={copy}>copy it</button>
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

	.ours button {
		padding: 4px 6px;
		color: var(--accent);
	}

	.ours button:first-of-type {
		margin-left: 2px;
	}
</style>
