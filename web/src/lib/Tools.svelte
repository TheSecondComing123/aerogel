<script lang="ts">
	import arrow from '@phosphor-icons/core/assets/duotone/arrow-up-right-duotone.svg?raw';
	import undo from '@phosphor-icons/core/assets/duotone/arrow-u-up-left-duotone.svg?raw';
	import caret from '@phosphor-icons/core/assets/bold/caret-up-bold.svg?raw';
	import laser from '@phosphor-icons/core/assets/duotone/flashlight-duotone.svg?raw';
	import marker from '@phosphor-icons/core/assets/duotone/highlighter-duotone.svg?raw';
	import pen from '@phosphor-icons/core/assets/duotone/pencil-simple-duotone.svg?raw';
	import box from '@phosphor-icons/core/assets/duotone/rectangle-duotone.svg?raw';
	import eraser from '@phosphor-icons/core/assets/duotone/eraser-duotone.svg?raw';
	import thinner from '@phosphor-icons/core/assets/duotone/minus-duotone.svg?raw';
	import thicker from '@phosphor-icons/core/assets/duotone/plus-duotone.svg?raw';
	import text from '@phosphor-icons/core/assets/duotone/text-t-duotone.svg?raw';
	import clear from '@phosphor-icons/core/assets/duotone/trash-duotone.svg?raw';
	import type { Call } from './call.svelte.ts';
	import { COLORS, SIZES } from './draw.ts';
	import Icon from './Icon.svelte';

	/** `menu` is what is open over the bar. */
	let { call, menu = $bindable() }: { call: Call; menu?: 'ink' | 'more' } = $props();

	const OTHERS = {
		marker: { name: 'highlighter', key: 'H', svg: marker },
		arrow: { name: 'arrow', key: 'A', svg: arrow },
		box: { name: 'box', key: 'R', svg: box },
		text: { name: 'text', key: 'T', svg: text },
		eraser: { name: 'eraser', key: 'E', svg: eraser }
	};
	const NAMES = ['orange', 'blue', 'green', 'pink', 'yellow', 'teal'];

	const third = $derived(OTHERS[call.pick.third]);
	const own = $derived(call.sharing && !call.sharer);
	const clearable = $derived(
		own ? call.strokes.some(({ on, look }) => look.keep && on === call.shown?.id) : call.ours.length > 0
	);
	// What closed them may be a key.
	$effect(() => () => (menu = undefined));

	function ink(change: Parameters<Call['choose']>[0]) {
		call.choose(change);
		menu = undefined;
	}

	function hold(tool: 'pen' | keyof typeof OTHERS) {
		call.use(tool);
		menu = undefined;
	}
</script>

