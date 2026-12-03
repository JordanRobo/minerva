import type { ApiErr } from '$lib/api';
import { TITLE_MAX, taskWriteErrorMessage } from '$lib/task-form';

// The goal write path's wording, mirroring $lib/milestone-form: the same client
// title cap (the server checks trimmed-non-empty only, no length limit) and the
// generic 400/404/409/429/network/generic mapping with goal nouns (create panel,
// detail-page save, owner picker).

export function goalTitleValidationError(title: string): string | null {
	const t = title.trim();
	if (t === '') return 'Give the goal a title.';
	if (t.length > TITLE_MAX) return `Keep the title under ${TITLE_MAX} characters.`;
	return null;
}

export function goalCreateErrorMessage(err: ApiErr): string {
	return taskWriteErrorMessage(err, {
		notFound: 'That person no longer exists.',
		permission: "You don't have permission to add goals.",
		generic: 'Something went wrong adding the goal. Please try again.'
	});
}

export function goalSaveErrorMessage(err: ApiErr): string {
	return taskWriteErrorMessage(err, {
		notFound: 'This goal no longer exists.',
		permission: "You don't have permission to edit goals.",
		generic: 'Something went wrong saving the goal. Please try again.'
	});
}

export function goalOwnerErrorMessage(err: ApiErr): string {
	return taskWriteErrorMessage(err, {
		notFound: 'That person no longer exists.',
		permission: "You don't have permission to edit goals.",
		generic: 'Something went wrong updating the owner. Please try again.'
	});
}
