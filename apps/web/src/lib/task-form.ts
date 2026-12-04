import type { ApiErr } from '#lib/api';

// The task create panel and the task detail page's save share these rules and
// wordings so the two cannot drift.

/** Client title cap (the server checks non-blank only). */
export const TITLE_MAX = 200;

export function titleValidationError(title: string): string | null {
	const t = title.trim();
	if (t === '') return 'Give the task a title.';
	if (t.length > TITLE_MAX) return `Keep the title under ${TITLE_MAX} characters.`;
	return null;
}

export function dateValidationError(value: string): string | null {
	return value !== '' && Number.isNaN(Date.parse(value)) ? "That's not a valid date." : null;
}

// Plain-language wording for a failed task write (create, update, assignee).
// The 404 noun differs per endpoint, so the caller supplies it.
export function taskWriteErrorMessage(
	err: ApiErr,
	{ notFound, permission, generic }: { notFound: string; permission: string; generic: string }
): string {
	if (err.status === 0) return "We couldn't reach the server. Check your connection and try again.";
	if (err.status === 400) {
		// A stale milestone_id trips the FK, which the server reports with a
		// raw constraint detail — swap in plain wording.
		if (err.code === 'invalid_reference') return 'That milestone no longer exists.';
		return err.message || generic;
	}
	if (err.status === 403) return permission;
	if (err.status === 404) return notFound;
	if (err.status === 409) return 'That person has been deactivated.';
	if (err.status === 429) {
		const mins = err.retryAfter ? Math.max(1, Math.ceil(err.retryAfter / 60)) : null;
		return mins !== null
			? `Too many attempts. Try again in ${mins} minute${mins > 1 ? 's' : ''}.`
			: 'Too many requests. Please wait a moment and try again.';
	}
	return generic;
}
