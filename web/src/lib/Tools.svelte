<script lang="ts">
	import arrow from '@phosphor-icons/core/assets/duotone/arrow-up-right-duotone.svg?raw';
	import undo from '@phosphor-icons/core/assets/duotone/arrow-u-up-left-duotone.svg?raw';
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
	let { call, menu = $bindable() }: { call: Call; menu?: 'ink' } = $props();

	const OTHERS = {
		marker: { name: 'highlighter', key: 'H', svg: marker },
		// Drawn small in the middle of its picture.
		arrow: { name: 'arrow', key: 'A', svg: arrow.replace('0 0 256 256', '24 24 208 208') },
		box: { name: 'box', key: 'R', svg: box },
		text: { name: 'text', key: 'T', svg: text },
		eraser: { name: 'eraser', key: 'E', svg: eraser }
	};
	const NAMES = ['orange', 'blue', 'green', 'pink', 'yellow', 'teal'];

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

{#snippet tool(name: string, key: string, svg: string, press: () => void, pressed?: boolean, says = name, off = false)}
	<button type="button" title={key && `${says} (${key})`} aria-label={name} aria-pressed={pressed} disabled={off} onclick={press}><Icon {svg} /></button>
{/snippet}

{#snippet nib()}<span class="dot" style:width="{6 + call.ink.size * 1.5}px" style:background={COLORS[call.color]}></span>{/snippet}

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
	<div class="group held">
		{@render tool('pen', 'P', pen, () => hold('pen'), !call.laser && call.pick.tool === 'pen')}
		{@render tool('laser', 'L', laser, () => ((call.laser = true), (menu = undefined)), call.laser, 'laser, fades by itself')}
		{#each Object.entries(OTHERS) as [other, { name, key, svg }] (other)}
			{@render tool(name, key, svg, () => hold(other as keyof typeof OTHERS), !call.laser && call.pick.tool === other)}
		{/each}
	</div>
	<!-- Without the room for them, the colors are behind the one we have. -->
	<button
		type="button"
		class="ink"
		title="color and thickness"
		aria-label="color and thickness"
		aria-expanded={menu === 'ink'}
		onclick={() => (menu = menu === 'ink' ? undefined : 'ink')}
	>
		{@render nib()}
	</button>
	<div class={['inks', { opened: menu === 'ink' }]}>
		<div class="group">
			{#each NAMES as name, color (name)}
				<button type="button" class="color" title={name} aria-label={name} aria-pressed={call.color === color} onclick={() => ink({ color })}>
					<span class="dot" style:width="20px" style:background={COLORS[color]}></span>
				</button>
			{/each}
		</div>
		<div class="group">
			<!-- Scrolling over the picture does the same. -->
			<button type="button" title="thinner ([)" aria-label="thinner" disabled={call.ink.size <= 1} onclick={() => call.resize(-1)}><Icon svg={thinner} /></button>
			<span class="size">{@render nib()}</span>
			<button type="button" title="thicker (])" aria-label="thicker" disabled={call.ink.size >= SIZES} onclick={() => call.resize(1)}><Icon svg={thicker} /></button>
		</div>
	</div>
	<div class="group">
		{@render tool('undo', '⌘Z', undo, () => call.undo(), undefined, 'undo', !call.done.length)}
		{@render tool(own ? 'clear everything' : 'clear my lines', 'X', clear, () => call.clear(), undefined, own ? 'clear everything' : 'clear my lines', !clearable)}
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
		flex: none;
		align-items: center;
		justify-content: center;
		gap: 4px 18px;
		padding: 4px 8px;
	}

	.group,
	.inks {
		display: flex;
		align-items: center;
	}

	.group {
		gap: 2px;
	}

	.inks {
		gap: 12px;
	}

	button:not(.done) {
		width: 44px;
		height: 44px;
		min-height: 0;
		padding: 0;
		border-radius: var(--corner);
		/* Larger than what is in the bar: they are aimed at over and over. */
		--icon: 26px;
	}

	.inks button:not(.done) {
		width: 36px;
		height: 36px;
		--icon: 22px;
	}

	.inks button.color:not(.done) {
		width: 32px;
	}

	button.ink {
		display: none;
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

	.size {
		display: flex;
		justify-content: center;
		width: 24px;
	}

	@media (max-width: 859px) {
		button.ink {
			display: flex;
		}

		.inks:not(.opened) {
			display: none;
		}

		.inks {
			position: absolute;
			bottom: calc(100% + 6px);
			padding: 3px;
			border: 1px solid rgb(from var(--ink) r g b / 0.14);
			border-radius: var(--corner-large);
			background: var(--base);
		}
	}

	/* A phone: what to draw with, and under it what is done with it. */
	@media (max-width: 600px) {
		.tools {
			flex-wrap: wrap;
			gap: 0 8px;
		}

		.held {
			flex: 1 0 100%;
			justify-content: space-between;
		}

		.ink {
			margin-right: auto;
		}

		.done {
			margin-left: auto;
		}
	}
</style>
