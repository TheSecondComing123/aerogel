<script lang="ts">
	import again from '@phosphor-icons/core/assets/duotone/arrows-clockwise-duotone.svg?raw';
	import chain from '@phosphor-icons/core/assets/duotone/link-duotone.svg?raw';
	import { onMount } from 'svelte';
	import Icon from '#lib/Icon.svelte';
	import Link from '#lib/Link.svelte';
	import { mine, renew } from '#lib/link.ts';
	import Paste from '#lib/Paste.svelte';
	import { recent } from '#lib/recent.ts';
	import { spaces } from '#lib/space.ts';
	import Recents from '#lib/Recents.svelte';
	import { book } from './pages.svelte.ts';

	const all = book();
	const PARTS = ['guests', 'meetings', 'drawing', 'spaces', 'size', 'privacy', 'themes'];
	let ours = $state<ReturnType<typeof mine>>();
	/** Someone who has been here has calls to get back to. Only this browser knows. */
	let back = $state(false);
	let kept = $state(false);
	let done = $state('');
	let details: HTMLDetailsElement;
	let summary: HTMLElement;

	onMount(() => {
		ours = mine();
		kept = spaces().length > 0;
		back = !!ours || kept || recent().length > 0;
		const outside = (e: PointerEvent) => {
			if (details.open && !details.contains(e.target as Node)) details.open = false;
		};
		const escape = (e: KeyboardEvent) => {
			if (details.open && e.key === 'Escape') {
				e.preventDefault();
				details.open = false;
				summary.focus({ preventScroll: true });
			}
		};
		document.addEventListener('pointerdown', outside);
		document.addEventListener('keydown', escape);
		return () => {
			document.removeEventListener('pointerdown', outside);
			document.removeEventListener('keydown', escape);
		};
	});

	async function change() {
		if (!confirm("get a new link?\n\nthe one you've shared won't lead to you anymore.")) return;
		ours = await renew();
		done = 'you have a new link.';
	}
</script>

<nav aria-label="main" class={{ night: all.night }} style:--nav-bg="var(--{all.surface})">
	<a class="name" href="#top">aerogel</a>
	{#each PARTS as part (part)}<a class="to" data-label={part} href="#{part}" aria-current={all.at === part ? 'true' : undefined}>{part}</a>{/each}
	<!-- Keep the native open state: it may already be open before hydration, and toggle is asynchronous. -->
	<details bind:this={details}>
		<summary bind:this={summary} class="quiet"><Icon svg={chain} /><span>{back ? 'your calls' : 'have a link?'}</span></summary>
		<div class="calls">
			<Paste label="paste the link someone sent you" />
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
			{#if back}<Recents />{/if}
			<a class="spaces" href="/space">{kept ? 'your spaces' : 'make a space, a call that comes back'}</a>
		</div>
	</details>
	<a class="btn" href="/new">start a call</a>
</nav>

<style>
	nav {
		position: fixed;
		inset: 0 0 auto;
		z-index: 20;
		display: flex;
		align-items: center;
		gap: clamp(16px, 1.9vw, 28px);
		height: 72px;
		padding: 0 var(--x);
		background: var(--nav-bg, var(--you));
	}

	.night {
		--btn: var(--ink);
		--on-btn: var(--dark);
		color: var(--ink);
	}

	.name {
		margin-right: auto;
		font-size: 19px;
		font-weight: 700;
		text-decoration: none;
	}

	.to {
		padding: 8px 0;
		font-size: 16px;
		font-weight: 450;
		text-decoration: none;
	}

	.to::after {
		content: attr(data-label);
		display: block;
		height: 0;
		visibility: hidden;
		font-weight: 800;
	}

	.to:hover {
		text-decoration: underline;
		text-underline-offset: 5px;
	}

	.to[aria-current] {
		font-weight: 800;
		text-decoration: underline;
		text-underline-offset: 6px;
	}

	nav > .btn {
		padding: 10px 16px;
		min-height: 44px;
		font-size: 16px;
	}

	details {
		position: relative;
	}

	summary {
		list-style: none;
		white-space: nowrap;
		cursor: pointer;
		min-height: 44px;
		min-width: 44px;
		justify-content: center;
	}

	summary::-webkit-details-marker {
		display: none;
	}

	/* The site as it is in a call, whatever the page is wearing. */
	.calls {
		position: absolute;
		right: 0;
		top: 44px;
		display: grid;
		grid-template-columns: minmax(0, 1fr);
		gap: 18px;
		width: min(400px, calc(100vw - 2 * var(--x)));
		max-height: calc(100svh - 80px);
		overflow-y: auto;
		padding: 16px;
		border-radius: var(--corner);
		background: var(--dark);
		color: var(--ink);
		font-size: 15px;
		font-weight: 400;
	}

	.night .calls {
		background: var(--tile);
	}

	.calls :global {
		form {
			margin-top: 0;
		}

		button.second {
			padding: 8px 14px;
		}

		#problem:empty {
			display: none;
		}
	}

	.spaces {
		color: var(--quiet);
	}

	.ours p {
		margin-bottom: 5px;
		color: var(--quiet);
	}

	.ours div {
		display: flex;
		gap: 8px;
	}

	.calls .ours .second:not(.go) {
		padding: 8px;
		aspect-ratio: 1;
	}

	@media (max-width: 850px) {
		nav {
			gap: 18px;
		}

		.to {
			display: none;
		}

		details {
			position: static;
		}

		.calls {
			left: var(--x);
			right: var(--x);
			top: 62px;
			width: auto;
		}
	}

	/* The smallest phones have room for the icon only. Still read out. */
	@media (max-width: 399px) {
		nav {
			gap: 8px;
		}
	}

	@media (max-width: 359px) {
		summary span {
			position: absolute;
			width: 1px;
			height: 1px;
			overflow: hidden;
			clip-path: inset(50%);
		}
	}
</style>
