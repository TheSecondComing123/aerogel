<script lang="ts">
	import { setContext, type Snippet } from 'svelte';
	import { book, Leaf, type Surface } from './pages.svelte.ts';

	type Props = { class: string; at?: string; night?: boolean; surface?: Surface; children: Snippet };
	let { class: name, at, night, surface = 'you', children }: Props = $props();

	// svelte-ignore state_referenced_locally (a page stays what it is)
	const page = new Leaf(book(), at, night, surface);
	page.book.pages.push(page);
	setContext('page', page);
	let height = $state<number>();
</script>

<!-- The menu's links lead here. -->
<div id={at} bind:this={page.start}></div>
<!-- svelte-ignore a11y_no_static_element_interactions (whatever on it can be held has a button too) -->
<section
	class={['pg', name, { on: page.on, live: page.live }]}
	bind:this={page.el}
	bind:offsetHeight={height}
	style:--surface="var(--{surface})"
	style:--h={height && `${height}px`}
	onpointerdown={() => (page.held = true)}
>
	{@render children()}
</section>

<style>
	section {
		position: relative;
		background: var(--surface);
		min-height: 100svh;
		overflow: hidden;
		padding: max(96px, var(--x)) var(--x) var(--x);
		transition:
			background-color 0.6s,
			color 0.6s;
	}

	/* A page taller than the window sticks by its bottom edge, which needs its height. */
	@media (min-width: 761px) and (min-height: 650px) and (prefers-reduced-motion: no-preference) {
		section {
			position: sticky;
			top: min(0px, calc(100svh - var(--h, 100svh)));
			margin-bottom: 24svh;
		}

		section:last-child {
			margin-bottom: 0;
		}
	}
</style>
