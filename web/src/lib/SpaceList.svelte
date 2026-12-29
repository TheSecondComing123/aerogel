<script lang="ts">
	import { coming } from './calendar.ts';
	import { linkOf, roomOf, type Space } from './space.ts';

	/** `most` if there is room for a few only. */
	let { all, most = Infinity }: { all: Space[]; most?: number } = $props();

	/** Who is in them now, by room. */
	const there: Record<string, { words: string; here: boolean }> = $state({});
	let now = $state(Date.now());

	// What is on or comes next is on top, and what has no time keeps its place below. As in the app.
	const rows = $derived(
		all
			.map((space) => {
				const next = space.when && coming(space.when, now);
				const on = there[roomOf(space)];
				return { space, on, next, soon: !!on?.words || (!!next && next.minutes <= 60), order: on?.words ? -Infinity : (next?.minutes ?? Infinity) };
			})
			.sort((a, b) => (a.order === b.order ? 0 : a.order - b.order))
			.slice(0, most)
	);

	async function look() {
		if (document.hidden) return;
		now = Date.now();
		for (const { space } of rows) {
			const room = roomOf(space);
			try {
				// As its host, or a room where people wait would tell us nothing. Not in the address, which ends up in logs.
				const response = await fetch(`/api/room/${room}`, { headers: { authorization: `Bearer ${space.secret}` } });
				const { here = 0, waiting = 0 } = response.ok ? await response.json() : {};
				const count = (n: number, what: string) => `${n} ${n === 1 ? 'person' : 'people'} ${what}`;
				there[room] = { words: waiting ? count(waiting, 'waiting') : here ? count(here, 'there now') : '', here: here > 0 };
			} catch (e) {
				console.error(e);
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

<ul>
	{#each rows as { space, on, next, soon } (space.id)}
		<li class={{ soon }}>
			<a class="row" href="/space#{space.id}">
				<b>{space.name}</b>
				<span class={{ idle: !on?.words && !(space.when && next) }}>{on?.words || (space.when ? (next?.words ?? "it's over") : 'any time')}</span>
			</a>
			<!-- A whole new page, as when a link is opened. -->
			<a class="start" href={linkOf(space, '')} data-sveltekit-reload aria-label="{on?.here ? 'join' : 'start'} {space.name}">{on?.here ? 'join' : 'start'}</a>
		</li>
	{/each}
</ul>

<style>
	ul {
		display: grid;
		gap: 2px;
		margin: 0;
		padding: 0;
		list-style: none;
	}

	li {
		display: flex;
		align-items: center;
		gap: 8px;
		padding-right: 10px;
		border-radius: var(--corner);
	}

	li.soon {
		background: rgb(from var(--near, var(--accent)) r g b / 0.14);
	}

	a {
		color: inherit;
		text-decoration: none;
	}

	/* On one line where there is room for both. */
	.row {
		flex: 1;
		display: flex;
		flex-wrap: wrap;
		align-items: baseline;
		gap: 0 12px;
		min-width: 0;
		padding: 7px 10px;
		border-radius: var(--corner);
	}

	b,
	span {
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}

	b {
		flex: 1 1 auto;
		font-size: var(--head);
		font-weight: 600;
	}

	.idle {
		color: var(--quiet);
	}

	.soon span {
		color: var(--near, var(--accent));
		font-weight: 600;
	}

	/* As wide either way. Only the one that is near is filled. */
	.start {
		flex: none;
		display: grid;
		place-items: center;
		width: 4.6em;
		min-height: var(--high);
		border-radius: var(--corner);
		box-shadow: inset 0 0 0 1px rgb(from currentColor r g b / 0.4);
	}

	.soon .start {
		background: var(--fill, var(--ink));
		box-shadow: none;
		color: var(--on-fill, var(--dark));
		font-weight: 650;
	}

	@media (hover: hover) {
		li:not(.soon) .row:hover,
		li:not(.soon) .start:hover {
			background: rgb(from currentColor r g b / 0.08);
		}

		.soon .start:hover {
			opacity: 0.88;
		}
	}

	/* A finger needs room between two buttons, and beside them a name and a time don't fit on one line for long. */
	@media (pointer: coarse) {
		li {
			padding-block: 4px;
		}

		.row {
			flex-direction: column;
		}

		b {
			max-width: 100%;
		}

		.start {
			min-height: 44px;
		}
	}
</style>
