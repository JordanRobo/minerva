import type { CurrentUser, PersonSummary, Role } from '$lib/server/api';

// Cosmetic only: the server enforces every permission (server/domain
// role.rs, `Role::allows`). This mirrors that matrix — the same three
// actions, the same strings — so the UI can hide controls a role cannot
// use. Never rely on it for access control.
export type Action = 'view' | 'edit' | 'manage_users';

export function can(role: Role, action: Action): boolean {
	if (action === 'view') return true; // admin, staff and read_only
	if (action === 'edit') return role === 'admin' || role === 'staff';
	return role === 'admin'; // manage_users
}

/**
 * Mirror of `authz::authorize_comment_edit` (D20): only the author may edit,
 * whatever their role; a null (deleted) author is nobody's comment.
 */
export function canEditComment(user: CurrentUser, comment: { author: PersonSummary | null }): boolean {
	return comment.author?.id === user.id;
}

/**
 * Mirror of `authz::authorize_comment_delete` (D20): the author or any Admin,
 * including a comment whose author has since been deleted (Admin only then).
 */
export function canDeleteComment(user: CurrentUser, comment: { author: PersonSummary | null }): boolean {
	return comment.author?.id === user.id || user.role === 'admin';
}
