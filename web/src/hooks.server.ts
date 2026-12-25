import { building, dev } from '$app/env';
import { LIVEKIT_URL } from '$app/env/private';
import { error } from '@sveltejs/kit';
import type { Handle, ServerInit } from '@sveltejs/kit/hooks';
import { recoverGuards } from '#lib/guard.ts';
import { limiter, network } from '#lib/limit.ts';

// A school can share one address, so not too few. Whoever waits to be let in asks thrice a minute.
const tooMany = limiter(60, 60_000);
// Apart, so that people looking who is there, or a busy host, don't keep others from joining.
const tooCurious = limiter(120, 60_000);

/** What a search or a pasted link says we are: the front page, and a call. */
const FRONT =
	'a mac app for video calls that opens in a blink and is a fourteenth the size of zoom. your friends join from a link, with nothing to install.';
const CALL = 'a video call. open the link to join.';

export const init: ServerInit = () => {
	if (!building && !dev) void recoverGuards();
};

export const handle: Handle = async ({ event, resolve }) => {
	const path = event.url.pathname;
	const front = event.route.id === '/';
	const full = path.startsWith('/api/token') ? tooMany : tooCurious;
	if (!dev && path.startsWith('/api/') && full(network(event.getClientAddress())))
		error(429, 'too many people at once. try again in a minute.');
	const response = await resolve(event, {
		// The font too, or the page is drawn once without it.
		preload: ({ type, path }) => type !== 'font' || path.includes('aerogel-sans'),
		// Previews want the whole address of their picture.
		transformPageChunk: ({ html }) =>
			html
				.replaceAll('%origin%', event.url.origin)
				.replaceAll('%about%', front ? FRONT : CALL)
				// Nobody should find a call by searching.
				.replaceAll('%robots%', front ? 'all' : 'noindex')
	});
	response.headers.set('referrer-policy', 'no-referrer');
	// Only known when it runs, and vite.config.ts is read when it's built.
	const policy = response.headers.get('content-security-policy');
	if (policy) {
		const livekit = `${LIVEKIT_URL} ${LIVEKIT_URL.replace(/^ws/, 'http')}`;
		response.headers.set(
			'content-security-policy',
			policy.replace("connect-src 'self'", `connect-src 'self' ${livekit}`)
		);
	}
	return response;
};
