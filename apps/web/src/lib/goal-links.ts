import type { ApiErr } from '#lib/api';

// The linked-milestones panel's failure wordings (roadmap 4.4 step 5),
// colocated so they cannot drift — the role task-relations.ts plays for the
// relations panel. A 404 with code goal_not_found is not this mapper's to
// word: the caller routes it to the page's not-found state (the server checks
// the goal first). Codes come from server/interface/src/error.rs.
export function goalLinkErrorMessage(err: ApiErr, action: 'link' | 'unlink'): string {
	const generic =
		action === 'link'
			? 'Something went wrong linking the milestone. Please try again.'
			: 'Something went wrong unlinking the milestone. Please try again.';
	if (err.status === 0) return "We couldn't reach the server. Check your connection and try again.";
	if (err.status === 403) return "You don't have permission to edit goals.";
	if (err.status === 404) return 'That milestone no longer exists.';
	if (err.status === 429) {
		const mins = err.retryAfter ? Math.max(1, Math.ceil(err.retryAfter / 60)) : null;
		return mins !== null
			? `Too many attempts. Try again in ${mins} minute${mins > 1 ? 's' : ''}.`
			: 'Too many requests. Please wait a moment and try again.';
	}
	return generic;
}
