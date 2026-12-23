<script lang="ts">
	import down from '@phosphor-icons/core/assets/duotone/download-simple-duotone.svg?raw';
	import github from '@phosphor-icons/core/assets/duotone/github-logo-duotone.svg?raw';
	import camera from '@phosphor-icons/core/assets/duotone/video-camera-duotone.svg?raw';
	import Icon from '#lib/Icon.svelte';
	import { start } from '#lib/link.ts';
	import { DOWNLOAD, GITHUB } from './links.ts';
	import Person from './Person.svelte';
	import Sunset from './Sunset.svelte';
</script>

<h2>go on, call someone.</h2>
<p class="big">it's free, it's open source, and there's nothing to sign up for.</p>
<div class="go">
	<button class="btn" onclick={start}><Icon svg={camera} />start a call</button>
	<a class="btn line" href={DOWNLOAD}><Icon svg={down} />download for mac</a>
	<p><a class="quiet" href={GITHUB}><Icon svg={github} />github</a><span>made by one person</span></p>
</div>
<Sunset />
<!-- The four of them, and the sun going down. -->
<div class="row">
	<Person who="ben" look={[0.8, -0.7]} pop s={0.62} i={0} />
	<Person who="ana" hat look={[0.6, -0.8]} pop s={1} i={1} />
	<i></i>
	<Person who="priya" say="again tomorrow?" look={[-0.6, -0.8]} pop s={0.7} i={2} />
	<Person who="you" look={[-0.8, -0.7]} pop s={0.56} i={3} />
</div>

<style>
	:global(.pg.end) {
		--g: max(25svh, 236px);
		--r: min(13svh, 11vw);
		--up: calc(var(--r) * 0.5);
		--ground: var(--dark);
		--btn: var(--ink);
		--on-btn: var(--dark);
		--u: min(44svh, 25vw);
		display: flex;
		/* Room for the tallest of them, hat and all, and for the sky. */
		padding-bottom: max(var(--u) * 1.37 + 16px, var(--g) + 22svh);
		flex-direction: column;
		background: var(--base);
		color: var(--ink);
	}

	:global(.end .sun) {
		transition:
			translate 2.8s cubic-bezier(0.4, 0, 0.6, 1) 0.6s,
			background-color 0.6s;
	}

	:global(.end.on .sun) {
		translate: 0 52%;
	}

	h2,
	.big {
		position: relative;
		z-index: 1;
	}

	.row {
		position: absolute;
		left: 0;
		right: 0;
		bottom: 0;
		z-index: 1;
		display: flex;
		justify-content: space-evenly;
		align-items: flex-end;
	}

	/* Where the buttons are. */
	.row i {
		width: clamp(270px, 24vw, 320px);
		height: 1px;
	}

	.go {
		position: absolute;
		left: 50%;
		bottom: clamp(18px, 3svh, 30px);
		z-index: 2;
		display: grid;
		gap: 12px;
		justify-items: stretch;
		translate: -50% 0;
		text-align: center;
	}

	.go :global(.btn) {
		justify-content: center;
	}

	.go p {
		display: flex;
		gap: 14px;
		align-items: center;
		justify-content: center;
		font-size: 15px;
		white-space: nowrap;
	}

	@media (max-width: 760px) {
		:global(.pg.end) {
			--g: 14svh;
			--r: 13vw;
			--u: 36vw;
			min-height: max(100svh, 760px);
		}

		.go {
			position: relative;
			left: 0;
			bottom: 0;
			margin-top: 24px;
			translate: none;
			text-align: left;
		}

		.go p {
			justify-content: flex-start;
		}

		.row i {
			display: none;
		}
	}
</style>
