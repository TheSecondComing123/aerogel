<script lang="ts">
	import { slide } from 'svelte/transition';
	import Block from './Block.svelte';
	import type { Call } from './call.svelte.ts';
	import { color } from './color.ts';
	import { names } from './recent.ts';
	import { clock, extras, list } from './rec.ts';

	/** Someone's Mac records the call, or wants to. `ask` is the question over the bar, else the line at the top. */
	let { call, ask = false }: { call: Call; ask?: boolean } = $props();

	const id = $props.id();
	const rec = $derived(call.rec);
	const by = $derived(call.others.find((person) => person.id === rec?.by)?.name ?? 'someone');
	const people = $derived([...call.others.map(({ id, name, tint }) => ({ id, name, tint })), { id: call.us, name: 'you', tint: 0 }]);
	const waiting = $derived(people.filter(({ id }) => !rec?.yes.includes(id)));
	const kept = $derived(list(extras(rec?.keep ?? '')));
	const all = $derived(`${list(['the picture', 'the sound', ...extras(rec?.keep ?? '')])} would be saved on ${by}'s mac.`);

	let now = $state(Date.now());
	$effect(() => {
		if (ask || rec?.at !== 'on') return;
		now = Date.now();
		const tick = setInterval(() => (now = Date.now()), 1000);
		return () => clearInterval(tick);
	});

	let button = $state<HTMLElement>();
	let menu = $state<HTMLElement>();
	function place(event: ToggleEvent) {
		if (event.newState !== 'open') return;
		const { left, bottom } = button!.getBoundingClientRect();
		menu!.style.setProperty('--left', `${left}px`);
		menu!.style.setProperty('--down', `${bottom + 6}px`);
	}
	const still = matchMedia('(prefers-reduced-motion: reduce)').matches;
</script>

{#if ask}
	<!-- Always here, so screen readers notice when it starts to say something. -->
	<div role="status">
		{#if rec && call.asked}
			<div class="ask" transition:slide={{ duration: still ? 0 : 200 }}>
				<div class="words">
					<h2>{by} {rec.at === 'asking' ? 'wants to record' : 'is recording'} this call</h2>
					<p>
						{#if rec.at === 'asking'}{all} if you say no, the call goes on as it is.
						{:else}it's paused until you say yes. {all} if you say no, only the recording ends.{/if}
					</p>
				</div>
				<div class="tally">
					<div>
						{#each people.slice(0, 6) as { id, tint } (id)}
							<span class={['block', { yet: !rec.yes.includes(id) }]} style:--color={color(tint)}><Block cube /></span>
						{/each}
					</div>
					<p>{people.length - waiting.length} of {people.length} said yes</p>
				</div>
				<div class="acts">
					<button type="button" class="main" onclick={() => call.agree(true)}>yes, that's fine</button>
					<button type="button" class="second" onclick={() => call.agree(false)}>no</button>
				</div>
			</div>
		{/if}
	</div>
{:else if rec && !call.asked}
	<div class="recorded">
		<button type="button" bind:this={button} popovertarget={id} title="who said yes">
			<span class={['dot', { on: rec.at === 'on' }]}></span>
			{#if rec.at === 'on'}<span class="time">{clock(rec.ms + Math.max(0, now - call.recSince))}</span>{/if}
			<span class="what">{rec.at === 'on' ? `${by} is recording` : rec.at === 'asking' ? `${by} is asking to record` : 'recording is paused'}</span>
		</button>
		<div {id} class="menu panel" popover bind:this={menu} onbeforetoggle={place}>
			<h2>{rec.at === 'on' ? `${by} is recording` : rec.at === 'asking' ? `${by} is asking to record` : 'recording is paused'}</h2>
			<p>
				{#if rec.at === 'on'}it's saved on {by}'s mac, {kept ? `with ${kept}` : 'and nowhere else'}.
				{:else if !waiting.length}nothing is saved right now.
				{:else}nothing is saved until {waiting.length === 1 && waiting[0].id !== call.us ? `${waiting[0].name} has` : 'everyone has'} said yes.{/if}
			</p>
			<ul>
				{#each people.toReversed() as { id, name, tint } (id)}
					<li>
						<span class="block" style:--color={color(tint)}><Block cube /></span>
						<span class="name">{name}</span>
						<span class="quiet">{rec.yes.includes(id) ? 'said yes' : 'not yet'}</span>
					</li>
				{/each}
			</ul>
			{#if rec.yes.includes(call.us)}
				<button type="button" class="second" onclick={() => call.agree(false)}>take back my yes</button>
				<p>
					{#if rec.at === 'asking'}then it isn't recorded. the call goes on.
					{:else}recording stops for everyone. the call doesn't. {by} keeps what's saved so far.{/if}
				</p>
			{/if}
		</div>
	</div>
{/if}

<style>
	.ask {
		display: flex;
		align-items: center;
		gap: 12px 24px;
		padding: 12px 20px;
		border-block: 1px solid rgb(from var(--ink) r g b / 0.14);
	}

	.words {
		flex: 1;
		min-width: 0;
	}

	.ask h2 {
		margin: 0;
		font-size: var(--lead);
		font-weight: 300;
		overflow-wrap: anywhere;
	}

	.ask p,
	.quiet {
		color: var(--quiet);
	}

	.ask p {
		margin-top: 2px;
	}

	.tally {
		text-align: center;

		& div {
			display: flex;
			justify-content: center;
			gap: 4px;
		}
	}

	.block {
		flex: none;
		width: 20px;

		& :global(svg) {
			width: 100%;
			height: auto;
		}

		&.yet {
			opacity: 0.3;
		}
	}

	.acts {
		display: flex;
		gap: 8px;
	}

	.acts button {
		padding: 9px 14px;
		white-space: nowrap;
	}

	.recorded {
		display: flex;
		min-height: 32px;
		align-items: center;
		padding: 0 6px;
	}

	.recorded > button {
		font-weight: 600;
	}

	.what {
		min-width: 0;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
		font-weight: 400;
	}

	/* Holds still while the numbers change. */
	.time {
		min-width: 2.6em;
		text-align: left;
		font-variant-numeric: tabular-nums;
	}

	.dot {
		flex: none;
		width: 9px;
		height: 9px;
		border: 2px solid #ff5a4c;
		border-radius: 50%;

		&.on {
			background: #ff5a4c;
		}
	}

	.panel {
		inset: var(--down) auto auto clamp(8px, var(--left), 100vw - var(--wide) - 8px);
		max-height: calc(100dvh - var(--down) - 8px);
		padding-bottom: 12px;

		& p:last-child {
			margin: 8px 0 0;
		}

		& > button {
			width: 100%;
			margin-top: 10px;
		}
	}

	ul {
		margin: 0;
		padding: 7px 0 0;
		border-top: 1px solid rgb(from var(--ink) r g b / 0.14);
		list-style: none;
	}

	li {
		display: flex;
		align-items: center;
		gap: 8px;
		padding: 3px 0;
	}

	.name {
		flex: 1;
		min-width: 0;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}

	@media (max-width: 840px) {
		.tally {
			display: none;
		}
	}

	@media (max-width: 560px) {
		.ask {
			flex-direction: column;
			align-items: stretch;
			padding: 14px 16px;
		}

		.acts button {
			flex: 1;
		}
	}
</style>
