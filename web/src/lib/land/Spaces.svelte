<script lang="ts">
	import calendar from '@phosphor-icons/core/assets/duotone/calendar-dots-duotone.svg?raw';
	import { tick } from 'svelte';
	import Icon from '#lib/Icon.svelte';
	import { leaf } from './pages.svelte.ts';
	import Person from './Person.svelte';

	const page = leaf();
	const SAID = [
		{ ben: 'who read it?', priya: 'half.', ana: 'i watched the movie.' },
		{ ben: 'chapter two?', priya: 'still half.', ana: 'the movie was good.' },
		{ ben: 'did anyone finish?', priya: 'yes! the end is sad.', ana: 'not in the movie.' }
	];
	let week = $state(0);
	const said = $derived(SAID[week % 3]);

	/** The same three leave, and come back with something else to say. */
	async function next() {
		page.finish();
		week++;
		await tick();
		page.heard = page.lines;
	}
</script>

<h2>same people, same link, every week.</h2>
<p class="big">book club, practice, your friday game. <a href="/space">make it a space</a>, and it keeps its own link and time. people can wait at the door until you let them in.</p>
<div class="copy">
	<Icon svg={calendar} /><span role="status">book club, week&nbsp;{week + 1}</span><button onclick={next}>next week</button>
</div>
{#key week}
	<div class="cast">
		<Person who="ben" follow say={said.ben} pop={!week} fresh={week > 0} s={0.7} i={0} />
		<Person who="priya" follow say={said.priya} pop={!week} fresh={week > 0} s={0.82} i={1} />
		<Person who="ana" hat follow say={said.ana} pop={!week} fresh={week > 0} s={0.95} i={2} right />
	</div>
{/key}

<style>
	.cast {
		--u: min(38svh, 28vw);
	}

	.cast > :global(.fresh) {
		animation-delay: calc(var(--i) * 90ms);
	}

	@media (max-width: 760px) {
		.cast {
			--u: 48vw;
			--bub: 25vw;
			justify-content: center;
			gap: 0;
			padding-top: 140px;
		}

		.cast > :global(:last-child) {
			--bub: 36vw;
		}

		.cast > :global(* + *) {
			margin-left: -5vw;
		}
	}
</style>
