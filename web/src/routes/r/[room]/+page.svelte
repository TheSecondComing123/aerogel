<script lang="ts">
	import again from '@phosphor-icons/core/assets/duotone/arrow-counter-clockwise-duotone.svg?raw';
	import chat from '@phosphor-icons/core/assets/duotone/chat-duotone.svg?raw';
	import share from '@phosphor-icons/core/assets/duotone/monitor-arrow-up-duotone.svg?raw';
	import lock from '@phosphor-icons/core/assets/duotone/lock-simple-duotone.svg?raw';
	import unlock from '@phosphor-icons/core/assets/duotone/lock-simple-open-duotone.svg?raw';
	import mic from '@phosphor-icons/core/assets/duotone/microphone-duotone.svg?raw';
	import micOff from '@phosphor-icons/core/assets/duotone/microphone-slash-duotone.svg?raw';
	import leave from '@phosphor-icons/core/assets/duotone/phone-disconnect-duotone.svg?raw';
	import camera from '@phosphor-icons/core/assets/duotone/video-camera-duotone.svg?raw';
	import cameraOff from '@phosphor-icons/core/assets/duotone/video-camera-slash-duotone.svg?raw';
	import { untrack } from 'svelte';
	import { Call } from '#lib/call.svelte.ts';
	import Chat from '#lib/Chat.svelte';
	import Drawing from '#lib/Drawing.svelte';
	import Front from '#lib/Front.svelte';
	import Icon from '#lib/Icon.svelte';
	import { beside, people, SHOWN, withShare } from '#lib/layout.ts';
	import { keyIn, mine } from '#lib/link.ts';
	import Devices from '#lib/Devices.svelte';
	import Paste from '#lib/Paste.svelte';
	import Start from '#lib/Start.svelte';
	import Tile from '#lib/Tile.svelte';
	import Tools from '#lib/Tools.svelte';
	import type { PageProps } from './$types';

	let { params }: PageProps = $props();

	let hash = $state(location.hash);
	const key = $derived(keyIn(hash));
	// A different link in the same tab is a different call.
	const call = $derived(key ? new Call(params.room, key) : undefined);
	$effect(() => {
		const now = call;
		// Only another link starts over, not what the call goes through.
		if (now?.supported) untrack(() => now.prepare());
		const look = () => now?.findDevices();
		navigator.mediaDevices?.addEventListener('devicechange', look);
		return () => {
			navigator.mediaDevices?.removeEventListener('devicechange', look);
			now?.close();
			chatting = false;
		};
	});

	let chatting = $state(false);
	/** What they are writing. It stays when the chat is closed. */
	let draft = $state('');
	let read = $state(0);
	const unread = $derived((call?.written ?? 0) > read);
	$effect(() => {
		// Emptied with the call, or on show.
		const written = call?.written ?? 0;
		if (chatting || !written) read = written;
		if (call?.stage.at === 'over') {
			chatting = false;
			draft = '';
		}
	});

	let name = $state(localStorage.getItem('name') ?? '');
	let size = $state({ w: 0, h: 0 });
	/** The others in the order they came, then us. */
	const others = $derived(
		Math.min(call?.others.length ?? 0, call?.shown ? beside(size.w, size.h, 1) - 1 : SHOWN)
	);
	const seats = $derived.by(() => {
		const boxes = call?.shown
			? withShare(others + 1, size.w, size.h, 1).slice(1)
			: people(others, size.w, size.h, 1);
		return boxes.map((box, i) => ({ ...box, person: i < others ? call?.others[i] : undefined }));
	});
	const screen = $derived(withShare(seats.length, size.w, size.h, 1)[0]);
	const word = $derived(
		call?.failed ??
			call?.mismatch ??
			(call?.sharing
				? "you're sharing your screen"
				: call?.sharer
					? `${call.sharer.name} is sharing`
					: call?.shut
						? 'locked'
						: '')
	);
	/** Set while the button says the link was copied. */
	let copied = $state<ReturnType<typeof setTimeout>>();
	async function copy() {
		await navigator.clipboard.writeText(location.href);
		clearTimeout(copied);
		copied = setTimeout(() => (copied = undefined), 1500);
	}

	const onMac = navigator.platform.startsWith('Mac') && navigator.maxTouchPoints === 0;
	const inApp = $derived(`aerogel://${location.host}/r/${params.room}${hash}`);

	/** Whether space means something where it was pressed: in a message, or on a button reached by keyboard. */
	function wanted({ target }: KeyboardEvent) {
		if (target instanceof HTMLInputElement) return !!target.value;
		return target instanceof HTMLElement && target.matches('button, a');
	}

	/** A click leaves the keyboard where it was: in the message, or free for space to talk. */
	function stay(event: MouseEvent) {
		if ((event.target as Element).closest('button, a, .tools')) event.preventDefault();
	}

	function focus(element: HTMLElement) {
		element.focus();
	}

	/** Not on a phone, where it would bring up the keyboard. */
	function focusName(input: HTMLInputElement) {
		if (matchMedia('(pointer: fine)').matches) input.focus();
	}

	function press(event: KeyboardEvent) {
		// Held since before the button had the keyboard, so it isn't meant for it.
		if (event.repeat && event.target instanceof HTMLButtonElement) event.preventDefault();
		// macOS keeps the release of space to itself while cmd is held.
		if (event.key === 'Meta') call?.talk(false);
		if (event.code !== 'Space' || call?.stage.at !== 'call') return;
		if (event.metaKey || event.ctrlKey || event.altKey || event.shiftKey) return;
		if (!call.held && wanted(event)) return;
		event.preventDefault();
		if (!event.repeat) call.talk(true);
	}

	function release(event: KeyboardEvent) {
		if (event.code !== 'Space' || call?.stage.at !== 'call') return;
		// A button is pressed when space comes up.
		if (!wanted(event)) event.preventDefault();
		call.talk(false);
	}

	function join(event: SubmitEvent) {
		event.preventDefault();
		localStorage.setItem('name', name.trim());
		call?.join(name.trim());
	}
