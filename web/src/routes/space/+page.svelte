<script lang="ts">
	import again from '@phosphor-icons/core/assets/duotone/arrows-clockwise-duotone.svg?raw';
	import back from '@phosphor-icons/core/assets/duotone/arrow-left-duotone.svg?raw';
	import calendar from '@phosphor-icons/core/assets/duotone/calendar-plus-duotone.svg?raw';
	import down from '@phosphor-icons/core/assets/duotone/file-arrow-down-duotone.svg?raw';
	import up from '@phosphor-icons/core/assets/duotone/file-arrow-up-duotone.svg?raw';
	import camera from '@phosphor-icons/core/assets/duotone/video-camera-duotone.svg?raw';
	import trash from '@phosphor-icons/core/assets/duotone/trash-duotone.svg?raw';
	import { onMount } from 'svelte';
	import { page } from '$app/state';
	import Brand from '#lib/Brand.svelte';
	import { clockIn, dateWords, download, minutesWords, next, on, spaceEvent, type When, whenWords, zoneHere } from '#lib/calendar.ts';
	import Icon from '#lib/Icon.svelte';
	import Link from '#lib/Link.svelte';
	import { load } from '#lib/rules.ts';
	import rules from '#lib/rules.wasm?url&no-inline';
	import { change, file, LARGEST, linkOf, LONGEST_NAME, make, read, remove, renew, type Space, spaces, take } from '#lib/space.ts';
	import SpaceList from '#lib/SpaceList.svelte';

	let all = $state.raw<Space[]>([]);
	/** Nothing is shown before we know what this browser keeps. */
	let ready = $state(false);
	const id = $derived(page.url.hash.slice(1));
	const space = $derived(all.find((space) => space.id === id));
	let naming = $state('');
	let problem = $state('');
	/** The form for a calendar, while it is open. */
	let form = $state<{ date: string; time: string; lasts: number; repeat: When['repeat']; until: string; zone: string }>();
	/** Asked before a copy is saved. */
	let saving = $state(false);
	let picker: HTMLInputElement;

	// Another one, or the list: nothing half done comes along.
	$effect(() => {
		void id;
		form = undefined;
		saving = false;
		problem = '';
	});
	onMount(() => {
		all = spaces();
		ready = true;
	});

	async function create() {
		const name = naming.trim();
		if (!name) return;
		const made = await make(name, location.host);
		all = spaces();
		naming = '';
		location.hash = made.id;
	}

	function rename(name: string) {
		if (space && name.trim() && name.trim() !== space.name) all = change(space.id, { name: name.trim() });
	}

	/** The link says whether people wait there, so it takes another one. */
	async function another(waits: boolean) {
		if (!space) return;
		const title = waits === space.waits ? 'replace the link?' : waits ? 'make people wait?' : 'let people come right in?';
		const detail = `${waits === space.waits ? '' : 'this takes a new link. '}the old one won't lead to you anymore, in a calendar or a saved copy either.`;
		if (confirm(`${title}\n\n${detail}`)) all = await renew(space.id, waits);
	}

	function forget() {
		if (!space || !confirm(`remove ${space.name}?\n\nits link goes too. this can't be undone.`)) return;
		all = remove(space.id);
		location.hash = '';
	}

	const two = (n: number) => String(n).padStart(2, '0');
	const iso = (day: number) => new Date(day * 86_400_000).toISOString().slice(0, 10);
	const dayOf = (date: string) => Math.floor(Date.parse(date) / 86_400_000);
	const city = (zone: string) => zone.split('/').pop()!.replaceAll('_', ' ').toLowerCase();

	/** As it was, from its next day on, or the next full hour. On the clock where it was made. */
	function plan() {
		const zone = space?.when?.zone ?? zoneHere();
		const [today, minute] = clockIn(zone, Date.now());
		const hour = Math.floor(minute / 60) + 1;
		const was = space?.when ?? { day: today + Math.floor(hour / 24), minute: (hour % 24) * 60, lasts: 30, repeat: 'never' as const, until: undefined };
		const day = next(was, [today, minute]) ?? today;
		form = { date: iso(day), time: `${two(Math.floor(was.minute / 60))}:${two(was.minute % 60)}`, lasts: was.lasts, repeat: was.repeat, until: was.until && was.until > day ? iso(was.until) : '', zone };
	}

	function toCalendar() {
		if (!space || !form) return;
		const [hours, minutes] = form.time.split(':').map(Number);
		const when: When = { day: dayOf(form.date), minute: hours * 60 + minutes, lasts: form.lasts, repeat: form.repeat, zone: form.zone };
		const until = dayOf(form.until);
		// The last day may not be one of its days.
		if (when.repeat !== 'never' && until > when.day && on(when, until)) when.until = until;
		all = change(space.id, { when, sent: space.sent + 1 });
		download(spaceEvent({ ...space, sent: space.sent + 1 }, when, linkOf(space, location.origin), Date.now()), 'text/calendar', `${named(space)}.ics`);
		form = undefined;
	}

	/** A file's name from a space's, with nothing in it a computer minds. */
	const named = (space: Space) => space.name.replace(/[^\p{L}\p{N}]+/gu, '-').replace(/^-|-$/g, '') || 'space';

	function copy() {
		if (space) download(file(space), 'application/octet-stream', `${named(space)}.aerogel`);
		saving = false;
	}

	async function open() {
		const [picked] = picker.files ?? [];
		picker.value = '';
		if (!picked) return;
		problem = '';
		// Not read at all if it can't be one.
		const found = picked.size > LARGEST ? undefined : await load(fetch(rules)).then(async () => read(await picked.text(), location.host)).catch(console.error);
		if (!found || 'problem' in found) return void (problem = found?.problem ?? "that isn't a saved space, or it is damaged.");
		// A file from someone else may say it is one of ours, and lead somewhere else.
		const ours = all.find((space) => space.id === found.space.id && space.secret !== found.space.secret);
		if (ours && !confirm(`replace ${ours.name}?\n\nthis file is the same space with another link. the link kept here won't be anymore.`)) return;
		all = take(found.space);
		location.hash = found.space.id;
	}
