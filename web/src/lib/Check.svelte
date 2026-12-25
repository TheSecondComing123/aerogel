<script lang="ts">
	import play from '@phosphor-icons/core/assets/duotone/play-duotone.svg?raw';
	import joined from './assets/join.m4a';
	import type { Call } from './call.svelte.ts';
	import Icon from './Icon.svelte';

	/** As many as the app shows. */
	const BARS = 7;
	/** From here on it is someone talking, and not the room. */
	const TALKING = 2;

	let { call }: { call: Call } = $props();

	let step = $state(0);
	let heard = $state(false);

	$effect(() => {
		const mic = call.micOn && call.mic;
		if (!mic) return;
		const context = new AudioContext();
		const ear = context.createAnalyser();
		const samples = new Float32Array(ear.fftSize);
		let track: MediaStreamTrack | undefined;
		let source: MediaStreamAudioSourceNode | undefined;
		const timer = setInterval(() => {
			// Another microphone takes its place in the same one.
			if (track !== mic.mediaStreamTrack) {
				source?.disconnect();
				track = mic.mediaStreamTrack;
				source = context.createMediaStreamSource(new MediaStream([track]));
				source.connect(ear);
				heard = false;
			}
			ear.getFloatTimeDomainData(samples);
			const loud = Math.sqrt(samples.reduce((sum, x) => sum + x * x, 0) / samples.length);
			// -50 dB is silence and -18 dB is full, as in the app.
			const level = Math.min(1, Math.max(0, (20 * Math.log10(loud) + 50) / 32));
			step = Math.round(BARS * level);
			heard ||= step >= TALKING;
		}, 100);
		return () => {
			clearInterval(timer);
			context.close();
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
			<span class="meter" aria-hidden="true">{#each { length: BARS } as _, i (i)}<i class={{ lit: i < step }}></i>{/each}</span>
		{/if}
		<span class={{ quiet: !call.micOn || !heard }} role="status">{!call.micOn ? "you're muted" : heard ? 'we can hear you' : 'say something'}</span>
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

	/* On a line of its own it starts where the switches do. */
	[role='status'] {
		margin-right: auto;
	}

	button {
		margin: 0 -10px;
	}
</style>
