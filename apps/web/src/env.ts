import { defineEnvVars } from '@sveltejs/kit/env';

export const variables = defineEnvVars({
	// optional: apiBase() in #lib/server/api falls back in dev and throws its
	// own message in production when unset
	API_INTERNAL_URL: {
		schema: (value) => value ?? undefined
	}
});
