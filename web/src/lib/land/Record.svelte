<script lang="ts">
	import Person from './Person.svelte';

	/** Whether each of them is fine with it. Ana asks. */
	const yes = $state({ ben: true, priya: false });
	const on = $derived(yes.ben && yes.priya);
	const ASKED = [
		{ who: 'ben', yes: 'sure.', no: 'rather not.', s: 0.78 },
		{ who: 'priya', yes: 'ok, fine. yes.', no: 'no, my hair.', s: 0.88 }
	] as const;
</script>

<h2>it only records if everyone says yes.</h2>
<p class="big">ana can record a call in the mac app, but one no is enough to stop it. it's saved on her mac and nowhere else. press ben or priya to change their mind.</p>
<p class={['state', { on }]} role="status"><i></i>{on ? 'recording' : 'not recording'}</p>
<div class="cast">
	<Person who="ana" hat say="can i record this?" look={[0.9, 0.1]} pop s={0.95} i={0} />
	{#each ASKED as { who, s, ...says }, i (who)}
		<button aria-pressed={yes[who]} aria-label="{who} says yes" onclick={() => (yes[who] = !yes[who])} style:--n={s}>
			<Person {who} say={yes[who] ? says.yes : says.no} look={[-0.9, 0.1]} pop i={i + 1} right />
		</button>
	{/each}
</div>

<style>
	.state {
		display: inline-flex;
		align-items: center;
		align-self: flex-start;
		gap: 12px;
		margin-top: 28px;
		padding: 14px 18px;
		border-radius: var(--corner);
		background: var(--ink);
		font-size: clamp(17px, 1.4vw, 20px);
		font-weight: 550;
	}

	/* An outline until it does. */
	i {
		width: 14px;
		height: 14px;
		border-radius: 50%;
		box-shadow: inset 0 0 0 2px var(--dark);
	}

	.on {
		font-weight: 750;
	}

	.on i {
		background: var(--coral);
	}

	.cast {
		--u: min(40svh, 25vw);
		justify-content: center;
		gap: clamp(12px, 6vw, 96px);
	}

	button {
		display: block;
		height: calc(var(--u) * var(--n));
		padding: 0;
		border-radius: 0;
	}

	button > :global(.who) {
		height: 100%;
	}

	button:is(:hover, :active) {
		background: none;
		scale: none;
	}

	button:hover :global(svg) {
		transform: scale(0.985, 1.03);
	}

	@media (max-width: 760px) {
		.cast {
			--u: 50vw;
			--bub: 28vw;
			gap: 0;
			padding-top: 150px;
		}

		.cast > :global(:first-child) {
			--bub: 34vw;
		}

		.cast > :global(* + *) {
			margin-left: -8vw;
		}
	}
</style>
