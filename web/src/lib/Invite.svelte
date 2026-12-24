<script lang="ts">
	import calendar from '@phosphor-icons/core/assets/duotone/calendar-plus-duotone.svg?raw';
	import lock from '@phosphor-icons/core/assets/duotone/lock-simple-duotone.svg?raw';
	import caret from '@phosphor-icons/core/assets/duotone/caret-down-duotone.svg?raw';
	import share from '@phosphor-icons/core/assets/duotone/monitor-arrow-up-duotone.svg?raw';
	import unlock from '@phosphor-icons/core/assets/duotone/lock-simple-open-duotone.svg?raw';
	import invite from '@phosphor-icons/core/assets/duotone/user-plus-duotone.svg?raw';
	import { save } from './calendar.ts';
	import type { Call } from './call.svelte.ts';
	import Icon from './Icon.svelte';
	import Link from './Link.svelte';

	let { call, within }: { call: Call; within: number } = $props();

	const id = $props.id();
	const shower = $derived(call.others.find((person) => person.id === call.show)?.name);
	let button = $state<HTMLElement>();
	let menu = $state<HTMLElement>();
	function place(event: ToggleEvent) {
		call.inviting = event.newState === 'open';
		if (!call.inviting) return;
		const { left, top } = button!.getBoundingClientRect();
		menu!.style.setProperty('--left', `${left}px`);
		menu!.style.setProperty('--up', `${innerHeight - top + 6}px`);
	}
</script>

<button type="button" class={{ on: call.inviting || call.shut }} bind:this={button} popovertarget={id}>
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
			<span>add to calendar<small>whoever sees the event can {call.waits ? 'ask to join' : 'join'}</small></span>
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
			{#if call.sharer}
				<button type="button" class="leave" onclick={() => call.stopShare(call.sharer!)}><Icon svg={share} /><span class="fit">stop {call.sharer.name}'s sharing</span></button>
			{/if}
			<details>
				<summary>
					<Icon svg={share} />
					<span class="fit">{call.show === 'anyone' ? 'anyone' : shower ? `only you and ${shower}` : 'only you'} can share</span>
					<span class="caret"><Icon svg={caret} /></span>
				</summary>
				{#each [['anyone', 'anyone'], ['hosts', 'only you'], ...call.others.map(({ id, name }) => [id, `you and ${name}`])] as [who, words] (who)}
					<label>
						<input type="radio" name="{id} show" checked={who === call.show || (who === 'hosts' && call.show !== 'anyone' && !shower)} onchange={() => call.letShare(who)} />
						<span class="fit">{words}</span>
					</label>
				{/each}
			</details>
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
		max-height: calc(100dvh - var(--up) - 8px);
		overflow-y: auto;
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

	.fit {
		min-width: 0;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}

	summary {
		display: flex;
		align-items: center;
		gap: 8px;
		margin: 0 -8px;
		padding: 6px 8px;
		border-radius: 4px;
		cursor: pointer;
		list-style: none;

		&::-webkit-details-marker {
			display: none;
		}

		&:hover {
			background: rgb(from var(--ink) r g b / 0.08);
		}
	}

	.caret {
		display: flex;
	}

	details[open] .caret {
		rotate: 180deg;
	}

	details label {
		padding-left: 24px;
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
		gap: 8px;
		padding: 6px 1px;
	}

	/* A browser's own are gray before they are picked. */
	input {
		appearance: none;
		flex: none;
		display: grid;
		place-items: center;
		width: 16px;
		height: 16px;
		margin: 0;
		border: 1px solid rgb(from var(--ink) r g b / 0.5);
		border-radius: 3px;

		&[type='radio'] {
			border-radius: 50%;
		}

		&:checked {
			border-color: var(--accent);
			background: var(--accent);
		}

		&:checked::after {
			content: '';
			width: 4px;
			height: 8px;
			margin-top: -2px;
			border: solid var(--dark);
			border-width: 0 2px 2px 0;
			rotate: 45deg;
		}

		&[type='radio']:checked::after {
			width: 6px;
			height: 6px;
			margin: 0;
			border: 0;
			border-radius: 50%;
			background: var(--dark);
		}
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
