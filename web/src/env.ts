import { defineEnvVars } from '@sveltejs/kit/env';

export const variables = defineEnvVars({
	/** Where browsers and the app reach LiveKit, such as wss://call.example.com. */
	LIVEKIT_URL: {},
	/** Optional private RoomService endpoint, never sent to a client. */
	LIVEKIT_INTERNAL_URL: { schema: (value: string | undefined) => value || undefined },
	LIVEKIT_API_KEY: {},
	LIVEKIT_API_SECRET: {}
});
