import type { PersonSummary } from '$lib/server/api';

/** `YYYY-MM-DD` as "02 Dec 2026" (en-GB), the date form used across the app.
 *  shortcut: first $lib copy of a formatting that lives inline in the task
 *  detail page, the board and the dashboard — consolidate when those call
 *  sites are next touched. */
export function fmtDate(isoDate: string): string {
	return new Date(`${isoDate}T00:00:00`).toLocaleDateString('en-GB', {
		day: '2-digit',
		month: 'short',
		year: 'numeric'
	});
}

/** A person summary as displayed: name, with "(deactivated)" appended for
 *  inactive accounts (D17). */
export function personLabel(person: PersonSummary): string {
	return `${person.display_name}${person.active ? '' : ' (deactivated)'}`;
}

/** An ISO timestamp as "02 Dec 2026, 14:05" (en-GB). shortcut: first $lib
 *  copy of a formatting that lives inline in the task detail page and the
 *  comments panel — consolidate when those call sites are next touched. */
export function fmtStamp(iso: string): string {
	return new Date(iso).toLocaleString('en-GB', {
		day: '2-digit',
		month: 'short',
		year: 'numeric',
		hour: '2-digit',
		minute: '2-digit'
	});
}
