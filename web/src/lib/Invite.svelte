<script lang="ts">
	import calendar from '@phosphor-icons/core/assets/duotone/calendar-plus-duotone.svg?raw';
	import lock from '@phosphor-icons/core/assets/duotone/lock-simple-duotone.svg?raw';
	import unlock from '@phosphor-icons/core/assets/duotone/lock-simple-open-duotone.svg?raw';
	import invite from '@phosphor-icons/core/assets/duotone/user-plus-duotone.svg?raw';
	import { save } from './calendar.ts';
	import type { Call } from './call.svelte.ts';
	import Icon from './Icon.svelte';
	import Link from './Link.svelte';

	let { call, within }: { call: Call; within: number } = $props();

	const id = $props.id();
	let button = $state<HTMLElement>();
	let menu = $state<HTMLElement>();
	let open = $state(false);
	function place(event: ToggleEvent) {
		open = event.newState === 'open';
		if (!open) return;
		const { left, top } = button!.getBoundingClientRect();
		menu!.style.setProperty('--left', `${left}px`);
		menu!.style.setProperty('--up', `${innerHeight - top + 6}px`);
	}
</script>

<button type="button" class={{ on: open || call.shut }} bind:this={button} popovertarget={id}>
	{#if call.waiting.length}<span class="count">{call.waiting.length}</span>{:else}<Icon svg={call.shut ? lock : invite} />{/if}
	<span class="longest" data-longest="locked">{call.shut ? 'locked' : 'invite'}</span>
</button>
<div {id} class="menu" style:--within="{within}px" popover bind:this={menu} onbeforetoggle={place}>
	{#if call.waiting.length}
		<div class="door">
			<h2>{call.waiting.length === 1 ? 'someone is waiting' : `${call.waiting.length} people are waiting`}</h2>
			{#each call.waiting as { id, name } (id)}
				<div class="who">
					<span>{name}</span>
					<button type="button" class="main" aria-label="let {name} in" onclick={() => call.admit(id)}>let in</button>
					<button type="button" aria-label="don't let {name} in" onclick={() => call.deny(id)}>no</button>
				</div>
			{/each}
			{#if call.waiting.length > 1}<button type="button" class="all" onclick={() => call.admit('all')}>let everyone in</button>{/if}
		</div>
	{/if}
	<h2>invite people</h2>
	<p>{call.shut ? 'the call is locked, so nobody new can join.' : call.waits ? 'people with the link wait until the host lets them in.' : 'anyone with the link can join.'}</p>
	<Link link={location.href} />
	<div class="rows">
		<button type="button" onclick={() => save(location.href)}>
			<Icon svg={calendar} />
			<span>add to calendar<small>whoever can see the event can {call.waits ? 'ask to join' : 'join'}</small></span>
		</button>
		{#if call.hosting}
			<button type="button" onclick={() => call.lock(!call.shut)}>
				<Icon svg={call.shut ? unlock : lock} />
				{call.shut ? 'let new people in' : 'lock the call'}
			</button>
			<label>
				<input type="checkbox" checked={call.waits} onchange={({ currentTarget }) => call.hold(currentTarget.checked)} />
				people wait until you let them in
			</label>
		{/if}
	</div>
</div>

<style>
	.longest {
		display: inline-grid;
		text-align: left;
	}

	.longest::after {
		content: attr(data-longest) / '';
		height: 0;
		overflow: hidden;
		font-weight: 600;
	}

	/* Over its button, and never off the screen or over the chat. */
	.menu {
		--wide: min(300px, 100vw - 16px);
		inset: auto auto var(--up) clamp(8px, var(--left), var(--within) - var(--wide) - 8px);
		width: var(--wide);
		padding: 12px 14px 6px;
		text-align: left;
	}

	h2 {
		margin: 0;
		font-size: 15px;
		font-weight: 600;
	}

	p {
		margin: 2px 0 10px;
		color: var(--quiet);
	}

	.rows {
		margin-top: 12px;
		padding-top: 6px;
		border-top: 1px solid rgb(from var(--ink) r g b / 0.14);
	}

	.count {
		width: 18px;
		border-radius: 4px;
		background: var(--ink);
		color: var(--dark);
		font-size: 12px;
		font-weight: 600;
		text-align: center;
	}

	.door {
		margin-bottom: 12px;
		padding-bottom: 10px;
		border-bottom: 1px solid rgb(from var(--ink) r g b / 0.14);
	}

	.who {
		display: flex;
		align-items: center;
		gap: 4px;
		margin-top: 6px;

		& span {
			flex: 1;
			min-width: 0;
			overflow: hidden;
			text-overflow: ellipsis;
			white-space: nowrap;
		}
	}

	.all {
		margin: 4px 0 0 -10px;
	}

	label {
		display: flex;
		align-items: center;
		gap: 9px;
		padding: 6px 1px;
	}

	input {
		width: 15px;
		height: 15px;
		margin: 0;
		accent-color: var(--accent);
	}

	.rows button {
		width: calc(100% + 16px);
		justify-content: start;
		gap: 8px;
		margin: 0 -8px;
		padding: 6px 8px;
		text-align: left;
	}

	small {
		display: block;
		font-size: inherit;
		color: var(--quiet);
	}
</style>
