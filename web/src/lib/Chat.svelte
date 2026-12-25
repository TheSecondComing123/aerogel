<script lang="ts">
	import { LONGEST, type Message } from './call.svelte.ts';
	import { color } from './color.ts';

	let {
		messages,
		draft = $bindable(),
		ready,
		say
	}: { messages: Message[]; draft: string; ready: boolean; say: (text: string) => void } = $props();

	/** What the people keep, however wide the chat is made. As in the app. */
	const PEOPLE = 360;
	const NARROWEST = 200;
	let windowWidth = $state(innerWidth);
	/** As wide as they made it. A small window shows less. */
	let wanted = $state(Number(localStorage.getItem('chat')) || 280);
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

	let list: HTMLElement;
	/** Whoever reads back stays where they are. */
	let end = true;
	let top = 0;
	function toEnd() {
		if (end) list.scrollTop = list.scrollHeight;
	}

	function scrolled() {
		// Only they scroll up. A formula makes the list longer, which leaves the end behind.
		const near = list.scrollTop + list.clientHeight > list.scrollHeight - 8;
		end = near || (end && list.scrollTop >= top);
		top = list.scrollTop;
	}

	$effect(() => {
		const last = messages.at(-1);
		if (last && !last.id) end = true;
		toEnd();
	});

	/** Whether someone else wrote the one before. */
	const first = (i: number) => !i || messages[i - 1].id !== messages[i].id;

	function follow(element: HTMLElement) {
		const watch = new ResizeObserver(toEnd);
		watch.observe(element);
		return () => watch.disconnect();
	}

	function send(event: SubmitEvent) {
		event.preventDefault();
		// Rather than lose it: it waits here until we are back.
		if (!ready) return;
		if (draft.trim()) say(draft.trim());
		draft = '';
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
	<div class="list" role="log" bind:this={list} onscroll={scrolled} {@attach follow}>
		<div {@attach follow}>
		{#each messages as message, i (message)}
			<!-- Theirs on the left under their name, said once for all they write in a row. Ours on the right. -->
			<div class={['said', { first: first(i), ours: !message.id }]}>
				{#if first(i)}<p class={['name', { hidden: !message.id }]} style:color="{color(message.tint)}">{message.name}</p>{/if}
				<p class={['text', { lost: message.lost }]}>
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
			</div>
		{/each}
		</div>
	</div>
	<form onsubmit={send}>
		<input
			bind:value={draft}
			{@attach (input) => input.focus()}
			maxlength={LONGEST}
			placeholder="message everyone"
			aria-label="message everyone"
			autocomplete="off"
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
			flex: 1;
			width: auto;
			min-height: 0;
		}

		.edge {
			display: none;
		}
	}

	/* Nor above it. */
	@media (max-width: 640px) and (max-height: 479px) {
		aside {
			position: absolute;
			inset: 0;
			z-index: 2;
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

	.said {
		display: flex;
		flex-direction: column;
		align-items: start;
		margin-top: 3px;
	}

	.said.first {
		margin-top: 14px;
	}

	.said.ours {
		align-items: end;
	}

	.name {
		margin-bottom: 4px;
		font-weight: 600;
	}

	.text {
		max-width: 100%;
		padding: 5px 10px;
		border-radius: 6px;
		background: rgb(from var(--ink) r g b / 0.08);
		font-size: 15px;
	}

	.ours .text {
		background: rgb(from var(--accent) r g b / 0.24);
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
		font-size: 15px;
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
