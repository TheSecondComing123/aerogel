import { defineEnvVars } from '@sveltejs/kit/env';

export const variables = defineEnvVars({
	/** Where browsers and the app reach LiveKit, such as wss://call.example.com. */
	LIVEKIT_URL: {},
	LIVEKIT_API_KEY: {},
	LIVEKIT_API_SECRET: {}
});
