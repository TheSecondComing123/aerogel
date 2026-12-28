<script lang="ts">
	import type { Snippet } from 'svelte';
	import Block from '#lib/Block.svelte';
	import { book, leaf } from './pages.svelte.ts';

	type Props = {
		/** Whose color it has, and whose name is on what it says. */
		who: string;
		hat?: boolean;
		say?: string;
		/** Where it keeps looking. Otherwise at whoever talks. */
		look?: [number, number];
		/** Looks at the pointer. */
		follow?: boolean;
		/** Comes up with its page, `i` after the first. */
		pop?: boolean;
		i?: number;
		/** Comes up only to say its line. */
		wait?: boolean;
		/** Came in just now. */
		fresh?: boolean;
		/** How big, of its row. */
		s?: number;
		/** On a phone, what it says hangs to the left of it. */
		right?: boolean;
		eyes?: boolean;
		children?: Snippet;
	};
	let { who, hat, say, look, follow, pop, i, wait, fresh, s, right, eyes, children }: Props = $props();

	const all = book();
	const page = leaf();
	// svelte-ignore state_referenced_locally (its line is in the script, and stays)
	const line = say ? page.lines++ : -1;
	const said = $derived(page.heard > line);
	const talking = $derived(!!say && page.live && page.now === line);
	let el: HTMLElement;
	/** Where it was made to look. */
	let turned = $state.raw([0, 0]);
	const at = $derived(look ?? turned);

	$effect(() => {
		if (talking) page.speaker = el;
	});
	$effect(() => {
		const to = page.speaker;
		if (!to || to === el || look || eyes === false) return;
		const a = to.getBoundingClientRect();
		const b = el.getBoundingClientRect();
		const [x, y] = [a.x + a.width / 2 - b.x - b.width / 2, a.y - b.y];
		const far = Math.hypot(x, y) || 1;
		turned = [x / far, y / far];
	});
	$effect(() => {
		if (!follow || !page.live || talking || all.calm || !all.aim) return;
		const box = el.querySelector('svg')!.getBoundingClientRect();
		const k = box.width / 680;
		const [x, y] = [all.aim[0] - box.x - 270 * k, all.aim[1] - box.y - 265 * k];
		const far = Math.max(260, Math.hypot(x, y));
		turned = [x / far, y / far];
	});
</script>

<span
	class={['who', { pop, fresh, right, wait: wait && !said, talking }]}
	bind:this={el}
	style:--color="var(--{who})"
	style:--s={s}
	style:--i={i}
>
	<Block {hat} {eyes} deep x={at[0]} y={at[1]} {children} />
	{#if say}<span class={['bub', { in: said }]}><b>{who}</b>{say}</span>{/if}
</span>

<style>
	.who {
		position: relative;
		display: block;
		flex: none;
		height: calc(var(--u, 100%) * var(--s, 1));
	}

	.who :global(svg) {
		height: 100%;
		overflow: visible;
		transform-origin: 50% 100%;
		transition: transform 0.45s var(--spring);
	}

	.talking :global(svg) {
		animation: yap 0.32s ease-in-out infinite alternate;
	}

	@keyframes yap {
		to {
			transform: scale(0.985, 1.035);
		}
	}

	.who :global(.hat g) {
		transform-origin: 515px 540px;
		transition: transform 0.5s var(--spring);
	}

	.who :global(.hat:hover g),
	.talking :global(.hat g) {
		transform: translateY(-16px) rotate(10deg);
	}

	:global(.js) .pop {
		translate: 0 115%;
	}

	:global(.js .on) .pop:not(.wait) {
		translate: 0 0;
		transition: translate 0.7s var(--spring) calc(var(--i, 0) * 90ms + 150ms);
	}

	.fresh {
		animation: up 0.7s var(--spring) both;
	}

	@keyframes up {
		from {
			translate: 0 115%;
		}
	}

	.bub {
		position: absolute;
		bottom: calc(100% + 16px);
		left: 0;
		width: max-content;
		max-width: var(--bub, max(100%, 150px));
		padding: 11px 15px 12px;
		border-radius: var(--corner);
		background: var(--ink);
		color: var(--dark);
		font-size: clamp(16px, 1.35vw, 19px);
		font-weight: 450;
		line-height: 1.28;
		text-align: left;
		transition:
			opacity 0.25s,
			translate 0.35s var(--ease);
	}

	:global(.js) .bub:not(.in) {
		opacity: 0;
		translate: 0 8px;
	}

	.bub b {
		display: block;
		font-size: 15px;
		font-weight: 450;
		transition: font-weight 0.3s var(--ease);
	}

	.talking .bub b {
		font-weight: 800;
	}

	.bub::after {
		content: '';
		position: absolute;
		left: 22px;
		top: calc(100% - 1px);
		width: 18px;
		height: 11px;
		background: inherit;
		clip-path: polygon(0 0, 100% 0, 0 100%);
	}

	@media (max-width: 760px) {
		.bub {
			max-width: var(--bub, 190px);
		}

		.right .bub {
			left: auto;
			right: 0;
		}

		.right .bub::after {
			left: auto;
			right: 36px;
		}
	}

	@media (prefers-reduced-motion: reduce) {
		.pop,
		.bub {
			opacity: 1 !important;
			translate: 0 0 !important;
		}

		.who :global(.hat g) {
			transform: none !important;
		}
	}
</style>
