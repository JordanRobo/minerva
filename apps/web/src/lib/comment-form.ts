import type { ApiErr } from '$lib/api';

// The comments panel's rules and failure wordings, colocated so they cannot
// drift — the same role task-relations.ts plays for relation writes.

/** The server trims to 1–4000 characters; count Unicode code points, not
 *  UTF-16 units, so an emoji counts as one. */
export const COMMENT_MAX = 4000;

export function commentValidationError(text: string): string | null {
	const t = text.trim();
	if (t === '') return 'Write a comment first.';
	if ([...t].length > COMMENT_MAX) return `Keep the comment under ${COMMENT_MAX} characters.`;
	return null;
}

/**
 * One plain-language message for a failed comment request (add, edit or
 * delete), never a raw code. Codes come from server/interface/src/error.rs:
 * comment_not_found (404); the other 404 is task_not_found, whose noun the
 * caller supplies. A 400 (blank / over-long body) keeps the server's wording.
 */
export function commentErrorMessage(
	err: ApiErr,
	{ taskGone, permission, generic }: { taskGone: string; permission: string; generic: string }
): string {
	if (err.status === 0) return "We couldn't reach the server. Check your connection and try again.";
	if (err.status === 400) return err.message || generic;
	if (err.status === 403) return permission;
	if (err.status === 404) {
		if (err.code === 'comment_not_found') return 'That comment no longer exists.';
		return taskGone;
	}
	if (err.status === 429) {
		const mins = err.retryAfter ? Math.max(1, Math.ceil(err.retryAfter / 60)) : null;
		return mins !== null
			? `Too many attempts. Try again in ${mins} minute${mins > 1 ? 's' : ''}.`
			: 'Too many requests. Please wait a moment and try again.';
	}
	return generic;
}
