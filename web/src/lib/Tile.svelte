<script lang="ts">
	import more from '@phosphor-icons/core/assets/bold/dots-three-bold.svg?raw';
	import micOff from '@phosphor-icons/core/assets/fill/microphone-slash-fill.svg?raw';
	import type { Track } from 'livekit-client';
	import type { Snippet } from 'svelte';
	import Icon from './Icon.svelte';

	type Props = {
		/** None for a shared screen. */
		name?: string;
		video?: Track;
		mirrored?: boolean;
		muted?: boolean;
		talking?: boolean;
		/** Takes them out of the call. Only whoever started it can. */
		remove?: () => void;
		/** Lies over the picture, without the bars beside it. */
		over?: Snippet<[w: number, h: number]>;
	};
	let { name, video, mirrored = false, muted = false, talking = false, remove, over }: Props = $props();

	let picture = $state({ w: 0, h: 0 });
	let tile = $state({ w: 0, h: 0 });
	// Crop a little to fill the tile, but never cut a phone's upright picture down to a strip.
	const whole = $derived(!name || picture.h > picture.w !== tile.h > tile.w);

	const scale = $derived(Math.min(tile.w / picture.w, tile.h / picture.h));

	let menu = $state<HTMLElement>();
	function offer(x: number, y: number) {
		menu!.style.translate = `${x}px calc(${y}px - 100%)`;
		menu!.showPopover();
	}
	function byName(event: MouseEvent & { currentTarget: HTMLElement }) {
		const { left, top } = event.currentTarget.getBoundingClientRect();
		offer(left, top - 4);
	}
	/** As in the app. */
	function byRightClick(event: MouseEvent) {
		if (!remove) return;
		event.preventDefault();
		offer(event.clientX, event.clientY);
	}

	// People are made anew whenever one of them talks. The same track mustn't be attached again: it blinks.
	const track = $derived(video);
	function show(track: Track) {
		return (el: HTMLVideoElement) => {
			track.attach(el);
			// A track that starts late may set this itself. Its sound has its own element.
			el.muted = true;
			return () => void track.detach(el);
		};
	}
</script>

{#snippet label()}
	{#if muted}<Icon svg={micOff} /><span class="hidden">muted</span>{/if}
	<span class="text">{name}</span>
{/snippet}

<!-- svelte-ignore a11y_no_static_element_interactions (the name does the same) -->
<div class="tile" oncontextmenu={byRightClick} bind:clientWidth={tile.w} bind:clientHeight={tile.h}>
	{#if track}
		<video
			{@attach show(track)}
			class={{ mirrored, whole }}
			muted
			playsinline
			onresize={(e) => (picture = { w: e.currentTarget.videoWidth, h: e.currentTarget.videoHeight })}
		></video>
		{#if over && picture.w}
			<div class="over" style:width="{picture.w * scale}px" style:height="{picture.h * scale}px">{@render over(picture.w * scale, picture.h * scale)}</div>
		{/if}
	{/if}
	{#if name && remove}
		<button class={['name', { talking }]} aria-haspopup="true" onclick={byName}>{@render label()}<Icon svg={more} /></button>
		<div class="menu" popover bind:this={menu}>
			<button class="leave" onclick={() => { menu?.hidePopover(); remove(); }}>remove {name}</button>
		</div>
	{:else if name}
		<span class={['name', { talking }]}>{@render label()}</span>
	{/if}
</div>

<style>
	.tile {
		position: relative;
		width: 100%;
		height: 100%;
		overflow: hidden;
		background: #4d5b6b;
	}

	video {
		display: block;
		width: 100%;
		height: 100%;
		object-fit: cover;
	}

	video.whole {
		object-fit: contain;
		background: var(--base);
	}

	video.mirrored {
		transform: scaleX(-1);
	}

	.over {
		position: absolute;
		inset: 0;
		margin: auto;
	}

	.name {
		position: absolute;
		left: 8px;
		bottom: 8px;
		max-width: calc(100% - 16px);
		display: flex;
		align-items: center;
		gap: 5px;
		padding: 2px 7px 3px;
		border-radius: 4px;
		background: var(--label);
		font-size: 15px;
	}

	.name.talking {
		background: var(--accent);
		color: var(--base);
		font-weight: 700;
	}

	button.name {
		min-height: 0;
		justify-content: start;
	}

	button.name:not(.talking):hover {
		background: rgb(from var(--label) r g b / 0.9);
	}

	.menu {
		position: fixed;
		inset: 0 auto auto 0;
		max-width: 260px;
	}

	.text {
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}

	.hidden {
		position: absolute;
		clip-path: inset(50%);
	}
</style>
