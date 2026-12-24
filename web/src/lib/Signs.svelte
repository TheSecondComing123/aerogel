<script lang="ts">
	import caret from '@phosphor-icons/core/assets/bold/caret-up-bold.svg?raw';
	import hand from '@phosphor-icons/core/assets/duotone/hand-duotone.svg?raw';
	import heart from '@phosphor-icons/core/assets/duotone/heart-duotone.svg?raw';
	import laugh from '@phosphor-icons/core/assets/duotone/smiley-duotone.svg?raw';
	import yes from '@phosphor-icons/core/assets/duotone/thumbs-up-duotone.svg?raw';
	import type { Call } from './call.svelte.ts';
	import Icon from './Icon.svelte';
	import { REACTS } from './sign.ts';

	let { call }: { call: Call } = $props();

	const SHOWN = { yes: [yes, 'yes'], heart: [heart, 'love it'], laugh: [laugh, 'ha'] } as const;

	const id = $props.id();
	let button = $state<HTMLElement>();
	let menu = $state<HTMLElement>();
	function place(event: ToggleEvent) {
		if (event.newState !== 'open') return;
		const { left, top } = button!.getBoundingClientRect();
		menu!.style.setProperty('--left', `${left}px`);
		menu!.style.setProperty('--up', `${innerHeight - top + 4}px`);
	}
</script>

<span class="signs">
	<button type="button" class={{ on: call.hand }} aria-pressed={!!call.hand} onclick={() => call.toggleHand()}>
		<Icon svg={hand} />
		<span class="longest" data-longest="hand">hand</span>
	</button>
	<button type="button" class="arrow" bind:this={button} popovertarget={id} aria-label="react"><Icon svg={caret} /></button>
</span>
<div {id} class="menu" popover bind:this={menu} onbeforetoggle={place}>
	{#each REACTS as react (react)}
		<button
			type="button"
			title={SHOWN[react][1]}
			aria-label={SHOWN[react][1]}
			onclick={() => {
				menu?.hidePopover();
				call.react(react);
			}}
		>
			<Icon svg={SHOWN[react][0]} />
		</button>
	{/each}
</div>

<style>
	.signs {
		display: inline-flex;
	}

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

	.arrow {
		margin-left: -5px;
		padding-inline: 5px;
		font-size: 0.85em;
	}

	/* Over its arrow, and never off the screen. */
	.menu {
		--wide: 132px;
		inset: auto auto var(--up) clamp(8px, var(--left) - var(--wide) / 2, 100vw - var(--wide) - 8px);
		width: var(--wide);
	}

	.menu:popover-open {
		display: flex;
	}

	.menu button {
		flex: 1;
		padding: 7px;
		font-size: 20px;
	}

	/* The icon says it too, and a phone has no room for more. */
	@media (max-width: 480px) {
		.longest {
			position: absolute;
			width: 1px;
			height: 1px;
			overflow: hidden;
			clip-path: inset(50%);
		}
	}
</style>
