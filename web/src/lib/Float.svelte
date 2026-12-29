<script lang="ts" module>
	type Windows = { requestWindow(size: { width: number; height: number }): Promise<Window> };
	/** Only Chrome and Edge on a computer can. Elsewhere nothing is offered. */
	const windows = (window as { documentPictureInPicture?: Windows }).documentPictureInPicture;
	/** The small window that stays over everything else, while there is one. */
	let small = $state.raw<Window>();
</script>

<script lang="ts">
	import mic from '@phosphor-icons/core/assets/duotone/microphone-duotone.svg?raw';
	import micOff from '@phosphor-icons/core/assets/duotone/microphone-slash-duotone.svg?raw';
	import share from '@phosphor-icons/core/assets/duotone/monitor-arrow-up-duotone.svg?raw';
	import leave from '@phosphor-icons/core/assets/duotone/phone-disconnect-duotone.svg?raw';
	import out from '@phosphor-icons/core/assets/duotone/picture-in-picture-duotone.svg?raw';
	import micOffFill from '@phosphor-icons/core/assets/fill/microphone-slash-fill.svg?raw';
	import type { Track } from 'livekit-client';
	import { mount, unmount } from 'svelte';
	import Block from './Block.svelte';
	import type { Call } from './call.svelte.ts';
	import { color } from './color.ts';
	import Self from './Float.svelte';
	import Icon from './Icon.svelte';

	/**
	 * The call in a small window over everything else, for whoever looks at another tab or program.
	 * Once in the call it keeps that window; with `button` it is what opens it; `inside` is what the window shows.
	 */
	let { call, button = false, inside = false }: { call: Call; button?: boolean; inside?: boolean } = $props();

	async function open() {
		if (small || !windows) return;
		const made = await windows.requestWindow({ width: 320, height: 228 });
		const loaded = [...document.querySelectorAll<HTMLStyleElement | HTMLLinkElement>('style, link[rel="stylesheet"]')].map((sheet) => {
			const copy = made.document.head.appendChild(sheet.cloneNode(true) as typeof sheet);
			if (!('href' in copy)) return;
			// As this page reads it, not from wherever the other window thinks it is.
			copy.href = (sheet as HTMLLinkElement).href;
			return new Promise((done) => (copy.onload = copy.onerror = done));
		});
		made.document.documentElement.lang = 'en';
		made.document.title = 'aerogel';
		// A picture asks for the size it has when it is first shown.
		await Promise.all(loaded);
		if (made.closed) return;
		if (call.stage.at !== 'call') return made.close();
		const shown = mount(Self, { target: made.document.body, props: { call, inside: true } });
		made.addEventListener('pagehide', () => {
			unmount(shown);
			small = undefined;
		});
		small = made;
	}

	const keeps = $derived(!button && !inside);
	let hidden = $state(document.hidden);
	$effect(() => {
		// With the page out of sight nothing is seen larger than that window.
		if (keeps) call.little = !!small && hidden;
	});
	$effect(() => {
		if (!keeps) return;
		// Chrome asks for it by itself when someone in a call goes to another tab. Others don't know the word.
		try {
			navigator.mediaSession.setActionHandler('enterpictureinpicture' as MediaSessionAction, open);
		} catch {}
		return () => {
			try {
				navigator.mediaSession.setActionHandler('enterpictureinpicture' as MediaSessionAction, null);
			} catch {}
			small?.close();
			call.little = false;
		};
	});

	/** Whoever talked last, and not us: we know what we look like. */
	let last = $state<string>();
	$effect(() => {
		if (!inside || call.others.find((person) => person.id === last)?.talking) return;
		last = call.others.find((person) => person.talking)?.id ?? last;
	});
	const person = $derived(call.others.find((person) => person.id === last) ?? call.others[0]);
	// What someone shows can't be heard, who talks can. So their screen comes first, with the talker's name on it.
	const sharer = $derived(call.sharer);
	const track = $derived(sharer ? sharer.screen : person?.video);
	/** A phone held upright sends a picture that is never cut down to a strip. As in a tile. */
	let upright = $state(false);
	function show(track: Track) {
		return (el: HTMLVideoElement) => {
			track.attach(el);
			el.muted = true;
			return () => void track.detach(el);
		};
	}
</script>

