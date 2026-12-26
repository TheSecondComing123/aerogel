<script lang="ts">
	import type { Call } from './call.svelte.ts';
	import { listen, TALKING } from './ear.ts';
	import Plate from './Plate.svelte';

	/** Says so when we talk while muted. As in the app: after a second of it, and a pause this short is within a sentence. */
	const LONG = 10;
	const PAUSE = 6;
	const STAY = 4000;

	let { call, shown = $bindable(false) }: { call: Call; shown?: boolean } = $props();

	$effect(() => {
		const mic = !call.micOn && call.mic;
		if (!mic) return;
		// What we send is silent while muted. This is a second one, which goes nowhere.
		let of = mic.mediaStreamTrack;
		let own = of.clone();
		own.enabled = true;
		const track = () => {
			if (of !== mic.mediaStreamTrack) {
				own.stop();
				of = mic.mediaStreamTrack;
				own = of.clone();
				own.enabled = true;
			}
			return own;
		};
		let [talked, quiet] = [0, 0];
		let timer: ReturnType<typeof setTimeout> | undefined;
		const stop = listen(track, (step) => {
			// It may be them, out of our own speaker.
			if (call.others.some((person) => person.talking)) talked = 0;
			else if (step >= TALKING) [talked, quiet] = [talked + 1, 0];
			else if (++quiet >= PAUSE) talked = 0;
			if (talked < LONG) return;
			talked = 0;
			shown = true;
			clearTimeout(timer);
			timer = setTimeout(() => (shown = false), STAY);
		});
		return () => {
			stop();
			own.stop();
			clearTimeout(timer);
			shown = false;
		};
	});
</script>

<!-- Always here, so screen readers notice. -->
<span role="status">{#if shown}<Plate><span>you're muted<span class="space">. hold space to talk</span></span></Plate>{/if}</span>

<style>
	/* No space bar to hold. */
	@media (pointer: coarse) {
		.space {
			display: none;
		}
	}
</style>
