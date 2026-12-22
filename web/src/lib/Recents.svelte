<script lang="ts">
	import Close from './Close.svelte';
	import { ago, forget, names, recent } from './recent.ts';

	/** More would push the rest off a small screen. */
	const SHOWN = 3;
	let calls = $state.raw(recent());
</script>

{#if calls.length}
	<section>
		<h2>calls you were in</h2>
		<ul>
			{#each calls.slice(0, SHOWN) as { room, key, who, when } (room)}
				<li>
					<!-- A whole new page, as when a link is opened. -->
					<a href="/r/{room}#{key}" data-sveltekit-reload><span>{names(who)}</span> <time>{ago(Date.now() - when)}</time></a>
					<Close word="forget" onclick={() => (calls = forget(room))} />
				</li>
			{/each}
		</ul>
	</section>
{/if}

<style>
	h2 {
		color: var(--quiet);
		font-size: inherit;
		font-weight: inherit;
	}

	ul {
		margin: 2px 0 0 -10px;
		padding: 0;
		list-style: none;
	}

	li {
		display: flex;
		align-items: center;
	}

	ul li :global(button) {
		padding: 8px;
	}

	a {
		display: flex;
		flex: 1;
		gap: 12px;
		min-width: 0;
		padding: 7px 10px;
		border-radius: 5px;
		color: inherit;
		text-decoration: none;
	}

	a:hover {
		background: rgb(from var(--ink) r g b / 0.08);
	}

	span {
		overflow: hidden;
		font-weight: 600;
		text-overflow: ellipsis;
		white-space: nowrap;
	}

	time {
		flex: none;
		color: var(--quiet);
	}
</style>
