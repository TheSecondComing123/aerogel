<script lang="ts">
	import { onMount, setContext } from 'svelte';
	import Draw from '#lib/land/Draw.svelte';
	import End from '#lib/land/End.svelte';
	import Guests from '#lib/land/Guests.svelte';
	import Hero from '#lib/land/Hero.svelte';
	import Meet from '#lib/land/Meet.svelte';
	import Name from '#lib/land/Name.svelte';
	import Nav from '#lib/land/Nav.svelte';
	import Page from '#lib/land/Page.svelte';
	import { Book } from '#lib/land/pages.svelte.ts';
	import Person from '#lib/land/Person.svelte';
	import Pile from '#lib/land/Pile.svelte';
	import Record from '#lib/land/Record.svelte';
	import Spaces from '#lib/land/Spaces.svelte';
	import { THEMES } from '#lib/land/themes.ts';
	import Themes from '#lib/land/Themes.svelte';

	const book = new Book();
	setContext('book', book);
	onMount(() => book.open());

	// The theme is the page's own, to try one on. Nothing is kept.
	const colors = $derived(Object.entries(THEMES[book.theme]).map(([name, color]) => `--${name}:${color}`).join(';'));
	$effect(() => {
		// What shows past the ends of the page when it is pulled.
		document.documentElement.style.background = THEMES[book.theme].you;
		return () => (document.documentElement.style.background = '');
	});
</script>

<svelte:head><title>aerogel: the world's fastest and lightest video call platform</title></svelte:head>

<div class={['land', { js: book.ready }]} style={colors}>
	<a class="skip" href="#main">skip to the page</a>
	<Nav />
	<main id="main" tabindex="-1">
		<Page class="hero" at="top"><Hero /></Page>
		<Page class="scene link" at="guests" surface="coral"><Guests /></Page>
		<Page class="meet" at="meetings" surface="dark" night><Meet /></Page>
		<Page class="scene name" surface="ana"><Name /></Page>
		<Page class="draw" at="drawing" surface="priya"><Draw /></Page>
		<Page class="scene spaces" at="spaces" surface="ben"><Spaces /></Page>
		<Page class="pile-up" at="size" surface="paper"><Pile /></Page>
		<Page class="scene private" at="privacy">
			<h2>nobody else can listen. not even us.</h2>
			<p class="big">every call has to pass through a computer in the middle, called a server. ours can't see or hear your call. only the people in it can. and there's no account, so there's no profile of you.</p>
			<!-- The server stands between them, with no eyes. -->
			<div class="cast">
				<Person who="ana" hat say="can it hear us?" look={[0.9, 0.1]} pop s={0.95} i={0} />
				<Person who="base" eyes={false} pop s={0.8} i={1}><text x="228" y="760" font-size="104" font-weight="650">server</text></Person>
				<Person who="ben" say="nope. it just passes the call along." look={[-0.9, 0.1]} pop s={0.8} i={2} right />
			</div>
		</Page>
		<Page class="scene record" surface="ana"><Record /></Page>
		<Page class="themes" at="themes" surface="base" night><Themes /></Page>
		<Page class="end" surface="base" night><End /></Page>
	</main>
</div>

