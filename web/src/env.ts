import { defineEnvVars } from '@sveltejs/kit/env';

const most = (value: string | undefined) => {
	if (!value) return;
	if (!/^\d+$/.test(value)) throw new Error(`a limit is a whole number, not "${value}"`);
	return Number(value);
};

export const variables = defineEnvVars({
	/** Where browsers and the app reach LiveKit, such as wss://call.example.com. */
	LIVEKIT_URL: {},
	/** Optional private RoomService endpoint, never sent to a client. */
	LIVEKIT_INTERNAL_URL: { schema: (value: string | undefined) => value || undefined },
	LIVEKIT_API_KEY: {},
	LIVEKIT_API_SECRET: {},
	/** How many calls there can be at once. With 0 no new ones start, and those that run go on. */
	MAX_CALLS: { schema: most },
	/** How many people there can be in all calls together. */
	MAX_PEOPLE: { schema: most }
});
