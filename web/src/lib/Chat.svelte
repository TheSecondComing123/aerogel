<script lang="ts">
	import { LONGEST, type Message } from './call.svelte.ts';
	import { color } from './color.ts';
	import { tick } from 'svelte';
	import Icon from './Icon.svelte';
	import bold from '@phosphor-icons/core/assets/duotone/text-b-duotone.svg?raw';
	import italic from '@phosphor-icons/core/assets/duotone/text-italic-duotone.svg?raw';
	import code from '@phosphor-icons/core/assets/duotone/code-duotone.svg?raw';
	import bullets from '@phosphor-icons/core/assets/duotone/list-bullets-duotone.svg?raw';
	import link from '@phosphor-icons/core/assets/duotone/link-simple-duotone.svg?raw';
	import plane from '@phosphor-icons/core/assets/duotone/paper-plane-tilt-duotone.svg?raw';
	import cross from '@phosphor-icons/core/assets/duotone/x-duotone.svg?raw';
	import { chatBlocks, editMark, editList, editLink, markActive, safeChatLink, type Run, type Edit } from './chat-format.ts';

	let {
		messages,
		draft = $bindable(),
		ready,
		say,
		close
	}: {
		messages: Message[]; draft: string; ready: boolean; say: (text: string) => void; close: () => void;
	} = $props();

	/** What the people keep, however wide the chat is made. As in the app. */
	const PEOPLE = 360;
	const NARROWEST = 200;
	let windowWidth = $state(innerWidth);
	/** As wide as they made it. A small window shows less. */
	let wanted = $state(Number(localStorage.getItem('chat')) || 340);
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

	let field: HTMLTextAreaElement;
	let selection = $state({ start: 0, end: 0 });
	const canSend = $derived(ready && draft.length <= LONGEST && !!draft.trim());
	const formats = [
		{ icon: bold, title: 'bold', shortcut: 'Ctrl+B / ⌘B', mark: '**' },
		{ icon: italic, title: 'italic', shortcut: 'Ctrl+I / ⌘I', mark: '*' },
		{ icon: code, title: 'code', shortcut: '', mark: '`' }
	];

	function selected() {
		if (field) selection = { start: field.selectionStart, end: field.selectionEnd };
	}

	function stretch() {
		if (!field) return;
		field.style.height = 'auto';
		field.style.height = `${Math.min(132, field.scrollHeight)}px`;
	}

	$effect(() => {
		draft;
		stretch();
	});

	async function apply(edit: (text: string, start: number, end: number) => Edit) {
		selected();
		const next = edit(draft, selection.start, selection.end);
		if (next.text.length > LONGEST) return;
		draft = next.text;
		await tick();
		field?.focus();
		field?.setSelectionRange(next.start, next.end);
		selected();
	}

	function keys(event: KeyboardEvent) {
		if (event.isComposing || event.keyCode === 229) return;
		if (event.key === 'Enter' && !event.shiftKey) {
			event.preventDefault();
			send();
			return;
		}
		if ((!event.metaKey && !event.ctrlKey) || event.altKey) return;
		const key = event.key.toLowerCase();
		const mark = key === 'b' ? '**' : key === 'i' ? '*' : undefined;
		if (!mark && key !== 'k') return;
		event.preventDefault();
		void (mark ? apply((text, start, end) => editMark(text, start, end, mark)) : apply(editLink));
	}

	function send(event?: SubmitEvent) {
		event?.preventDefault();
		if (!canSend) return;
		say(draft.trim());
		draft = '';
		selection = { start: 0, end: 0 };
	}

</script>

<svelte:window bind:innerWidth={windowWidth} />

