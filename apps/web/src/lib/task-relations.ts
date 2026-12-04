import type { ApiErr } from '#lib/api';

// The relations panel's labels and failure wordings, colocated so they cannot
// drift — the same role task-form.ts plays for task writes.

/** The add-form choices, phrased from the task being viewed. The empty entry
 *  is the Select's placeholder (an empty value means "not chosen yet"). */
export const RELATION_TYPE_OPTIONS = [
	{ value: '', label: 'Choose how they relate…' },
	{ value: 'blocks', label: 'This task blocks…' },
	{ value: 'blocked_by', label: 'This task is blocked by…' },
	{ value: 'relates_to', label: 'This task relates to…' }
];

/**
 * One plain-language message for a failed relation request (add or remove),
 * never a raw code. The 404 noun differs per flow — the task on add, the
 * relation on remove — so the caller supplies it. Codes come from
 * server/interface/src/error.rs: self_relation (400), relation_exists and
 * reverse_relation_exists (409), relation_not_found (404).
 */
export function relationErrorMessage(
	err: ApiErr,
	{ notFound, permission, generic }: { notFound: string; permission: string; generic: string }
): string {
	if (err.status === 0) return "We couldn't reach the server. Check your connection and try again.";
	if (err.status === 400) {
		if (err.code === 'self_relation') return "A task can't be related to itself.";
		return err.message || generic;
	}
	if (err.status === 403) return permission;
	if (err.status === 404) return notFound;
	if (err.status === 409) {
		if (err.code === 'relation_exists') return 'Those two tasks are already related that way.';
		if (err.code === 'reverse_relation_exists')
			return 'The opposite blocking relation already exists between these tasks. Remove it first.';
		return generic;
	}
	if (err.status === 429) {
		const mins = err.retryAfter ? Math.max(1, Math.ceil(err.retryAfter / 60)) : null;
		return mins !== null
			? `Too many attempts. Try again in ${mins} minute${mins > 1 ? 's' : ''}.`
			: 'Too many requests. Please wait a moment and try again.';
	}
	return generic;
}
