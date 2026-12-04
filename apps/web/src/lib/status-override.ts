import type { ApiErr } from '#lib/api';

// Plain-language wording for a failed manual status set/clear (roadmap 4.4
// step 3), mirroring taskWriteErrorMessage's mappings. A 404 is deliberately
// not mapped here: the entity being gone is the page's not-found state, which
// the control triggers through onmissing() instead of showing a message.
export function statusOverrideErrorMessage(err: ApiErr): string {
	if (err.status === 0) return "We couldn't reach the server. Check your connection and try again.";
	if (err.status === 400) {
		// The server's own message for an unknown status string goes verbatim.
		return err.message || 'Something went wrong changing the status. Please try again.';
	}
	if (err.status === 403) return "You don't have permission to change the status.";
	if (err.status === 429) {
		const mins = err.retryAfter ? Math.max(1, Math.ceil(err.retryAfter / 60)) : null;
		return mins !== null
			? `Too many attempts. Try again in ${mins} minute${mins > 1 ? 's' : ''}.`
			: 'Too many requests. Please wait a moment and try again.';
	}
	return 'Something went wrong changing the status. Please try again.';
}
