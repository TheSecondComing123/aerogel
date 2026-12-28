<script lang="ts">
	import Close from './Close.svelte';
	import { ago, forget, names, recent } from './recent.ts';

	/** More would push the rest off a small screen. */
	const SHOWN = 3;
	let calls = $state.raw(recent());
	/** Who is in them now, by room. */
	const there: Record<string, string> = $state({});

	async function look() {
		if (document.hidden) return;
		for (const { room } of calls.slice(0, SHOWN)) {
			try {
				const response = await fetch(`/api/room/${room}`);
				const now = response.ok ? await response.json() : { here: 0 };
				there[room] = now.here ? `${now.here} ${now.here === 1 ? 'person' : 'people'} there now` : '';
			} catch (e) {
				console.error(e);
				there[room] = '';
			}
		}
	}

	$effect(() => {
		look();
		const again = setInterval(look, 20_000);
		return () => clearInterval(again);
	});
</script>

<svelte:document onvisibilitychange={look} />

{#if calls.length}
	<section>
		<h2>recent calls</h2>
		<ul>
			{#each calls.slice(0, SHOWN) as { room, key, who, when } (room)}
				<li>
					<!-- A whole new page, as when a link is opened. -->
					<a href="/r/{room}#{key}" data-sveltekit-reload><span>{names(who)}</span> {#if there[room]}<em>{there[room]}</em>{:else}<time>{ago(Date.now() - when)}</time>{/if}</a>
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

	@media (hover: hover) and (pointer: fine) {
		li:not(:hover, :focus-within) :global(button) {
			opacity: 0;
		}
	}

	a {
		display: flex;
		flex: 1;
		gap: 12px;
		min-width: 0;
		padding: 7px 10px;
		border-radius: var(--corner);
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

	em,
	time {
		flex: none;
		font-style: normal;
		color: var(--quiet);
	}

	em {
		color: var(--accent);
	}
</style>