<svelte:document onvisibilitychange={() => (hidden = document.hidden)} />

{#snippet name(who: typeof person)}
	<span class={['name', { talking: who.talking }]} style:--color={color(who.tint)}>
		{#if who.muted}<Icon svg={micOffFill} /><span class="hidden">muted</span>{/if}
		<span class="text">{who.name}</span>
		{#if who.away && !sharer}<span class="away">picture paused</span>{/if}
	</span>
{/snippet}

{#if inside}
	<main>
		<div class={['view', { blank: !track }]} style:--color={color(person?.tint ?? 0)}>
			{#if track}
				<video {@attach show(track)} class={{ whole: sharer || upright }} muted playsinline onresize={({ currentTarget: { videoWidth, videoHeight } }) => (upright = videoHeight > videoWidth)}></video>
				{#if sharer && call.shown?.glimpse}<img src={call.shown.glimpse} alt="" />{/if}
			{:else if person}
				<Block hat={person.host} />
			{/if}
			{#if sharer}
				<span class="name"><Icon svg={share} /><span class="text">{sharer.name}</span></span>
				{#if person?.talking}<span class="says">{@render name(person)}</span>{/if}
			{:else if person}
				{@render name(person)}
			{:else}
				<p>you're the only one here</p>
			{/if}
		</div>
		<div class="acts">
			<button type="button" class={{ off: !call.micOn && !(call.starting && !call.mic), talking: call.held }} disabled={!call.mic && call.starting} onclick={() => (call.mic ? call.toggleMic() : call.retry())}>
				<Icon svg={call.micOn ? mic : micOff} />
				{!call.mic ? (call.starting ? 'starting' : 'no mic') : !call.micOn ? 'unmute' : call.held ? 'talking' : 'mute'}
			</button>
			<button type="button" class="end" onclick={() => call.leave()}><Icon svg={leave} /> leave</button>
		</div>
	</main>
{:else if button && windows && !call.sharing}
	<!-- Not while we share: with that and its sound the bar is full at 1100 wide. Going to another tab still opens it. -->
	<button type="button" class={{ on: small }} aria-pressed={!!small} title="keep the call in a small window on top" onclick={() => (small ? small.close() : open())}>
		<Icon svg={out} />
		<span class="longest" data-longest="pop out">pop out</span>
	</button>
{/if}

<style>
	/* As wide as when it is on, so the bar holds still. */
	.longest {
		display: inline-grid;
		text-align: left;
	}

	.longest::after {
		content: attr(data-longest) / '';
		height: 0;
		overflow: hidden;
		font-weight: 600;
	}

	main {
		display: flex;
		flex-direction: column;
		height: 100vh;
	}

	.view {
		position: relative;
		flex: 1;
		min-height: 0;
		overflow: hidden;
		background: var(--tile);
		container-type: size;
	}

	video,
	img {
		position: absolute;
		inset: 0;
		width: 100%;
		height: 100%;
		object-fit: cover;
	}

	video.whole,
	img {
		object-fit: contain;
	}

	.name {
		position: absolute;
		left: 6px;
		bottom: 6px;
		max-width: calc(100% - 12px);
		display: flex;
		align-items: center;
		gap: 5px;
		padding: 2px 7px 3px;
		border-radius: var(--corner);
		background: var(--label);
	}

	.name.talking {
		background: var(--color);
		color: var(--dark);
		font-weight: 600;
	}

	.name :global(svg) {
		width: 1.1em;
		height: 1.1em;
	}

	.text {
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}

	.away {
		flex: none;
		opacity: 0.7;
	}

	/* Beside whose screen it is. */
	.says .name {
		left: auto;
		right: 6px;
		max-width: calc(50% - 9px);
	}

	.view > .name:has(+ .says) {
		max-width: calc(50% - 9px);
	}

	/* Without a picture there is a block, with the name under it. As in a tile. */
	.blank {
		display: flex;
		flex-direction: column;
		align-items: center;
		justify-content: center;
	}

	.blank .name {
		position: static;
		margin-top: 0.3em;
		background: none;
		font-size: var(--head);
	}

	.blank .name.talking {
		color: var(--color);
	}

	p {
		color: var(--quiet);
	}

	.acts {
		display: flex;
		justify-content: space-between;
		gap: 8px;
		padding: 8px;
	}
</style>
