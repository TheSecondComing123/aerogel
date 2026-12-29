<script lang="ts">
	import play from '@phosphor-icons/core/assets/duotone/play-duotone.svg?raw';
	import joined from './assets/join.m4a';
	import type { Call } from './call.svelte.ts';
	import { listen, STEPS, TALKING } from './ear.ts';
	import Icon from './Icon.svelte';

	let { call }: { call: Call } = $props();

	let step = $state(0);
	let heard = $state(false);

	$effect(() => {
		const mic = call.micOn && call.mic;
		if (!mic) return;
		const stop = listen(() => mic.mediaStreamTrack, (now, fresh) => {
			step = now;
			heard = (heard && !fresh) || step >= TALKING;
		});
		return () => {
			stop();
			step = 0;
		};
	});

	async function ring() {
		const sound = new Audio(joined);
		const speaker = call.used.audiooutput;
		if (speaker && 'setSinkId' in sound) await sound.setSinkId(speaker).catch(console.error);
		await sound.play().catch(console.error);
	}
</script>

<div>
	{#if call.mic}
		{#if call.micOn}
			<span class="meter" aria-hidden="true">{#each { length: STEPS } as _, i (i)}<i class={{ lit: i < step }}></i>{/each}</span>
		{/if}
		<span class={{ quiet: !call.micOn || !heard }} role="status">{!call.micOn ? "you're muted" : heard ? 'we can hear you' : 'say something'}</span>
	{:else if call.starting}
		<!-- Their room, so the button is where it will be once the microphone is on. -->
		<span class="meter soon" aria-hidden="true">{#each { length: STEPS } as _, i (i)}<i></i>{/each}</span>
		<span class="soon" aria-hidden="true">say something</span>
	{/if}
	<button type="button" onclick={ring}><Icon svg={play} /> play a short sound</button>
</div>

<style>
	div {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 4px 10px;
	}

	.meter {
		display: flex;
		gap: 3px;
	}

	i {
		width: 4px;
		height: 14px;
		border-radius: 1px;
		background: rgb(from var(--ink) r g b / 0.2);
	}

	.lit {
		background: var(--accent);
	}

	.soon {
		visibility: hidden;
	}

	/* On a line of its own it starts where the switches do. */
	[role='status'],
	span.soon:not(.meter) {
		margin-right: auto;
	}

	button {
		margin: 0 -10px;
	}
</style>
