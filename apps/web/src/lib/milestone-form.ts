import type { ApiErr } from '$lib/api';
import { TITLE_MAX, taskWriteErrorMessage } from '$lib/task-form';

// The milestone write path's wording, kept beside the shared task-form rules
// it mirrors: the same client title cap (the server checks non-blank only) and
// the generic 400/404/409/429/network/generic mapping with milestone nouns
// (create panel, detail-page save, owner picker, delete dialog).

export function milestoneTitleValidationError(title: string): string | null {
	const t = title.trim();
	if (t === '') return 'Give the milestone a title.';
	if (t.length > TITLE_MAX) return `Keep the title under ${TITLE_MAX} characters.`;
	return null;
}

export function milestoneCreateErrorMessage(err: ApiErr): string {
	return taskWriteErrorMessage(err, {
		notFound: 'That person no longer exists.',
		permission: "You don't have permission to add milestones.",
		generic: 'Something went wrong adding the milestone. Please try again.'
	});
}

export function milestoneSaveErrorMessage(err: ApiErr): string {
	return taskWriteErrorMessage(err, {
		notFound: 'This milestone no longer exists.',
		permission: "You don't have permission to edit milestones.",
		generic: 'Something went wrong saving the milestone. Please try again.'
	});
}

export function milestoneOwnerErrorMessage(err: ApiErr): string {
	return taskWriteErrorMessage(err, {
		notFound: 'That person no longer exists.',
		permission: "You don't have permission to edit milestones.",
		generic: 'Something went wrong updating the owner. Please try again.'
	});
}

export function milestoneDeleteErrorMessage(err: ApiErr): string {
	// The 404 branch is only a fallback: the page handles a 404 itself
	// ("already gone" -> the list) before ever calling this.
	return taskWriteErrorMessage(err, {
		notFound: 'This milestone no longer exists.',
		permission: "You don't have permission to delete milestones.",
		generic: 'Something went wrong deleting the milestone. Please try again.'
	});
}