</script>

<svelte:head><title>{space ? `${space.name} · aerogel` : 'your spaces · aerogel'}</title></svelte:head>

<div class="page">
	<input bind:this={picker} class="hidden" type="file" tabindex="-1" aria-hidden="true" onchange={open} />
	<header><Brand /></header>
	{#if ready && space}
		<main>
			<a class="back" href="/space"><Icon svg={back} /> your spaces</a>
			<div class="top">
				<!-- Its name is its title, and writing over it is how it gets another. -->
				<input class="name" aria-label="its name" value={space.name} maxlength={LONGEST_NAME} autocomplete="off" spellcheck="false" onchange={(event) => rename(event.currentTarget.value)} onblur={(event) => (event.currentTarget.value = space.name)} onkeydown={(event) => event.key === 'Enter' && event.currentTarget.blur()} />
				<!-- A whole new page, as when a link is opened. -->
				<button class="main" onclick={() => location.assign(linkOf(space, ''))}><Icon svg={camera} /> start</button>
			</div>

			<section>
				<h2>the link</h2>
				<div>
					<Link link={linkOf(space, location.origin)} />
					<p class="act"><button onclick={() => another(space.waits)}><Icon svg={again} /> replace the link</button> <span>the old one won't lead to you anymore</span></p>
					<!-- A new one whenever it changes: a box that was clicked no longer follows what we say it is. -->
					{#key `${space.id} ${space.waits}`}
						<label><input class="tick" type="checkbox" checked={space.waits} onclick={(event) => { event.preventDefault(); another(!space.waits); }} /> people wait until you let them in</label>
					{/key}
				</div>
			</section>

			<section>
				<h2>when</h2>
				<div>
					<p class="when"><span>{space.when ? whenWords(space.when) : 'whenever you start it'}</span> {#if !form}<button onclick={plan}><Icon svg={calendar} /> add to a calendar</button>{/if}</p>
					{#if form}
						<form onsubmit={(event) => { event.preventDefault(); toCalendar(); }}>
							<label>starts <span><input type="date" required bind:value={form.date} /><input type="time" required step="900" bind:value={form.time} /></span></label>
							<label>lasts <select bind:value={form.lasts}>{#each [...new Set([15, 30, 45, 60, 90, 120, 180, form.lasts])] as minutes (minutes)}<option value={minutes}>{minutesWords(minutes)}</option>{/each}</select></label>
							<label>repeats <select bind:value={form.repeat}>{#each ['never', 'daily', 'weekly', 'monthly'] as often (often)}<option>{often}</option>{/each}</select></label>
							{#if form.repeat !== 'never'}<label>ends <span><input type="date" min={form.date} bind:value={form.until} /><small>{form.until ? dateWords(dayOf(form.until)) : 'never'}</small></span></label>{/if}
							<p>times are for {city(form.zone)}. the event has the link in it, so whoever sees it can {space.waits ? 'ask to come in' : 'come in'}. so can the company that runs the calendar.</p>
							<div class="acts"><button class="main"><Icon svg={calendar} /> save the calendar file</button><button type="button" onclick={() => (form = undefined)}>not now</button></div>
						</form>
					{/if}
				</div>
			</section>

			<section>
				<h2>in this browser</h2>
				<div>
					<p>this space is kept in this browser and nowhere else. if its data is cleared, or safari hasn't seen this page for 7 days, the space is gone. a saved copy brings it back, here or in the mac app.</p>
					{#if saving}
						<div class="ask" role="group" aria-label="save a copy">
							<p><b>whoever has the file can open this room and is its host, like you.</b> give it only to someone who should be. only replacing the link takes it back.</p>
							<div class="acts"><button class="main" onclick={copy}><Icon svg={down} /> save the file</button><button onclick={() => (saving = false)}>not now</button></div>
						</div>
					{:else}
						<p class="act"><button onclick={() => (saving = true)}><Icon svg={down} /> save a copy</button></p>
					{/if}
					<p class="act"><button onclick={forget}><Icon svg={trash} /> remove this space</button></p>
				</div>
			</section>
		</main>
	{:else if ready}
		<main>
			<h1>your spaces</h1>
			<p class="what">a call that comes back, with its own link.</p>
			{#if all.length}<div class="list"><SpaceList {all} /></div>{/if}
			<form class="new" onsubmit={(event) => { event.preventDefault(); create(); }}>
				<input aria-label="new space" placeholder="what is it called?" bind:value={naming} maxlength={LONGEST_NAME} autocomplete="off" />
				<button class="main">make it</button>
			</form>
			<p class="act"><button onclick={() => picker.click()}><Icon svg={up} /> open a saved space</button></p>
			<p class="problem" role="alert">{problem}</p>
		</main>
	{/if}
</div>

<style>
	.page {
		min-height: 100dvh;
		font-size: var(--head);
	}

	header {
		padding: 16px 24px;
	}

	main {
		width: min(560px, 100% - 32px);
		margin: 0 auto;
		padding: 24px 0 48px;
	}

	.back {
		display: inline-flex;
		align-items: center;
		gap: 6px;
		margin: 0 0 14px -2px;
		color: var(--quiet);
		text-decoration: none;
	}

	.top {
		display: flex;
		align-items: center;
		gap: 16px;
	}

	.name {
		flex: 1;
		min-width: 0;
		margin-left: -9px;
		padding: 2px 8px;
		border: 1px solid transparent;
		border-radius: var(--corner);
		background: none;
		font-size: 34px;
		font-weight: 250;
		letter-spacing: -0.025em;
		text-overflow: ellipsis;
	}

	.name:is(:hover, :focus) {
		border-color: rgb(from var(--ink) r g b / 0.4);
	}

	button.main {
		min-height: var(--high-large);
		padding-inline: 16px;
	}

	section {
		display: grid;
		grid-template-columns: 128px minmax(0, 1fr);
		margin-top: 18px;
		padding-top: 16px;
		border-top: 1px solid rgb(from var(--ink) r g b / 0.14);
	}

	h2 {
		margin: 0;
		color: var(--quiet);
		font: inherit;
	}

	section > div {
		display: grid;
		grid-template-columns: minmax(0, 1fr);
		gap: 6px;
	}

	section :global(.main) {
		min-height: var(--high);
	}

	/* What is pressed lines up with what is read. */
	.act {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 2px 4px;
		margin-left: -10px;
	}

	.act span,
	form p,
	small,
	.what {
		color: var(--quiet);
	}

	.act span {
		padding-left: 10px;
	}

	small {
		font-size: inherit;
	}

	label {
		display: flex;
		align-items: center;
		gap: 8px;
		padding: 4px 0;
	}

	.when {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		justify-content: space-between;
		gap: 4px 12px;
	}

	.when button {
		margin: -4px -10px;
	}

	form:not(.new) {
		display: grid;
		gap: 6px;
		margin-top: 6px;
	}

	form:not(.new) label {
		display: grid;
		grid-template-columns: 64px minmax(0, 1fr);
		color: var(--quiet);
	}

	label span {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 8px;
		color: var(--ink);
	}

	input:not(.tick, .name, .hidden),
	select {
		min-height: var(--high-large);
		padding: 5px 10px;
		border: 1px solid rgb(from var(--ink) r g b / 0.4);
		border-radius: var(--corner);
		background: none;
		color: var(--ink);
		color-scheme: dark;
		font: inherit;
	}

	select {
		justify-self: start;
		background: var(--base);
	}

	.acts {
		display: flex;
		flex-wrap: wrap;
		gap: 8px;
		margin-top: 4px;
	}

	.ask {
		display: grid;
		gap: 8px;
		padding: 12px 14px;
		border-radius: var(--corner-large);
		background: var(--tile);
	}

	b {
		font-weight: 600;
	}

	.what {
		margin-top: 6px;
	}

	.list {
		margin: 18px -10px 0;
	}

	.new {
		display: flex;
		gap: 8px;
		margin: 18px 0 10px;
	}

	.new input {
		flex: 1;
		min-width: 0;
	}

	input::placeholder {
		color: var(--quiet);
	}

	.problem {
		color: var(--leave);
	}

	@media (max-width: 559px) {
		section {
			grid-template-columns: minmax(0, 1fr);
			gap: 8px;
		}

		.name {
			font-size: 27px;
		}
	}

	/* A phone zooms into anything smaller. */
	@media (pointer: coarse) {
		input:not(.tick, .name),
		select {
			font-size: 16px;
		}
	}
</style>
