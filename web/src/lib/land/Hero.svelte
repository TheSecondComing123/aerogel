<script lang="ts">
	import down from '@phosphor-icons/core/assets/duotone/download-simple-duotone.svg?raw';
	import camera from '@phosphor-icons/core/assets/duotone/video-camera-duotone.svg?raw';
	import { onMount } from 'svelte';
	import Icon from '#lib/Icon.svelte';
	import { type Space, spaces } from '#lib/space.ts';
	import SpaceList from '#lib/SpaceList.svelte';
	import { DOWNLOAD } from './links.ts';
	import Person from './Person.svelte';
	import Sunset from './Sunset.svelte';

	/** More would push the rest off the first screen. */
	const SHOWN = 3;
	/** Someone who has spaces came for them. Only this browser knows. */
	let mine = $state.raw<Space[]>([]);
	onMount(() => (mine = spaces()));
</script>

<h1>the world's fastest and lightest video call platform.</h1>
{#if mine.length}
	<section class="yours" aria-labelledby="yours">
		<h2 id="yours">your spaces</h2>
		<SpaceList all={mine} most={SHOWN} />
		<a class="more" href="/space">{mine.length > SHOWN ? `all ${mine.length} spaces` : 'new space'}</a>
	</section>
{:else}
	<p class="big">a little mac app for video calls. start one, send the link, and they're in. nothing for your guests to install.</p>
{/if}
<div class="acts">
	<a class="btn" href="/new"><Icon svg={camera} />start a call</a>
	<a class="btn line" href={DOWNLOAD}><Icon svg={down} />download for mac</a>
</div>
<Sunset />
<!-- The app's icon, bundle/icon.svg. -->
<div class="rise"><Person who="ice" hat follow /></div>

<style>
	:global(.pg.hero) {
		--bh: min(102svh, 64vw);
		--r: min(15svh, 13vw);
		--g: 10svh;
		--sx: 37vw;
		--up: calc(var(--r) * 0.45);
		display: flex;
		flex-direction: column;
		padding-top: 72px;
	}

	h1 {
		position: relative;
		z-index: 2;
		max-width: 9.2em;
		text-wrap: balance;
		margin-top: clamp(18px, 9svh, 82px);
		font-size: clamp(38px, 5.2vw, 76px);
		font-weight: 600;
		line-height: 1.02;
		letter-spacing: -0.025em;
	}

	.big {
		position: relative;
		z-index: 2;
		max-width: 24em;
		margin-top: 1.4em;
	}

	/* The site as it is in a call, like the menu's list. */
	.yours {
		--quiet: rgb(from var(--dark) r g b / 0.66);
		--near: var(--dark);
		--fill: var(--dark);
		--on-fill: var(--ink);
		position: relative;
		z-index: 2;
		width: min(100%, 440px);
		margin-top: 1.4em;
		padding: 10px 6px 6px;
		border-radius: var(--corner-large);
		background: var(--ink);
		font-size: 15px;
		font-weight: 450;
	}

	.yours h2 {
		max-width: none;
		margin: 0 10px 4px;
		font: inherit;
		font-weight: 650;
		letter-spacing: 0;
	}

	.more {
		position: absolute;
		top: 10px;
		right: 16px;
		color: var(--quiet);
	}

	.acts {
		position: relative;
		z-index: 2;
		display: flex;
		flex-wrap: wrap;
		gap: 12px;
		margin-top: 32px;
	}

	.rise {
		--ice: #eaf3fb;
		--top: #fff;
		--side: #3d7fb8;
		position: absolute;
		right: 3.75vw;
		bottom: calc(var(--bh) * -0.2);
		z-index: 1;
		height: var(--bh);
	}

	.rise:active :global(svg) {
		transform: scale(1.03, 0.97);
	}

	@media (max-height: 649px) and (min-width: 761px) {
		:global(.pg.hero) {
			--bh: min(87svh, 54vw);
		}

		h1 {
			margin-top: 20px;
		}
	}

	@media (max-width: 760px) {
		:global(.pg.hero) {
			--bh: min(54svh, 125vw);
			--r: 15vw;
			--sx: 80vw;
			/* Room for as much of the block as shows, however much there is to read. */
			padding-bottom: calc(var(--bh) * 0.7 + 12px);
		}

		h1 {
			margin-top: 3svh;
		}

		.big {
			margin-top: 1.1em;
		}

		.acts {
			flex-direction: column;
			margin-top: 24px;
		}

		.acts :global(.btn) {
			justify-content: center;
		}

		.rise {
			left: 5vw;
			right: auto;
			bottom: calc(var(--bh) * -0.3);
		}
	}

	@media (prefers-reduced-motion: no-preference) {
		.rise :global(svg) {
			animation: up 0.8s var(--spring) both;
		}

		.rise :global(.hat g) {
			animation: land 0.55s 0.42s cubic-bezier(0.3, 1.5, 0.5, 1) backwards;
		}

		:global(.hero .sunset i) {
			animation: rise 0.9s var(--ease) both;
		}

		:global(.hero .sunset .b2) {
			animation-delay: 0.06s;
		}

		:global(.hero .sunset .b3) {
			animation-delay: 0.12s;
		}

		:global(.hero .sunset .gr) {
			animation-delay: 0.18s;
		}

		:global(.hero .sunset .sun) {
			animation: rise 1.1s var(--spring) 0.5s both;
		}

		@keyframes up {
			from {
				translate: 0 115%;
			}
		}

		@keyframes rise {
			from {
				translate: 0 40svh;
			}
		}

		@keyframes land {
			from {
				transform: translateY(-260px);
				opacity: 0;
			}

			30% {
				opacity: 1;
			}
		}
	}
</style>
