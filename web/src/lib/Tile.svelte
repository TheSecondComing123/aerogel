<script lang="ts">
	import more from '@phosphor-icons/core/assets/bold/dots-three-bold.svg?raw';
	import hand from '@phosphor-icons/core/assets/fill/hand-fill.svg?raw';
	import heart from '@phosphor-icons/core/assets/fill/heart-fill.svg?raw';
	import laugh from '@phosphor-icons/core/assets/fill/smiley-fill.svg?raw';
	import yes from '@phosphor-icons/core/assets/fill/thumbs-up-fill.svg?raw';
	import weakSignal from '@phosphor-icons/core/assets/fill/cell-signal-low-fill.svg?raw';
	import share from '@phosphor-icons/core/assets/duotone/monitor-arrow-up-duotone.svg?raw';
	import micOff from '@phosphor-icons/core/assets/fill/microphone-slash-fill.svg?raw';
	import type { Track } from 'livekit-client';
	import type { Snippet } from 'svelte';
	import Block from './Block.svelte';
	import { color } from './color.ts';
	import Icon from './Icon.svelte';
	import { NARROWEST } from './layout.ts';
	import type { React } from './sign.ts';

	/** How long a picture may stand still before it looks like a camera that is off, in ms. As in the app. */
	const STANDS = 10_000;
	const SIGNS = { hand: [hand, 'hand up'], yes: [yes, 'says yes'], heart: [heart, 'loves it'], laugh: [laugh, 'laughs'] } as const;

	type Props = {
		/** None for a shared screen. */
		name?: string;
		video?: Track;
		/** The picture stands still, so that the sound has the line to itself. */
		away?: boolean;
		/** A picture of it, while the video can't come. */
		glimpse?: string;
		/** Their camera is off, and not just late. */
		off?: boolean;
		mirrored?: boolean;
		muted?: boolean;
		/** Their own connection is bad. */
		weak?: boolean;
		talking?: boolean;
		/** Whose color it has. We are 0. */
		tint?: number;
		/** They started the call. */
		host?: boolean;
		/** Which way they look with the camera off. */
		eyes?: { x: number; y: number };
		/** How loud they are, from 0 to 1. It makes their name bolder. */
		voice?: number;
		/** Takes them out of the call. Only whoever started it can. */
		remove?: () => void;
		/** Ends what they show. */
		unshare?: () => void;
		/** They are a co-host. */
		helps?: boolean;
		/** Makes them one, or takes it back. */
		cohost?: () => void;
		/** Which locks the call too. */
		locks?: boolean;
		/** Lies over the picture, without the bars beside it. */
		over?: Snippet<[w: number, h: number]>;
		/** Goes below the picture, which makes room for it. */
		/** Whose screen it is. */
		sharer?: string;
		/** What people say. It goes under the picture, and never on it. */
		words?: Snippet;
		/** What they show in front of their name. */
		sign?: 'hand' | React;
		/** Whose turn it is. */
		rank?: number;
	};
	let { name, video, glimpse, away = false, off = false, mirrored = false, muted = false, weak = false, talking = false, tint = 0, host = false, eyes, voice = 1, remove, unshare, helps = false, cohost, locks = false, over, sharer, words, sign, rank }: Props = $props();

	let picture = $state({ w: 0, h: 0 });
	let tile = $state({ w: 0, h: 0 });
	// A camera fills its tile, as on a phone where one person is the whole screen. But a phone's
	// upright picture is never cut down to a strip, and what someone shows is never cut at all.
	const whole = $derived(!name || (picture.h > picture.w && tile.w > tile.h));

	/** Two lines of them. */
	const room = $derived(words ? tile.h - 52 : tile.h);
	const scale = $derived(Math.min(tile.w / picture.w, room / picture.h));
	/**
	 * How tall a camera's picture is in a tile that is narrower than it: cut at the sides to fill it, but
	 * never to less than this much of its width, or whoever sits off the middle is cut in half.
	 */
	const LEAST = 0.6;
	const held = $derived(!whole && picture.w ? Math.min(room, (tile.w * picture.h) / (LEAST * picture.w)) : room);
	/** What a whole picture leaves free beside it and below, where its name mustn't be. As in the app. */
	const bars = $derived.by(() => {
		if (video && !whole && picture.w) return { x: 0, y: (tile.h - held) / 2 };
		if (!video || !whole || !picture.w) return { x: 0, y: 0 };
		const w = picture.w * scale;
		// Too narrow to read a name in.
		return { x: w < NARROWEST ? 0 : (tile.w - w) / 2, y: (tile.h - picture.h * scale) / 2 };
	});

	const top = $derived((room - picture.h * scale) / 2);
	let menu = $state<HTMLElement>();
	function offer(x: number, y: number) {
		menu!.showPopover();
		const { offsetWidth, offsetHeight } = menu!;
		menu!.style.translate = `${Math.max(8, Math.min(x, innerWidth - offsetWidth - 8))}px ${Math.max(8, y - offsetHeight)}px`;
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

	let gone = $state(false);
	// Our own goes on moving.
	const stands = $derived(away && !mirrored);
	$effect(() => {
		if (!stands) return;
		const later = setTimeout(() => (gone = true), STANDS);
		return () => {
			clearTimeout(later);
			gone = false;
		};
	});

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
	{#if sign}
		{#key sign}<span class="sign"><Icon svg={SIGNS[sign][0]} /><span class="hidden">{SIGNS[sign][1]}</span></span>{/key}
		{#if rank}<span class="rank">{rank}</span>{/if}
	{/if}
	{#if muted}<Icon svg={micOff} /><span class="hidden">muted</span>{/if}
	{#if weak}<Icon svg={weakSignal} /><span class="hidden">weak connection</span>{/if}
	<span class="text">{name}</span>
	{#if away}<span class="away">picture paused</span>{/if}
{/snippet}

<!-- svelte-ignore a11y_no_static_element_interactions (the name does the same) -->
<div
	class={['tile', { off: off && !track || gone, gone, screen: !name }]}
	style:--x="{bars.x}px"
	style:--y="{bars.y}px"
	style:--color="{color(tint)}"
	style:--voice={talking ? voice : 0}
	oncontextmenu={byRightClick}
	bind:clientWidth={tile.w}
	bind:clientHeight={tile.h}
>
	<!-- Someone is there before their picture is: their block, not an empty box. -->
	{#if name && !picture.w && !gone && !(off && !track)}<div class="soon"><Block hat={host} {...eyes} /></div>{/if}
	{#if track}
		<video
			{@attach show(track)}
			class={{ mirrored, whole }}
			style:height="{held}px"
			style:top="{(room - held) / 2}px"
			muted
			playsinline
			onresize={(e) => (picture = { w: e.currentTarget.videoWidth, h: e.currentTarget.videoHeight })}
		></video>
		{#if glimpse}
			<img class="glimpse" src={glimpse} alt="" style:height="{room}px" onload={({ currentTarget }) => { const { naturalWidth: w, naturalHeight: h } = currentTarget as HTMLImageElement; picture = { w, h }; }} />
		{/if}
		{#if over && picture.w}
			<div class="over" style:width="{picture.w * scale}px" style:height="{picture.h * scale}px" style:top="{top}px">
				{@render over(picture.w * scale, picture.h * scale)}
				{#if sharer}<span class="name shared"><Icon svg={share} /><span class="text">{sharer}</span></span>{/if}
			</div>
		{/if}
		{#if words && picture.w}
			<div class="words" style:top="{top + picture.h * scale + 4}px">{@render words()}</div>
		{/if}
	{/if}
	{#if name && (off && !track || gone)}<Block hat={host} {...eyes} />{/if}
	{#if name && remove}
		<button class={['name', { talking: talking || sign }]} aria-haspopup="true" onclick={byName}>{@render label()}<Icon svg={more} /></button>
		<div class="menu" popover bind:this={menu}>
			{#if unshare}
				<button onclick={() => { menu?.hidePopover(); unshare(); }}><span class="text">stop {name}'s sharing</span></button>
			{/if}
			<!-- Another host of a space needs no making. -->
			{#if !host}
				<button onclick={() => { menu?.hidePopover(); cohost?.(); }}>
					<span class="text">{helps ? `${name} is a co-host` : `make ${name} a co-host`}</span>
					<span class="also">{helps ? 'take that back' : 'they can let people in, too'}</span>
				</button>
			{/if}
			<button class="leave" onclick={() => { menu?.hidePopover(); remove(); }}>
				<span class="text">remove {name}</span>
				<!-- Or they'd walk back in with the link they still have. -->
				{#if locks}<span class="also">and lock the call</span>{/if}
			</button>
		</div>
	{:else if name}
		<span class={['name', { talking: talking || sign }]}>{@render label()}</span>
	{/if}
</div>

<style>
	.tile {
		position: relative;
		width: 100%;
		height: 100%;
		overflow: hidden;
		background: var(--tile);
		container-type: size;
	}

	.screen {
		background: none;
	}

	.soon {
		position: absolute;
		inset: 0;
		display: grid;
		place-items: center;
	}

	video {
		/* Over the block that held its place. */
		position: relative;
		display: block;
		width: 100%;
		height: 100%;
		object-fit: cover;
	}

	.glimpse {
		position: absolute;
		inset: 0;
		width: 100%;
		object-fit: contain;
	}

	video.whole {
		object-fit: contain;
	}

	.gone video {
		position: absolute;
		inset: 0;
		opacity: 0;
	}

	@media (prefers-reduced-motion: no-preference) {
		video {
			transition: opacity 400ms cubic-bezier(0.23, 1, 0.32, 1);
		}

		.gone .name {
			animation: come 400ms cubic-bezier(0.23, 1, 0.32, 1);
		}

		@keyframes come {
			from {
				opacity: 0;
			}
		}
	}

	video.mirrored {
		transform: scaleX(-1);
	}

	.over {
		position: absolute;
		inset-inline: 0;
		margin-inline: auto;
	}

	.words {
		position: absolute;
		left: 8px;
		right: 8px;
		max-height: 2lh;
		overflow: hidden;
	}

	.sign {
		display: inline-flex;
	}

	/* It says where to look. */
	@media (prefers-reduced-motion: no-preference) {
		.sign {
			transition:
				opacity 240ms cubic-bezier(0.23, 1, 0.32, 1),
				translate 240ms cubic-bezier(0.23, 1, 0.32, 1);

			@starting-style {
				opacity: 0;
				translate: 0 6px;
			}
		}
	}

	.rank {
		font-size: 0.8em;
		font-weight: 650;
	}

	.name {
		position: absolute;
		left: calc(var(--x) + 8px);
		bottom: calc(var(--y) + 8px);
		max-width: calc(100% - 2 * var(--x) - 16px);
		display: flex;
		align-items: center;
		gap: 5px;
		padding: 2px 7px 3px;
		border-radius: var(--corner);
		background: var(--label);
		font-size: var(--head);
		/* Its rest, and as heavy as they are loud. */
		--rest: 400;
		font-weight: calc(var(--rest) + (850 - var(--rest)) * var(--voice));
		transition: font-weight 120ms;
	}

	.away {
		flex: none;
		opacity: 0.7;
		font-weight: 400;
	}

	/* Their name matters more. */
	@container (max-width: 240px) {
		.away {
			display: none;
		}
	}

	.name.talking {
		background: var(--color);
		color: var(--dark);
	}

	.shared {
		left: 8px;
		bottom: 8px;
		max-width: calc(100% - 16px);
		pointer-events: none;
	}

	.shared :global(svg) {
		color: var(--leave);
	}

	/* Without a picture there is a block, with the name in large letters under it. */
	.off {
		display: flex;
		flex-direction: column;
		align-items: center;
		justify-content: center;
	}

	.off .name {
		position: relative;
		inset: auto;
		max-width: calc(100% - 16px);
		margin-top: 0.3em;
		gap: 0.25em;
		background: none;
		font-size: clamp(15px, 11.1cqh, 48px);
		line-height: 1.25;
	}

	.off .name:has(.away) {
		flex-wrap: wrap;
		justify-content: center;
	}

	.off .away {
		display: block;
		flex-basis: 100%;
		font-size: var(--head);
		text-align: center;
	}

	.off .name :global(svg) {
		width: max(17px, 0.7em);
		height: max(17px, 0.7em);
	}

	@container (min-height: 96px) {
		.off .name {
			--rest: 250;
		}
	}

	.off .name.talking {
		color: var(--color);
	}

	button.name {
		min-height: 0;
		justify-content: start;
	}

	.tile:not(.off) button.name:not(.talking):hover {
		background: rgb(from var(--label) r g b / 0.9);
	}

	.menu {
		position: fixed;
		inset: 0 auto auto 0;
		max-width: 260px;
	}

	.menu button {
		display: grid;
		justify-items: start;
		gap: 0;
		max-width: 100%;
	}

	.menu .text {
		max-width: 100%;
	}

	.also {
		color: var(--quiet);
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