<aside style:--width="{width}px">
	<header>
		<strong>chat</strong><span>everyone</span>
		<button type="button" title="close chat" aria-label="close chat" onclick={close}><Icon svg={cross} /></button>
	</header>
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
				<div class={['text', { lost: message.lost }]}>
					{#if message.link && safeChatLink(message.link)}
						<a href={safeChatLink(message.link)} target="_blank" rel="noopener noreferrer">{message.text}</a>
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
						{#each chatBlocks(message.text) as block}
							{#if block.kind === 'list'}
								<ul>{#each block.items as item}<li>{@render formatted(item)}</li>{/each}</ul>
							{:else}<div>{@render formatted(block.runs)}</div>{/if}
						{/each}
					{/if}
				</div>
				{#if message.lost}<p class="lost">didn't send</p>{/if}
			</div>
		{/each}
		</div>
	</div>
	<form onsubmit={send}>
		<div class="composer">
			<textarea
				bind:this={field}
				bind:value={draft}
				{@attach (input) => input.focus()}
				maxlength={LONGEST}
				rows="2"
				placeholder="message everyone"
				aria-label="message everyone"
				onkeydown={keys}
				onselect={selected}
				onkeyup={selected}
				oninput={() => { selected(); stretch(); }}
			></textarea>
			<div class="toolbar">
				{#each formats as format}
					<button type="button" class={{ on: markActive(draft, selection.start, selection.end, format.mark) }} aria-pressed={markActive(draft, selection.start, selection.end, format.mark)} title={format.shortcut ? `${format.title} (${format.shortcut})` : format.title} aria-label={format.title} onclick={() => apply((text, start, end) => editMark(text, start, end, format.mark))}><Icon svg={format.icon} /></button>
				{/each}
				<button type="button" title="bullet list" aria-label="bullet list" onclick={() => apply(editList)}><Icon svg={bullets} /></button>
				<button type="button" title="link (Ctrl+K / ⌘K)" aria-label="link" onclick={() => apply(editLink)}><Icon svg={link} /></button>
				<button type="submit" class="main send" disabled={!canSend}><Icon svg={plane} />send</button>
			</div>
		</div>
		<small class="hint">Enter sends · Shift-Enter adds a line</small>
	</form>
</aside>

{#snippet formatted(runs: Run[])}
	{#each runs as run}
		{#if run.kind === 'bold'}<strong>{run.text}</strong>
		{:else if run.kind === 'italic'}<em>{run.text}</em>
		{:else if run.kind === 'code'}<code>{run.text}</code>
		{:else if run.kind === 'link'}<a href={run.href} target="_blank" rel="noopener noreferrer">{run.text}</a>
		{:else}{run.text}{/if}
	{/each}
{/snippet}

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
		white-space: pre-wrap;
		overflow-wrap: anywhere;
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

	header {
		margin: 4px 12px 0;
		padding: 0 0 4px;
		display: flex;
		align-items: center;
		gap: 12px;
		border-bottom: 1px solid rgb(from var(--ink) r g b / 0.25);
	}
	header strong { font-size: 17px; }
	header span { color: var(--quiet); font-size: 13px; }
	header button { margin-left: auto; padding: 5px; min-height: 30px; }
	ul { margin: 2px 0; padding-left: 20px; }
	code { padding: 1px 4px; border-radius: 3px; background: rgb(from var(--dark) r g b / 0.55); color: var(--accent); font-size: 0.9em; }
	form { padding: 8px; display: flex; flex-direction: column; gap: 5px; }
	.composer { border: 1px solid rgb(from var(--ink) r g b / 0.35); border-radius: 7px; background: rgb(from var(--dark) r g b / 0.17); min-width: 0; }
	.composer:focus-within { border-color: var(--accent); }
	textarea {
		display: block;
		width: 100%;
		min-height: 42px;
		max-height: 132px;
		padding: 9px 10px 6px;
		border: 0;
		resize: none;
		background: none;
		color: var(--ink);
		font: inherit;
		font-size: 15px;
		line-height: 1.3;
		outline: none;
	}
	textarea::placeholder { color: var(--quiet); }
	.toolbar { border-top: 1px solid rgb(from var(--ink) r g b / 0.2); display: flex; align-items: center; flex-wrap: wrap; gap: 4px; padding: 5px; }
	.toolbar button { min-width: 28px; min-height: 30px; padding: 4px; font-size: 14px; justify-content: center; }
	.toolbar button:not(.send) { background: rgb(from var(--ink) r g b / 0.09); }
	.toolbar button.on { background: var(--accent); color: var(--dark); }
	.toolbar .send { margin-left: auto; gap: 5px; padding: 4px 8px; background: var(--accent); }
	.hint { color: var(--quiet); font-size: 11px; }
	@media (pointer: coarse), (max-width: 640px) {
		textarea { font-size: 16px; }
		header button, .toolbar button { min-width: 44px; min-height: 44px; }
		.hint { display: none; }
	}

</style>
