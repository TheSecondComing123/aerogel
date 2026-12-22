<script lang="ts">
	import { LONGEST, type Message } from './call.svelte.ts';

	let { messages, say }: { messages: Message[]; say: (text: string) => void } = $props();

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

<aside>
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
		width: 240px;
		display: flex;
		flex-direction: column;
		background: var(--base);
	}

	/* No room beside the people. */
	@media (max-width: 640px) {
		aside {
			position: absolute;
			inset: 0;
			z-index: 2;
			width: auto;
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
