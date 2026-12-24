import assert from 'node:assert/strict';
import { EventEmitter } from 'node:events';
import { test } from 'node:test';
import { RemoteTrackPublication, Track, TrackEvent, type RemoteTrack } from 'livekit-client';
import { settledRoomUpdate, Speakers, visiblePicture } from './room-events.ts';

// The pinned SDK's real publication state machine; the media primitives are
// fakes (no device, connection, or external service).
function publication(kind = Track.Kind.Video) {
	const info = {
		sid: 'TR_test', name: 'fixture', source: kind === Track.Kind.Video ? 3 : 2,
		muted: false, encryption: 1, type: kind === Track.Kind.Video ? 1 : 0
	};
	return new RemoteTrackPublication(kind, info as ConstructorParameters<typeof RemoteTrackPublication>[1], true);
}

function fakeElement() {
	let parent: Set<HTMLMediaElement> | undefined;
	const element = {
		get parentElement() { return parent; },
		putIn(set: Set<HTMLMediaElement>) { parent = set; set.add(element as unknown as HTMLMediaElement); },
		remove() { parent?.delete(element as unknown as HTMLMediaElement); parent = undefined; }
	};
	return element as unknown as HTMLMediaElement;
}

function fakeTrack(kind = Track.Kind.Video) {
	const attachments: HTMLMediaElement[] = [];
	const track = Object.assign(new EventEmitter(), {
		kind, attachedElements: attachments, attachCalls: 0,
		attach() { this.attachCalls++; const el = fakeElement(); attachments.push(el); return el; },
		detach(element?: HTMLMediaElement) {
			if (!element) return attachments.splice(0);
			const i = attachments.indexOf(element);
			if (i !== -1) attachments.splice(i, 1);
			return element;
		},
		stopMonitor() {}, setMuted() {}
	});
	return track as unknown as RemoteTrack & { attachCalls: number };
}

function container() {
	const children = new Set<HTMLMediaElement>();
	return {
		children,
		element: { append(el: HTMLMediaElement) { (el as unknown as { putIn(set: Set<HTMLMediaElement>): void }).putIn(children); } } as unknown as HTMLElement
	};
}

const settled = () => new Promise<void>((resolve) => queueMicrotask(resolve));

test('pinned SDK emits Unsubscribed before clearing the last screen; settled update sees no stale track', async () => {
	const pub = publication(), old = fakeTrack();
	pub.setTrack(old);
	let immediate: Track | undefined, rendered: Track | undefined = old;
	const look = settledRoomUpdate(() => true, () => rendered = visiblePicture(pub));
	pub.on(TrackEvent.Unsubscribed, () => {
		immediate = pub.track; // exactly what main's old synchronous #look would read
		look();
	});
	pub.setTrack(undefined);
	assert.equal(immediate, old, 'reproduces stale publication handle in SDK unsubscribe callback');
	await settled();
	assert.equal(rendered, undefined, 'no subsequent SDK event is needed to remove stale video');
});

test('SDK replacement and synchronous room event bursts produce one final DOM projection', async () => {
	const pub = publication(), old = fakeTrack(), next = fakeTrack();
	pub.setTrack(old);
	let projections = 0, rendered: Track | undefined;
	const look = settledRoomUpdate(() => true, () => { projections++; rendered = visiblePicture(pub); });
	pub.on(TrackEvent.Unsubscribed, look);
	pub.on(TrackEvent.Subscribed, look);
	pub.setTrack(next); // SDK synchronously emits both events
	for (let i = 0; i < 100; i++) look();
	await settled();
	assert.equal(projections, 1);
	assert.equal(rendered, next);
	look();
	await settled();
	assert.equal(projections, 2, 'future event stacks still update');
});

test('queued and late callbacks cannot project a retired room over its replacement', async () => {
	const a = {}, b = {};
	let current = a;
	const seen: object[] = [];
	const first = settledRoomUpdate(() => current === a, () => seen.push(a));
	const second = settledRoomUpdate(() => current === b, () => seen.push(b));
	first();
	current = b;
	second();
	first();
	await settled();
	assert.deepEqual(seen, [b]);
});

test('desired unsubscribe hides the old SDK picture immediately even before its track is cleared', () => {
	const pub = publication(), track = fakeTrack();
	pub.setTrack(track);
	assert.equal(visiblePicture(pub), track);
	pub.setSubscribed(false);
	assert.equal(pub.track, track, 'SDK may retain the handle while unsubscribe is in flight');
	assert.equal(visiblePicture(pub), undefined);
	pub.setSubscribed(true);
	assert.equal(visiblePicture(pub), track);
	assert.equal(visiblePicture({ ...pub, isEncrypted: false, isSubscribed: true, isMuted: false, track }), undefined);
	assert.equal(visiblePicture({ ...pub, isEncrypted: true, isSubscribed: true, isMuted: true, track }), undefined);
});

test('reproduces old audio node leak across pinned SDK unsubscribe event', () => {
	const where = container(), pub = publication(Track.Kind.Audio), track = fakeTrack(Track.Kind.Audio);
	pub.setTrack(track);
	where.element.append(track.attach());
	pub.on(TrackEvent.Unsubscribed, (old) => {
		// Main previously detached again, then removed only those returned elements.
		for (const element of old.detach()) element.remove();
	});
	pub.setTrack(undefined);
	assert.equal(track.attachedElements.length, 0);
	assert.equal(where.children.size, 1, 'old app-owned audio element stays parented despite SDK detach');
});

test('owned audio cleanup is bounded across 100 SDK replacement/stop cycles and duplicate updates', () => {
	const where = container(), pub = publication(Track.Kind.Audio), speakers = new Speakers(where.element);
	pub.on(TrackEvent.Subscribed, (track) => speakers.sync(new Set([track])));
	pub.on(TrackEvent.Unsubscribed, (track) => speakers.remove(track));
	let track = fakeTrack(Track.Kind.Audio);
	for (let i = 0; i < 100; i++) {
		pub.setTrack(track);
		for (let j = 0; j < 10; j++) speakers.sync(new Set([track]));
		assert.equal(track.attachCalls, 1, 'speaker activity must not reattach');
		assert.equal(where.children.size, 1);
		const next = fakeTrack(Track.Kind.Audio);
		pub.setTrack(next); // SDK already detached prior to its unsubscribe event.
		assert.equal(where.children.size, 1);
		assert.equal(next.attachCalls, 1);
		pub.setTrack(undefined);
		assert.equal(where.children.size, 0);
		track = fakeTrack(Track.Kind.Audio);
	}
	pub.setTrack(track);
	speakers.clear(); // handles close before SDK's async disconnect notification.
	assert.equal(where.children.size, 0);
	assert.equal(track.attachedElements.length, 0);
	pub.setTrack(undefined); // late event is harmless
	assert.equal(where.children.size, 0);
});
