<script lang="ts">
	import Hat from './Hat.svelte';

	/**
	 * Someone with their camera off. Whoever started the call has the hat on, and the eyes go
	 * `x` and `y`, from -1 to 1. The app draws the same, crates/app/src/ended.rs.
	 */
	let { hat = false, x = 0, y = 0 }: { hat?: boolean; x?: number; y?: number } = $props();

	const top = $derived(hat ? 200 : 470);
</script>

<svg viewBox="180 {top} 680 {1200 - top}" style:--tall={(1200 - top) / 730} aria-hidden="true">
	<!-- They reach under each other, or a line would show between them. -->
	<path class="top" d="M180 620V590L320 470H860V480L720 620Z" />
	<path class="side" d="M700 590H720L860 470V1200H700Z" />
	<path class="front" d="M180 590H720V1200H180Z" />
	<g class="eyes" fill="#121820" style:translate="{x * 90}px {y * 45}px">
		<rect x="336" y="664" width="72" height="142" rx="36" />
		<rect x="492" y="664" width="72" height="142" rx="36" />
	</g>
	{#if hat}<Hat />{/if}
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
		fill: color-mix(in srgb, var(--color), #fff);
	}

	.side {
		fill: color(from var(--color) srgb calc(0.8 * r * r) calc(0.8 * g * g) calc(0.8 * b * b));
	}

	@media (prefers-reduced-motion: no-preference) {
		.eyes {
			transition: translate 240ms cubic-bezier(0.23, 1, 0.32, 1);
		}
	}
</style>
