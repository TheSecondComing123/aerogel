<script lang="ts">
	import chain from '@phosphor-icons/core/assets/duotone/link-duotone.svg?raw';
	import { tick } from 'svelte';
	import Icon from '#lib/Icon.svelte';
	import { book } from './pages.svelte.ts';
	import Person from './Person.svelte';

	const all = book();
	const COLORS = ['you', 'priya', 'ben', 'ana'];
	/** Whoever the link was sent to. */
	let more = $state<{ id: number; s: number }[]>([]);
	let sent = $state(0);
	let cast: HTMLElement;

	/** Every time it is sent, one more block. */
	async function send() {
		more.push({ id: sent++, s: +(0.5 + Math.random() * (all.tall ? 0.15 : 0.4)).toFixed(2) });
		if (more.length > 6) more.shift();
		await tick();
		// The first to come make room for the last.
		while (cast.scrollWidth > cast.clientWidth && more.length > 1) {
			more.shift();
			await tick();
		}
	}
</script>

<h2>they tap a link. they're in.</h2>
<p class="big">ana starts a call and sends the link. ben and priya tap it, and the call opens right in their browser. no account, nothing to install. their cameras are off, so they show up as blocks.</p>
<div class="copy"><Icon svg={chain} /><span>your call</span><button onclick={send}>send a demo link</button></div>
<div class={['cast', { more: more.length > 0 }]} bind:this={cast}>
	<span class="hidden" role="status">{sent ? `${sent} demo ${sent === 1 ? 'link' : 'links'} sent` : ''}</span>
	<Person who="ana" hat follow say="call?" pop s={0.95} />
	<Person who="ben" follow say="i'm in." pop wait s={0.66} />
	<Person who="priya" follow say="me too." pop wait s={0.8} />
	{#each more as { id, s } (id)}<Person who={COLORS[id % 4]} follow fresh {s} />{/each}
</div>

<style>

	.copy {
		display: flex;
		align-items: center;
		gap: 12px;
		width: min(100%, 520px);
		margin-top: 28px;
		padding: 6px 6px 6px 18px;
		border-radius: 5px;
		background: var(--ink);
		font-size: clamp(17px, 1.4vw, 20px);
		font-weight: 550;
	}

	.copy span {
		flex: 1;
	}

	.copy button {
		padding: 12px 18px;
		color: var(--ink);
		font-size: 17px;
		font-weight: 650;
	}

	.copy button,
	.copy button:is(:hover, :active) {
		background: var(--dark);
	}

	.cast {
		--u: min(38svh, 28vw);
		justify-content: flex-start;
	}

	@media (max-width: 760px) {
		.cast {
			--u: 36vw;
			gap: 0;
		}

		.cast.more {
			--u: 27vw;
		}

		.cast > :global(.who + .who) {
			margin-left: -4vw;
		}
	}

	@media (max-width: 359px) {
		.copy {
			gap: 8px;
			padding-left: 12px;
		}

		.copy button {
			padding: 12px 10px;
			font-size: 15px;
		}
	}
</style>
