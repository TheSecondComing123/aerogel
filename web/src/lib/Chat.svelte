<script lang="ts">
	import { LONGEST, type Message } from './call.svelte.ts';

	let { messages, say }: { messages: Message[]; say: (text: string) => void } = $props();

	/** What the people keep, however wide the chat is made. As in the app. */
	const PEOPLE = 360;
	const NARROWEST = 200;
	let windowWidth = $state(innerWidth);
	/** As wide as they made it. A small window shows less. */
	let wanted = $state(Number(localStorage.getItem('chat')) || 240);
	const fit = (width: number) => Math.max(Math.min(width, windowWidth - PEOPLE), NARROWEST);
	const width = $derived(fit(wanted));
	/** From the edge to the mouse, while it is held. */
	let pulled = $state<number>();

	function pull(event: PointerEvent & { currentTarget: HTMLElement }) {
		// Or the field loses the keyboard.
		event.preventDefault();
		event.currentTarget.setPointerCapture(event.pointerId);
		pulled = event.clientX - (windowWidth - width);
	}

	function resize(to: number) {
		wanted = fit(to);
		localStorage.setItem('chat', String(wanted));
	}

	function nudge(event: KeyboardEvent) {
		const by = { ArrowLeft: 20, ArrowRight: -20 }[event.key];
		if (by) resize(width + by);
	}

	let text = $state('');
	let list: HTMLElement;
	/** Whoever reads back stays where they are. */
	let end = true;
	$effect(() => {
		const last = messages.at(-1);
		if (last && (end || !last.id)) list.scrollTop = list.scrollHeight;
	});

	function send(event: SubmitEvent) {
		event.preventDefault();
		if (text.trim()) say(text.trim());
		text = '';
	}
</script>

<svelte:window bind:innerWidth={windowWidth} />

<aside style:--width="{width}px">
	<!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions: a separator that moves takes the keyboard -->
	<div
		class={['edge', { pulled: pulled !== undefined }]}
		role="separator"
		aria-orientation="vertical"
		aria-label="chat width"
		aria-valuenow={width}
		aria-valuemin={NARROWEST}
		aria-valuemax={Math.max(windowWidth - PEOPLE, NARROWEST)}
		tabindex="0"
		onpointerdown={pull}
		onpointermove={(event) => pulled !== undefined && resize(windowWidth - event.clientX + pulled)}
		onlostpointercapture={() => (pulled = undefined)}
		onkeydown={nudge}
	></div>
	<div class="list" role="log" bind:this={list} onscroll={() => (end = list.scrollTop + list.clientHeight > list.scrollHeight - 8)}>
		{#each messages as message, i (message)}
			<!-- Said once for all they write in a row. -->
			{#if !i || messages[i - 1].id !== message.id}<p class="name">{message.name}</p>{/if}
			<p class={{ lost: message.lost }}>
				{#if message.link}
					<a href={message.link} target="_blank" rel="noopener noreferrer">{message.text}</a>
				{:else if message.pieces}
					<!-- Fetched with the first formula: few calls have one. -->
					{#await import('./Formulas.svelte')}
						{message.text}
					{:then { default: Formulas }}
						<Formulas text={message.text} pieces={message.pieces} />
					{:catch}
						{message.text}
					{/await}
				{:else}
					{message.text}
				{/if}
			</p>
			{#if message.lost}<p class="lost">didn't send</p>{/if}
		{/each}
	</div>
	<form onsubmit={send}>
		<!-- svelte-ignore a11y_autofocus: they opened it to write -->
		<input
			bind:value={text}
			maxlength={LONGEST}
			placeholder="message everyone"
			aria-label="message everyone"
			autocomplete="off"
			autofocus
		/>
	</form>
</aside>

<style>
	aside {
		position: relative;
		width: var(--width);
		display: flex;
		flex-direction: column;
		background: var(--base);
	}

	.edge {
		position: absolute;
		inset: 0 auto 0 0;
		width: 6px;
		cursor: col-resize;
		touch-action: none;
	}

	.edge:hover,
	.pulled {
		background: rgb(from var(--ink) r g b / 0.12);
	}

	/* No room beside the people. */
	@media (max-width: 640px) {
		aside {
			position: absolute;
			inset: 0;
			z-index: 2;
			width: auto;
		}

		.edge {
			display: none;
		}
	}

	.list {
		flex: 1;
		min-height: 0;
		overflow-y: auto;
		padding: 0 12px;
	}

	p {
		margin: 0;
		overflow-wrap: anywhere;
	}

	.name {
		margin-top: 10px;
		color: var(--quiet);
	}

	a {
		color: var(--accent);
	}

	.lost {
		color: var(--leave);
	}

	form {
		padding: 8px;
	}

	input {
		width: 100%;
		padding: 5px 10px;
		border: 1px solid rgb(from var(--ink) r g b / 0.4);
		border-radius: 5px;
		background: none;
	}

	input::placeholder {
		color: var(--quiet);
	}

	/* Safari zooms the page into smaller inputs. */
	@media (pointer: coarse) {
		input {
			font-size: 16px;
		}
	}
</style>
