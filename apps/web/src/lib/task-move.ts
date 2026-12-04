import type { ApiErr } from '#lib/api';
import type { TaskStatus } from '#lib/server/api';
import { taskStatusLabel } from './task-status';

// The board's move confirm and failure wording, shared with the task detail
// page's status picker so the two cannot drift.

/** Moving a blocked task forward needs an explicit "yes" — never for Backlog or To do. */
export function needsBlockedConfirm(isBlocked: boolean, to: TaskStatus): boolean {
	return isBlocked && (to === 'in_progress' || to === 'done');
}

export function blockedMoveConfirm(title: string, to: TaskStatus) {
	return {
		title: 'Move a blocked task?',
		message: `"${title}" is waiting on tasks that aren't done yet. Move it to ${taskStatusLabel(to)} anyway?`,
		confirmLabel: 'Move anyway'
	};
}

export function moveErrorMessage(err: ApiErr): string {
	if (err.status === 0) return "We couldn't reach the server. Check your connection and try again.";
	if (err.status === 403) return "You don't have permission to move tasks.";
	if (err.status === 429) return 'Too many requests. Please wait a moment and try again.';
	return 'Something went wrong moving the task. Please try again.';
}
