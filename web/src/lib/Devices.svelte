<script lang="ts">
	import caret from '@phosphor-icons/core/assets/bold/caret-up-bold.svg?raw';
	import check from '@phosphor-icons/core/assets/bold/check-bold.svg?raw';
	import type { Call } from './call.svelte.ts';
	import Icon from './Icon.svelte';

	const NAMES = { audioinput: 'microphone', audiooutput: 'speaker', videoinput: 'camera' };

	const SOUNDS = [
		{ name: 'voice', about: 'clears up noise and echo. best for talking.', original: false },
		{ name: 'original sound', about: 'nothing is changed, so a piano sounds like one. use headphones.', original: true }
	];

	type Props = { call: Call; label: string; kinds: MediaDeviceKind[] };
	let { call, label, kinds }: Props = $props();

	const lists = $derived(
		kinds.map((kind) => call.devices.filter((device) => device.kind === kind)).filter((list) => list.length)
	);

	const id = $props.id();
	let button = $state<HTMLElement>();
	let menu = $state<HTMLElement>();
	function place(event: ToggleEvent) {
		if (event.newState !== 'open') return;
		const { left, top } = button!.getBoundingClientRect();
		menu!.style.setProperty('--left', `${left}px`);
		menu!.style.setProperty('--room', `${top - 4}px`);
	}

	/** Without the numbers USB devices come with. */
	const nameOf = (device: MediaDeviceInfo) => device.label.replace(/ \([\da-f]{4}:[\da-f]{4}\)$/, '');
	/** The browser's own default, until one is picked. */
	const isUsed = ({ kind, deviceId }: MediaDeviceInfo) => deviceId === (call.used[kind] ?? 'default');
</script>

{#if lists.length}
	<button type="button" class="arrow" bind:this={button} popovertarget={id} aria-label="choose {label}"><Icon svg={caret} /></button>
	<div {id} class="menu" popover bind:this={menu} onbeforetoggle={place}>
		{#each lists as list (list[0].kind)}
			<div role="group" aria-label={NAMES[list[0].kind]}>
				{#if lists.length > 1}<p aria-hidden="true">{NAMES[list[0].kind]}</p>{/if}
				{#each list as device (device.deviceId)}
					<button
						type="button"
						aria-pressed={isUsed(device)}
						onclick={() => {
							menu?.hidePopover();
							call.change(device);
						}}
					>
						<span class="check">{#if isUsed(device)}<Icon svg={check} />{/if}</span>
						<span class="text">{nameOf(device)}</span>
					</button>
				{/each}
			</div>
			{#if list[0].kind === 'audioinput'}
				<div role="group" aria-label="how you sound">
					<p aria-hidden="true">how you sound</p>
					{#each SOUNDS as { name, about, original } (name)}
						<button
							type="button"
							class="sound"
							aria-pressed={!!call.used.original === original}
							onclick={() => {
								menu?.hidePopover();
								call.soundAs(original);
							}}
						>
							<span class="check">{#if !!call.used.original === original}<Icon svg={check} />{/if}</span>
							<span>{name}<small>{about}</small></span>
						</button>
					{/each}
				</div>
			{/if}
		{/each}
	</div>
{/if}

<style>
	.arrow {
		margin-left: -5px;
		padding-inline: 5px;
		font-size: 0.85em;
	}

	/* Over its arrow, and never off the screen. */
	.menu {
		--wide: min(320px, 100vw - 16px);
		inset: auto auto calc(100dvh - var(--room)) clamp(8px, var(--left), 100vw - var(--wide) - 8px);
		max-width: var(--wide);
		max-height: calc(var(--room) - 8px);
		overflow-y: auto;
	}

	div + div {
		margin-top: 4px;
		padding-top: 4px;
		border-top: 1px solid rgb(from var(--ink) r g b / 0.14);
	}

	.menu button {
		width: 100%;
		justify-content: start;
		gap: 8px;
		padding: 5px 14px 5px 8px;
	}

	p {
		padding: 3px 8px 0;
		color: var(--quiet);
	}

	.check {
		display: inline-flex;
		flex: none;
		width: 1em;
	}

	.menu .sound {
		align-items: start;
		text-align: start;
		white-space: normal;
	}

	.sound .check {
		margin-top: 0.3em;
	}

	small {
		display: block;
		font-size: inherit;
		color: var(--quiet);
	}

	.text {
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
</style>
