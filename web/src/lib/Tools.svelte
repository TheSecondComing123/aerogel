<script lang="ts">
	import arrow from '@phosphor-icons/core/assets/duotone/arrow-up-right-duotone.svg?raw';
	import undo from '@phosphor-icons/core/assets/duotone/arrow-u-up-left-duotone.svg?raw';
	import marker from '@phosphor-icons/core/assets/duotone/highlighter-duotone.svg?raw';
	import pen from '@phosphor-icons/core/assets/duotone/pencil-simple-duotone.svg?raw';
	import pin from '@phosphor-icons/core/assets/duotone/push-pin-duotone.svg?raw';
	import box from '@phosphor-icons/core/assets/duotone/rectangle-duotone.svg?raw';
	import clear from '@phosphor-icons/core/assets/duotone/trash-duotone.svg?raw';
	import type { Call } from './call.svelte.ts';
	import { COLORS, TOOLS } from './draw.ts';
	import Icon from './Icon.svelte';

	let { call }: { call: Call } = $props();

	const ICONS = { pen, marker, arrow, box };
	const WORDS = { pen: 'pen', marker: 'highlighter', arrow: 'arrow', box: 'box' };
	const NAMES = ['orange', 'blue', 'green', 'pink', 'yellow', 'teal'];

	/** The colors are open. */
	let inking = $state(false);

	const own = $derived(call.sharing && !call.sharer);
	const clearable = $derived(
		own ? call.strokes.some(({ on, look }) => look.keep && on === call.shown?.id) : call.ours.length > 0
	);

	function ink(change: Parameters<Call['choose']>[0]) {
		call.choose(change);
		inking = false;
	}
</script>

<svelte:window onkeydown={(event) => event.key === 'Escape' && (inking = false)} />

{#snippet tool(name: string, svg: string, press: () => void, pressed?: boolean, disabled = false)}
	<button type="button" title={name} aria-label={name} aria-pressed={pressed} {disabled} onclick={press}><Icon {svg} /></button>
{/snippet}

<!-- A click elsewhere only closes the colors, and leaves the keyboard where it was. -->
{#if inking}
	<div
		class="away"
		role="presentation"
		onmousedown={(event) => event.preventDefault()}
		onclick={() => (inking = false)}
	></div>
{/if}
<div class={['tools', { aside: call.drawing }]} role="group" aria-label="drawing">
	<div class="group">
		{#each TOOLS as name (name)}
			{@render tool(WORDS[name], ICONS[name], () => call.choose({ tool: name }), call.pick.tool === name)}
		{/each}
	</div>
	<div class="ink">
		<button
			type="button"
			title="color and thickness"
			aria-label="color and thickness"
			aria-expanded={inking}
			onclick={() => (inking = !inking)}
		>
			<span class="dot" style:width="{call.pick.thick ? 14 : 8}px" style:background={COLORS[call.color]}></span>
		</button>
		{#if inking}
			<div class="inks">
				<div class="group">
					{#each NAMES as name, color (name)}
						<button type="button" title={name} aria-label={name} aria-pressed={call.color === color} onclick={() => ink({ color })}>
							<span class="dot" style:width="16px" style:background={COLORS[color]}></span>
						</button>
					{/each}
				</div>
				<div class="group">
					{#each [{ name: 'thin', thick: false }, { name: 'thick', thick: true }] as { name, thick } (name)}
						<button type="button" title={name} aria-label={name} aria-pressed={call.pick.thick === thick} onclick={() => ink({ thick })}>
							<span class="dot" style:width="{thick ? 12 : 6}px"></span>
						</button>
					{/each}
				</div>
			</div>
		{/if}
	</div>
	<div class="group">
		<span class={["group", { keep: call.keep }]}>
			{@render tool('keep lines', pin, () => (call.keep = !call.keep), call.keep)}
		</span>
		{@render tool('undo', undo, () => call.undo(), undefined, !call.ours.length)}
		{@render tool(own ? 'clear everything' : 'clear my lines', clear, () => call.clear(), undefined, !clearable)}
	</div>
</div>

<style>
	.away {
		position: fixed;
		inset: 0;
		z-index: 2;
	}

	.tools,
	.inks {
		position: absolute;
		display: flex;
		gap: 4px 8px;
		padding: 3px;
		border: 1px solid rgb(from var(--ink) r g b / 0.14);
		border-radius: 6px;
		background: var(--base);
	}

	.tools {
		z-index: 2;
		bottom: 8px;
		left: 50%;
		width: max-content;
		max-width: calc(100% - 16px);
		flex-wrap: wrap;
		justify-content: center;
		translate: -50%;
		transition: opacity 0.12s ease;
	}

	/* Makes way for a line. */
	.aside {
		opacity: 0;
		pointer-events: none;
	}

	.ink {
		position: relative;
	}

	.inks {
		bottom: calc(100% + 10px);
		left: 50%;
		translate: -50%;
	}

	.group {
		display: flex;
		gap: 2px;
	}

	button {
		width: 28px;
		height: 28px;
		padding: 0;
		border-radius: 4px;
	}

	button[aria-pressed='true'],
	button[aria-expanded='true'] {
		background: rgb(from var(--ink) r g b / 0.12);
	}

	.keep {
		color: var(--accent);
	}

	.dot {
		aspect-ratio: 1;
		border-radius: 50%;
		background: var(--ink);
	}

	@media (pointer: coarse) {
		button {
			width: 36px;
			height: 36px;
			min-height: 0;
		}
	}
</style>
