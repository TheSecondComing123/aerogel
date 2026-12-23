<script lang="ts">
	import again from '@phosphor-icons/core/assets/duotone/arrows-clockwise-duotone.svg?raw';
	import Front from '#lib/Front.svelte';
	import Icon from '#lib/Icon.svelte';
	import Link from '#lib/Link.svelte';
	import { mine, renew } from '#lib/link.ts';
	import Paste from '#lib/Paste.svelte';
	import Recents from '#lib/Recents.svelte';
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
		<div class="ours">
			<p role="status">{done || 'your link, the same every time'}</p>
			<div>
				<Link link={`${location.origin}/r/${ours.room}#${ours.key}`} />
				<!-- A whole new page, as when a link is opened. -->
				<button class="second go" onclick={() => location.assign(`/r/${ours!.room}#${ours!.key}`)}>start</button>
				<button class="second" title="get a new link" aria-label="get a new link" onclick={change}><Icon svg={again} /></button>
			</div>
		</div>
	{/if}
	<Paste label="got a link?" />
	<Recents />
</Front>

<style>
	.ours {
		margin-top: 24px;
	}

	.ours p {
		margin-bottom: 5px;
		color: var(--quiet);
	}

	.ours div {
		display: flex;
		gap: 8px;
	}

	.ours .second:not(.go) {
		padding: 8px;
		aspect-ratio: 1;
	}
</style>
