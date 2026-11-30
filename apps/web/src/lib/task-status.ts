import type { TaskStatus } from '$lib/server/api';

/** The four task columns in board order (roadmap 4.1). */
export const TASK_STATUSES: TaskStatus[] = ['backlog', 'to_do', 'in_progress', 'done'];

/** Column labels for the task statuses — plain neutral text, never a status hue (DESIGN.md). */
export const TASK_STATUS_LABELS: Record<TaskStatus, string> = {
	backlog: 'Backlog',
	to_do: 'To do',
	in_progress: 'In progress',
	done: 'Done'
};

export function taskStatusLabel(status: TaskStatus): string {
	return TASK_STATUS_LABELS[status];
}
