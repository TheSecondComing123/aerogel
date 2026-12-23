<script lang="ts">
	import type { Snippet } from 'svelte';
	import Hat from './Hat.svelte';

	/**
	 * Someone with their camera off. Whoever started the call has the hat on, and the eyes go
	 * `x` and `y`, from -1 to 1. The app draws the same, crates/app/src/ended.rs.
	 */
	type Props = {
		hat?: boolean;
		x?: number;
		y?: number;
		eyes?: boolean;
		/** Leaves room above for a hat, as one with a hat does. */
		room?: boolean;
		/** As deep as it is wide, to stack. */
		cube?: boolean;
		/** Goes on far below what is seen, so nothing shows under one that jumps. */
		deep?: boolean;
		/** Drawn on its face. */
		children?: Snippet;
	};
	let { hat = false, x = 0, y = 0, eyes = true, room, cube = false, deep = false, children }: Props = $props();

	const top = $derived((room ?? hat) ? 200 : 470);
	const tall = $derived(cube ? 660 : 1200 - top);
	const end = $derived(cube ? 1130 : deep ? 4000 : 1200);
</script>

<svg viewBox="180 {top} 680 {tall}" style:--tall={tall / 730} aria-hidden="true">
	<!-- They reach under each other, or a line would show between them. -->
	<path class="top" d="M180 620V590L320 470H860V480L720 620Z" />
	<path class="side" d="M700 590H720L860 470V{end}H700Z" />
	<path class="front" d="M180 590H720V{end}H180Z" />
	{#if eyes}
		<g class="eyes" fill="#121820" style:translate="{x * 90}px {y * 45}px">
			<rect x="336" y="664" width="72" height="142" rx="36" />
			<rect x="492" y="664" width="72" height="142" rx="36" />
		</g>
	{/if}
	{@render children?.()}
	{#if hat}
		<g class="hat">
			<!-- Keeps the pointer on the hat while it is tipped. -->
			<rect x="290" y="200" width="450" height="400" fill="none" pointer-events="all" />
			<Hat />
		</g>
	{/if}
</svg>

<style>
	svg {
		flex: none;
		display: block;
		height: calc(var(--tall) * min(42cqh, 50cqw));
	}

	.front {
		fill: var(--color);
	}

	.top {
		fill: var(--top, color-mix(in srgb, var(--color), #fff));
	}

	.side {
		fill: var(--side, color(from var(--color) srgb calc(0.8 * r * r) calc(0.8 * g * g) calc(0.8 * b * b)));
	}

	.eyes rect {
		transform-box: fill-box;
		transform-origin: center;
	}

	/* A blink, set from outside for a moment. */
	.eyes:global(.blink) rect {
		transform: scaleY(0.1);
	}

	@media (prefers-reduced-motion: no-preference) {
		.eyes {
			transition: translate 240ms cubic-bezier(0.23, 1, 0.32, 1);
		}
	}
</style>