{#snippet tool(name: string, key: string, svg: string, press: () => void, pressed?: boolean, says = name)}
	<button type="button" title={key && `${says} (${key})`} aria-label={name} aria-pressed={pressed} onclick={press}><Icon {svg} /></button>
{/snippet}

<!-- A click elsewhere only closes it, and leaves the keyboard where it was. -->
{#if menu}
	<div
		class="away"
		role="presentation"
		onmousedown={(event) => event.preventDefault()}
		onclick={() => (menu = undefined)}
	></div>
{/if}
<div class="tools" role="group" aria-label="drawing">
	<!-- Beside the others, which hold still when it comes and goes. -->
	<div class="back">
		<span class={{ gone: !call.done.length }}>{@render tool('undo', '⌘Z', undo, () => call.undo())}</span>
		<span class={{ gone: !clearable }}>{@render tool(own ? 'clear everything' : 'clear my lines', 'X', clear, () => call.clear())}</span>
	</div>
	{@render tool('pen', 'P', pen, () => hold('pen'), !call.laser && call.pick.tool === 'pen')}
	{@render tool('laser', 'L', laser, () => ((call.laser = true), (menu = undefined)), call.laser, 'laser, fades by itself')}
	<div class="with">
		{@render tool(third.name, third.key, third.svg, () => hold(call.pick.third), !call.laser && call.pick.tool === call.pick.third)}
		<button type="button" class="caret" aria-label="more tools" aria-expanded={menu === 'more'} onclick={() => (menu = menu === 'more' ? undefined : 'more')}>
			<Icon svg={caret} />
		</button>
		{#if menu === 'more'}
			<div class="opened list">
				{#each Object.entries(OTHERS) as [other, { name, key, svg }] (other)}
					<button type="button" aria-label={name} aria-pressed={call.pick.third === other} onclick={() => hold(other as keyof typeof OTHERS)}>
						<Icon {svg} /><span>{name}</span><kbd>{key}</kbd>
					</button>
				{/each}
			</div>
		{/if}
	</div>
	<div class="with">
		<button
			type="button"
			title="color and thickness"
			aria-label="color and thickness"
			aria-expanded={menu === 'ink'}
			onclick={() => (menu = menu === 'ink' ? undefined : 'ink')}
		>
			<span class="dot" style:width="{6 + call.ink.size * 1.5}px" style:background={COLORS[call.color]}></span>
		</button>
		{#if menu === 'ink'}
			<div class="opened inks">
				<div class="group">
					{#each NAMES as name, color (name)}
						<button type="button" title={name} aria-label={name} aria-pressed={call.color === color} onclick={() => ink({ color })}>
							<span class="dot" style:width="20px" style:background={COLORS[color]}></span>
						</button>
					{/each}
				</div>
				<div class="group">
					<!-- Scrolling over the picture does the same. -->
					<button type="button" title="thinner ([)" aria-label="thinner" disabled={call.ink.size <= 1} onclick={() => call.resize(-1)}><Icon svg={thinner} /></button>
					<button type="button" title="thicker (])" aria-label="thicker" disabled={call.ink.size >= SIZES} onclick={() => call.resize(1)}><Icon svg={thicker} /></button>
				</div>
			</div>
		{/if}
	</div>
	<button type="button" class="main done" onclick={() => call.putDown()}>done</button>
</div>

<style>
	.away {
		position: fixed;
		inset: 0;
		z-index: 2;
	}

	.tools {
		position: relative;
		z-index: 2;
		display: flex;
		align-items: center;
		justify-content: center;
		gap: 4px;
		/* Taller than the bar's own buttons, and the bar holds still. */
		margin-block: -3px;
	}

	.back {
		position: absolute;
		right: calc(100% + 10px);
		display: flex;
		gap: 2px;
	}

	.gone {
		visibility: hidden;
	}

	.with {
		position: relative;
		display: flex;
	}

	.opened {
		position: absolute;
		bottom: calc(100% + 10px);
		left: -4px;
		display: flex;
		padding: 3px;
		border: 1px solid rgb(from var(--ink) r g b / 0.14);
		border-radius: var(--corner-large);
		background: var(--base);
	}

	.inks {
		gap: 8px;
	}

	.list {
		flex-direction: column;
		gap: 1px;
	}

	kbd {
		color: var(--quiet);
		font: inherit;
	}

	.group {
		display: flex;
		gap: 2px;
	}

	button:not(.done) {
		width: var(--high-large);
		height: var(--high-large);
		padding: 0;
		border-radius: var(--corner);
		/* They have no word beside them. */
		--icon: 1.5em;
	}

	button.caret {
		width: 18px;
	}

	.list button:not(.done) {
		width: 170px;
		justify-content: start;
		gap: 8px;
		padding: 0 8px;

		& span {
			flex: 1;
			text-align: left;
		}
	}

	.done {
		margin-left: 8px;
	}

	button[aria-pressed='true'],
	button[aria-expanded='true'] {
		background: rgb(from var(--ink) r g b / 0.12);
	}

	.dot {
		aspect-ratio: 1;
		border-radius: 50%;
		background: var(--ink);
	}

	/* A line of their own, with what they open in the middle of it. */
	@media (max-width: 800px) {
		.tools {
			flex-basis: 100%;
			order: -1;
		}

		.back,
		.with {
			position: static;
		}

		.back {
			margin-right: auto;
		}

		.done {
			margin-left: auto;
		}

		.opened {
			left: 50%;
			translate: -50%;
		}
	}

	@media (pointer: coarse) {
		button:not(.done) {
			width: 36px;
			height: 36px;
			min-height: 0;
		}

		button.caret {
			width: 24px;
		}

		.list button:not(.done) {
			width: 200px;
			height: 44px;
		}

		kbd {
			display: none;
		}
	}
</style>
