import type { Status } from '$lib/server/api';

/** The four effective statuses in display order (roadmap 3.13). Separate from
 *  `$lib/task-status`: the task board carries its own committed-work ramp. */
export const STATUSES: Status[] = ['on_track', 'at_risk', 'off_track', 'complete'];

/** Plain-language status labels — ink text; the square carries the colour (DESIGN.md). */
export const STATUS_LABELS: Record<Status, string> = {
	on_track: 'On Track',
	at_risk: 'At Risk',
	off_track: 'Off Track',
	complete: 'Complete'
};

export function statusLabel(status: Status): string {
	return STATUS_LABELS[status];
}