</script>

<svelte:head><title>aerogel</title></svelte:head>
<svelte:window
	onhashchange={() => (hash = location.hash)}
	onmousedown={stay}
	onkeydown={press}
	onkeyup={release}
	onpagehide={() => call?.park()}
	onfocus={() => call?.look()}
	onblur={() => call?.talk(false)}
/>

{#snippet switches(call: Call)}
	<span class="switch">
	<button type="button" class={{ off: !call.micOn, on: call.held }} disabled={!call.mic} onclick={() => call.toggleMic()}>
		<Icon svg={call.micOn ? mic : micOff} />
		<!-- As wide as its longest word, so the bar holds still when it changes. -->
		<span class="word" data-longest={call.mic && 'unmute'}>
			{!call.mic ? (call.starting ? 'starting' : 'no mic') : !call.micOn ? 'unmute' : call.held ? 'talking' : 'mute'}
		</span>
	</button>
	<Devices {call} label="microphone and speaker" kinds={['audioinput', 'audiooutput']} />
	</span>
	<span class="switch">
	<button
		type="button"
		class={{ off: !call.cameraOn }}
		disabled={!call.camera}
		onclick={() => call.toggleCamera()}
	>
		<Icon svg={call.cameraOn ? camera : cameraOff} />
		{!call.camera ? (call.starting ? 'starting' : 'no camera') : call.cameraOn ? 'stop camera' : 'start camera'}
	</button>
	<Devices {call} label="camera" kinds={['videoinput']} />
	</span>
{/snippet}

{#if !call}
	<Front title="this link is cut off" detail="the end of it is missing, and that part is the key. copy the whole link and paste it here." scene="cut">
		<Paste label="the whole link" />
	</Front>
{:else if !call.supported}
	<Front title="this browser can't join" detail="it can't encrypt calls. try a newer chrome or safari." scene="left">
		<div class="acts">
			<button class="main" onclick={copy}><span class="longest" data-longest="copy link">{copied ? 'copied' : 'copy link'}</span></button>
		</div>
	</Front>
{:else if call.stage.at === 'over'}
	<Front title={call.stage.title} detail={call.stage.detail} scene={call.stage.scene}>
		<div class="acts">
			{#if !call.stage.out}
				<!-- The button that had the focus is gone. -->
				<button class="main rejoin" {@attach focus} aria-describedby="said" onclick={() => call.again()}><Icon svg={again} /> rejoin</button>
			{/if}
			<!-- Our own call is the one we just left. -->
			{#if call.stage.out || mine()?.room !== call.id}<Start main={call.stage.out} />{/if}
		</div>
	</Front>
{:else if call.stage.at === 'call'}
	<main class="call">
		<div class="middle">
		<div class="stage" bind:clientWidth={size.w} bind:clientHeight={size.h}>
			{#if call.shown}
				<div class="place" style:width="{screen.w}px" style:height="{screen.h}px">
					<Tile video={call.shown.track}>
						{#snippet over(w, h)}
							{#key call.shown?.id}
								<Drawing
									{w}
									{h}
									strokes={call.strokes.filter((stroke) => stroke.on === call.shown?.id)}
									draw={(point) => call.draw(point)}
									lift={() => call.lift()}
								/>
							{/key}
						{/snippet}
					</Tile>
					<Tools {call} />
				</div>
			{/if}
			{#each seats as { x, y, w, h, person } (person?.id ?? 'us')}
				<div
					class={['place', { corner: !person && seats.length === 2 && !call.shown }]}
					style:width="{w}px"
					style:height="{h}px"
					style:translate="{x}px {y}px"
				>
					{#if person}
						<Tile
							name={person.name}
							video={person.video}
							muted={person.muted}
							talking={person.talking}
							remove={call.hosting ? () => call.remove(person) : undefined}
						/>
					{:else}
						<Tile
							name="you"
							mirrored
							video={call.cameraOn ? call.camera : undefined}
							muted={!call.micOn}
							talking={call.talking}
						/>
					{/if}
				</div>
			{/each}
			{#if call.stage.back && !call.others.length}
				<div class="alone">
					<div>
						<h1>{call.met ? 'everyone left' : "you're the only one here"}</h1>
						<p>{call.shut ? 'the call is locked, so nobody new can join.' : 'anyone with the link can join.'}</p>
					</div>
					{#if !call.shut}
						<button class="main copy" onclick={copy}><span class="longest" data-longest="copy link">{copied ? 'copied' : 'copy link'}</span></button>
					{/if}
				</div>
			{/if}
		</div>
		{#if chatting}<Chat bind:draft messages={call.messages} ready={call.stage.back} say={(text) => call.say(text)} />{/if}
		</div>
		<div class="bar">
			<!-- Always here, so screen readers notice when it starts to say something. -->
			<span class="note" role="status">{call.stage.back ? word : 'reconnecting'}</span>
			<div class="buttons">
			<span class="hidden" role="status">{unread ? 'new message in the chat' : ''}</span>
			{#if call.silent}
				<button class="main" onclick={() => call.hear()}>turn on sound</button>
			{/if}
			{@render switches(call)}
			{#if call.canShare}
				<button class={{ sharing: call.sharing }} disabled={!!call.sharer && !call.sharing} onclick={() => call.toggleShare()}>
					<Icon svg={share} />
					{call.sharing ? 'stop sharing' : 'share'}
				</button>
			{/if}
			<button class={{ on: chatting }} aria-expanded={chatting} onclick={() => (chatting = !chatting)}>
				<Icon svg={chat} />
				chat
				{#if unread}<span class="dot"></span>{/if}
			</button>
			{#if call.hosting}
				<button onclick={() => call.lock(!call.shut)}>
					<Icon svg={call.shut ? unlock : lock} />
					<span class="longest" data-longest="unlock">{call.shut ? 'unlock' : 'lock'}</span>
				</button>
			{/if}
			<button class="leave" onclick={() => call.leave()}><Icon svg={leave} /> leave</button>
			</div>
			<span class="more">{call.others.length > others ? `+${call.others.length - others} more` : ''}</span>
		</div>
	</main>
{:else}
	<main class="door">
		<h1 role="status">{#if call.crowd}<span>{call.crowd}</span>{/if}</h1>
		<div class="mirror">
			<Tile
				name={name.trim() || 'you'}
				mirrored
				video={call.cameraOn ? call.camera : undefined}
				muted={!call.micOn}
			/>
		</div>
		<div class="switches">{@render switches(call)}</div>
		{#if call.failed ?? call.missing}<p class="quiet" role="status">{call.failed ?? call.missing}</p>{/if}
		<form onsubmit={join}>
			<label for="name">your name</label>
			<div class="row">
				<input id="name" {@attach focusName} bind:value={name} required maxlength="40" pattern=".*\S.*" autocomplete="name" />
				<button class="main" disabled={call.stage.at === 'joining'}>
					<span class="longest" data-longest="joining">{call.stage.at === 'joining' ? 'joining' : 'join'}</span>
				</button>
			</div>
			{#if call.stage.at === 'door' && call.stage.problem}
				<p class="problem" role="alert">{call.stage.problem}</p>
			{/if}
		</form>
		{#if onMac}<p class="quiet">have the app? <a href={inApp}>open it in aerogel</a></p>{/if}
	</main>
{/if}

<style>
	.door {
		min-height: 100dvh;
		width: min(100%, 460px);
		margin: auto;
		padding: 24px;
		display: flex;
		flex-direction: column;
		justify-content: center;
		gap: 10px;
	}

	/* Its line is there before its words. */
	.door h1 {
		min-height: 1.4em;
	}

	.door h1 span {
		display: block;
		transition: opacity 200ms;

		@starting-style {
			opacity: 0;
		}
	}

	.mirror {
		aspect-ratio: 16 / 9;
		overflow: hidden;
		border-radius: 5px;
	}

	.switches {
		display: flex;
		gap: 4px;
		/* Lines the first icon up with the picture. */
		margin-left: -10px;
	}

	.switch {
		display: inline-flex;
	}

	form {
		display: grid;
		gap: 5px;
		margin-top: 8px;
	}

	label,
	.quiet {
		color: var(--quiet);
	}

	.row {
		display: flex;
		gap: 8px;
	}

	input {
		flex: 1;
		min-width: 0;
		padding: 5px 10px;
		border: 1px solid rgb(from var(--ink) r g b / 0.4);
		border-radius: 5px;
		background: none;
	}

	/* On its border, not a second line around it. */
	input:focus-visible {
		outline-offset: -1px;
	}

	/* Safari zooms the page into smaller inputs. */
	@media (pointer: coarse) {
		input {
			font-size: 16px;
		}
	}

	/* A phone on its side: our picture goes beside the rest, or the button would be off the screen. */
	@media (max-height: 460px) and (min-width: 560px) {
		.door {
			width: min(100%, 760px);
			display: grid;
			grid-template-columns: 1fr 1fr;
			align-content: center;
			gap: 6px 24px;
		}

		.mirror {
			grid-area: 1 / 1 / span 5;
			align-self: center;
		}

		.door > :not(.mirror) {
			grid-column: 2;
		}
	}

	.problem {
		color: var(--leave);
	}

	a {
		color: var(--ink);
	}

	.call {
		height: 100dvh;
		display: flex;
		flex-direction: column;
	}

	.middle {
		position: relative;
		display: flex;
		flex: 1;
		min-height: 0;
	}

	.stage {
		position: relative;
		flex: 1;
		min-width: 0;
		overflow: hidden;
	}

	.place {
		position: absolute;
		inset: 0 auto auto 0;
	}

	.place.corner {
		z-index: 1;
		outline: 1px solid var(--base);
	}

	/* Low enough to leave our face alone, and clear of our name. */
	.alone {
		position: absolute;
		inset: auto 12px 44px;
		width: fit-content;
		margin-inline: auto;
		display: flex;
		align-items: center;
		gap: 10px 24px;
		padding: 12px 12px 12px 16px;
		border-radius: 5px;
		background: var(--label);
		transition: opacity 600ms;

		@starting-style {
			opacity: 0;
		}
	}

	.alone h1 {
		font-size: 15px;
	}

	.copy {
		flex: none;
		padding: 7px 14px;
	}

	/* The words get the sides, so the buttons hold still when they change. */
	.bar {
		display: grid;
		grid-template-columns: 1fr auto 1fr;
		align-items: center;
		min-height: 44px;
		padding-bottom: env(safe-area-inset-bottom);
	}

	.buttons {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		justify-content: center;
		gap: 2px 8px;
	}

	.dot {
		width: 6px;
		height: 6px;
		border-radius: 3px;
		background: var(--accent);
	}

	.word,
	.longest {
		display: inline-grid;
		text-align: left;
	}

	.main .longest {
		text-align: center;
	}

	.word::after,
	.longest::after {
		content: attr(data-longest) / '';
		height: 0;
		overflow: hidden;
	}

	.sharing,
	.on {
		color: var(--accent);
	}

	.note,
	.more {
		padding-inline: 10px;
		color: var(--quiet);
	}

	@media (max-width: 800px) {
		.bar {
			grid-template-columns: 1fr;
			text-align: center;
		}

		.note:empty,
		.more:empty {
			display: none;
		}
	}
</style>