<style>
	.land {
		--x: clamp(20px, 5vw, 72px);
		--ease: cubic-bezier(0.23, 1, 0.32, 1);
		--spring: cubic-bezier(0.3, 1.4, 0.5, 1);
		--move: cubic-bezier(0.45, 0.05, 0.15, 1);
		overflow-x: clip;
		background: var(--you);
		color: var(--dark);
		font:
			450 17px/1.4 'Aerogel Sans',
			system-ui,
			sans-serif;
		-webkit-font-smoothing: antialiased;
	}

	.skip {
		position: fixed;
		z-index: 21;
		top: 10px;
		left: var(--x);
		padding: 10px 16px;
		background: var(--dark);
		color: var(--ink);
		transform: translateY(-150%);
	}

	.skip:focus {
		transform: none;
	}

	.land :global(:focus-visible) {
		outline-color: currentColor;
		outline-offset: 3px;
	}

	/* What every page is written with. Three sizes, always in this order: what it is, why you'd
	   want it, and what the blocks say about it. */
	:global {
		html:has(.land) {
			-webkit-text-size-adjust: 100%;
		}

		:where(.land) {
			a {
				color: inherit;
			}

			h2,
			h3 {
				margin: 0;
			}

			h2 {
				max-width: 13em;
				font-size: clamp(38px, 5vw, 72px);
				font-weight: 600;
				line-height: 1.02;
				letter-spacing: -0.025em;
				text-wrap: balance;
			}

			.big {
				max-width: 27em;
				margin-top: 1em;
				font-size: clamp(18px, 1.6vw, 23px);
				line-height: 1.38;
				text-wrap: pretty;
			}

			.note {
				max-width: 34em;
				margin-top: 1.2em;
				font-size: 15px;
			}

			svg path {
				transition: fill 0.6s;
			}

			.quiet {
				display: inline-flex;
				align-items: center;
				gap: 7px;
				padding: 8px 2px;
				font-size: 15px;
				font-weight: 500;
				text-decoration: none;
			}

			.quiet:hover {
				text-decoration: underline;
				text-underline-offset: 4px;
			}

			/* The blocks, standing at the bottom of a page. */
			.cast {
				--u: min(44svh, max(32vw, 200px));
				display: flex;
				align-items: flex-end;
				justify-content: flex-end;
				gap: clamp(8px, 2vw, 28px);
				margin-top: auto;
				/* Room for what they say. */
				padding-top: 116px;
			}
		}

		/* A button is --btn with --on-btn written on it, which a dark page turns around. */
		.land .btn {
			display: inline-flex;
			align-items: center;
			gap: 10px;
			padding: 15px 24px;
			border-radius: var(--corner);
			background: var(--btn, var(--dark));
			color: var(--on-btn, var(--ink));
			font-size: 17px;
			font-weight: 650;
			text-decoration: none;
			white-space: nowrap;
			transition:
				background-color 0.2s var(--ease),
				scale 0.12s var(--ease);
		}

		.land .btn:is(:hover, :active) {
			background: color-mix(in srgb, var(--btn, var(--dark)) 84%, var(--on-btn, var(--ink)));
		}

		.land .btn.line {
			background: none;
			box-shadow: inset 0 0 0 1.5px var(--btn, var(--dark));
			color: var(--btn, var(--dark));
			font-weight: 550;
		}

		.land .btn.line:hover {
			background: color-mix(in srgb, var(--btn, var(--dark)) 10%, transparent);
		}

		/* One thing to press, and what it does. */
		.land .copy {
			display: flex;
			align-items: center;
			gap: 12px;
			width: min(100%, 520px);
			margin-top: 28px;
			padding: 6px 6px 6px 18px;
			border-radius: var(--corner);
			background: var(--ink);
			font-size: clamp(17px, 1.4vw, 20px);
			font-weight: 550;
		}

		.land .copy span + span {
			flex: 1;
		}

		.land .copy button {
			padding: 12px 18px;
			color: var(--ink);
			font-size: 17px;
			font-weight: 650;
		}

		.land .copy button,
		.land .copy button:is(:hover, :active) {
			background: var(--dark);
		}

		@media (max-width: 359px) {
			.land .copy {
				gap: 8px;
				padding-left: 12px;
			}

			.land .copy button {
				padding: 12px 10px;
				font-size: 15px;
			}
		}

		@media (prefers-reduced-motion: no-preference) {
			html:has(.land) {
				scroll-behavior: smooth;
			}
		}

		@media (prefers-reduced-motion: reduce) {
			.land :is(*, *::before, *::after) {
				transition-duration: 0s !important;
				transition-delay: 0s !important;
				animation: none !important;
			}
		}
	}

	:global(.pg.scene) {
		display: flex;
		flex-direction: column;
		padding-bottom: 0;
	}


	:global(.pg.private) .cast {
		--u: min(40svh, 24vw);
		justify-content: center;
		gap: clamp(12px, 7vw, 110px);
	}

	text {
		fill: var(--ink);
	}

	@media (max-width: 760px) {
		:global(.pg.private) .cast {
			/* As wide as the page, each in front of the side of the one before. */
			--u: min(44svh, 50vw);
			--bub: 140px;
			gap: 0;
			padding-top: 156px;
		}

		:global(.pg.private .cast > * + *) {
			margin-left: -8vw;
		}
	}
</style>
