<script lang="ts">
	import { find } from './link.ts';

	let { label }: { label: string } = $props();

	let text = $state('');
	let problem = $state('');

	function open() {
		const found = find(text, location.origin);
		if ('problem' in found) return void (problem = found.problem);
		if (found.url.split('#')[0] !== location.href.split('#')[0]) return location.assign(found.url);
		// Only the end is new, which the browser wouldn't load again.
		location.hash = new URL(found.url).hash;
	}
</script>

<form
	onsubmit={(event) => {
		event.preventDefault();
		open();
	}}
>
	<label for="link">{label}</label>
	<div>
		<input
			id="link"
			bind:value={text}
			required
			placeholder="paste it here"
			autocomplete="off"
			autocapitalize="off"
			spellcheck="false"
			aria-invalid={!!problem}
			aria-describedby="problem"
			oninput={(event: Event & { inputType?: string }) => {
				problem = '';
				// Nobody pastes a link to look at it.
				if (event.inputType === 'insertFromPaste') open();
			}}
		/>
		<button class="second">open</button>
	</div>
	<p id="problem" role="alert">{problem}</p>
</form>

<style>
	form {
		display: grid;
		grid-template-columns: minmax(0, 1fr);
		gap: 6px;
		margin-top: 28px;
	}

	:global(:is(.acts, .ours)) + form {
		padding-top: 22px;
		border-top: 1px solid rgb(from var(--ink) r g b / 0.12);
	}

	label {
		color: var(--quiet);
	}

	div {
		display: flex;
		gap: 8px;
	}

	input {
		flex: 1;
		min-width: 0;
		min-height: var(--high-large);
		padding: 5px 10px;
		border: 1px solid rgb(from var(--ink) r g b / 0.4);
		border-radius: var(--corner);
		background: none;
	}

	input::placeholder {
		color: var(--quiet);
	}

	input[aria-invalid='true'] {
		border-color: var(--leave);
		outline-color: var(--leave);
	}

	/* Its two lines are always there, so nothing moves when it has something to say. */
	p {
		min-height: 2.8em;
		color: var(--leave);
		font-size: 13px;
		text-wrap: pretty;
	}

	/* Safari zooms the page into smaller inputs. */
	@media (pointer: coarse) {
		input {
			font-size: 16px;
		}
	}

	@media (max-height: 460px) {
		form {
			margin-top: 14px;
		}

		:global(:is(.acts, .ours)) + form {
			padding-top: 12px;
		}
	}
</style>
