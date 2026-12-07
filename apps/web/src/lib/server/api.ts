import { API_INTERNAL_URL } from '$app/env/private';
import type { RequestEvent } from '@sveltejs/kit';

/**
 * The role exactly as the API serializes it — snake_case, so note the
 * underscore in `read_only` (server `domain::Role`).
 */
export type Role = 'admin' | 'staff' | 'read_only';

/**
 * The signed-in user, mirroring the server's `UserResponse`
 * (server/interface/src/auth.rs). Hand-written: the OpenAPI client is not
 * generated (roadmap constraint).
 */
export interface CurrentUser {
	id: string;
	email: string;
	display_name: string;
	role: Role;
	created_at: string;
	updated_at: string;
}

/**
 * One entry of `GET /api/users` and the user-admin mutation responses
 * (server/interface/src/users.rs, `UserAdminResponse`). The password hash is
 * never part of the wire format. `role_managed_by_sso` is the EFFECTIVE D15
 * lock — the user's flag AND any group rule exists — not the raw flag.
 */
export interface AdminUser {
	id: string;
	email: string;
	display_name: string;
	role: Role;
	active: boolean;
	deactivated_at: string | null;
	role_managed_by_sso: boolean;
	created_at: string;
	updated_at: string;
}

/** `POST /api/users/{id}/password-reset` (server/interface/src/users.rs). */
export interface PasswordResetLink {
	link: string;
	expires_at: string;
	emailed: boolean;
}

/** One entry of `GET /api/invites` (server/interface/src/invites.rs). The raw
 *  token is never part of the wire format — it was shown exactly once, when
 *  the invite was created or re-issued. */
export interface Invite {
	id: string;
	email: string;
	role: Role;
	status: 'pending' | 'accepted' | 'revoked' | 'expired';
	created_by: string | null;
	created_at: string;
	expires_at: string;
	consumed_at: string | null;
	revoked_at: string | null;
}

/** `POST /api/invites` and `POST /api/invites/{id}/reissue` (201). The link is
 *  shown only in this response; a re-issue is a fresh token row, so the invite
 *  id changes. */
export interface InviteCreated {
	invite: Invite;
	link: string;
	emailed: boolean;
}

/** One entry of `GET /api/sso/group-rules` (server/interface/src/sso_rules.rs). */
export interface SsoGroupRule {
	id: string;
	group_name: string;
	role: Role;
	created_at: string;
	updated_at: string;
}

/**
 * One entry of `GET /api/auth/providers` (server/interface/src/auth.rs):
 * `credentials` providers (the email/password form) versus `redirect`
 * providers (one "Sign in with …" button each, linking to `login_url`).
 */
export interface AuthProvider {
	id: string;
	display_name: string;
	kind: 'credentials' | 'redirect';
	login_url: string;
}

/**
 * `POST /api/auth/tokens/inspect` (server/interface/src/account_links.rs).
 * `role` is set for invites, `null` for password resets.
 */
export interface TokenLinkInfo {
	purpose: 'invite' | 'password_reset';
	email: string;
	role: Role | null;
	expires_at: string;
}

/**
 * `TaskStatus` (server/domain/src/task.rs), serialized snake_case.
 */
export type TaskStatus = 'backlog' | 'to_do' | 'in_progress' | 'done';

/**
 * A person as embedded in task/goal/milestone responses
 * (server/interface/src/people.rs) — never the email.
 */
export interface PersonSummary {
	id: string;
	display_name: string;
	active: boolean;
}

/**
 * `GET /api/tasks` item (server/interface/src/tasks.rs).
 * `target_date` is a `YYYY-MM-DD` date or null.
 */
export interface Task {
	id: string;
	milestone_id: string | null;
	title: string;
	description: string | null;
	status: TaskStatus;
	is_blocked: boolean;
	target_date: string | null;
	assignee: PersonSummary | null;
	created_at: string;
	updated_at: string;
}

/**
 * `RelationType` (server/interface/src/task_relations.rs), serialized
 * snake_case. The domain enum is `#[non_exhaustive]`, so unknown strings can
 * appear at runtime — the panel groups them under "Other relations" instead
 * of showing a raw code.
 */
export type TaskRelationType = 'blocks' | 'blocked_by' | 'relates_to';

/**
 * `GET /api/tasks/{id}/relations` item (server/interface/src/task_relations.rs):
 * the relation as the path task sees it plus a summary of the other task.
 */
export interface TaskRelation {
	id: string;
	relation_type: TaskRelationType | (string & {});
	related_task: { id: string; title: string; status: TaskStatus };
	created_at: string;
}

/**
 * The D16 pagination envelope for `GET /api/tasks`.
 */
export interface TaskPage {
	items: Task[];
	total: number;
	limit: number;
	offset: number;
}

/**
 * `GET /api/tasks/{id}/comments` item (server/interface/src/task_comments.rs):
 * a flat plain-text note; the author is a person summary or null once the
 * author account has been deleted. `created_at` equals `updated_at` until the
 * body is edited.
 */
export interface TaskComment {
	id: string;
	task_id: string;
	author: PersonSummary | null;
	body: string;
	created_at: string;
	updated_at: string;
}

/**
 * The D16 pagination envelope for `GET /api/tasks/{id}/comments` (oldest
 * first, unlike the entity lists).
 */
export interface CommentPage {
	items: TaskComment[];
	total: number;
	limit: number;
	offset: number;
}

/**
 * `domain::Status` (server/domain/src/status.rs), serialized snake_case —
 * shared by milestones and goals (roadmap 3.13). Tasks keep their own ramp
 * (`TaskStatus`).
 */
export type Status = 'on_track' | 'at_risk' | 'off_track' | 'complete';

/** `status_source` on goal/milestone responses: `manual` while a person's
 *  override is in effect, `automatic` when the status is computed (roadmap 3.2). */
export type StatusSource = 'automatic' | 'manual';

/** `MilestoneTaskCounts` (server/interface/src/milestones.rs): the task count
 *  and how many of them sit in the Done column. */
export interface TaskCounts {
	done: number;
	total: number;
}

/**
 * `GET /api/milestones` item (server/interface/src/milestones.rs).
 * `target_date` is a `YYYY-MM-DD` date or null.
 */
export interface Milestone {
	id: string;
	title: string;
	description: string | null;
	status: Status;
	automatic_status: Status;
	status_source: StatusSource;
	target_date: string | null;
	owner: PersonSummary | null;
	percent_complete: number;
	task_counts: TaskCounts;
	created_at: string;
	updated_at: string;
}

/**
 * The D16 pagination envelope for `GET /api/milestones`.
 */
export interface MilestonePage {
	items: Milestone[];
	total: number;
	limit: number;
	offset: number;
}

/**
 * `GET /api/goals` item (server/interface/src/goals.rs). `target_date` is a
 * `YYYY-MM-DD` date or null. Roadmap 4.3 reads it read-only from the
 * milestone's linked-goals list; the goal pages themselves land with 4.4.
 */
export interface Goal {
	id: string;
	title: string;
	description: string | null;
	status: Status;
	automatic_status: Status;
	status_source: StatusSource;
	target_date: string | null;
	owner: PersonSummary | null;
	// Read-time progress rollup (roadmap 3.17, D23), added to every goal
	// response: a milestone shared across goals counts in full under each.
	percent_complete: number;
	task_counts: TaskCounts;
	milestone_count: number;
	created_at: string;
	updated_at: string;
}

/**
 * The D16 pagination envelope for `GET /api/milestones/{id}/goals`.
 */
export interface GoalPage {
	items: Goal[];
	total: number;
	limit: number;
	offset: number;
}

// Dev-mode fallback only (bun run dev with the compose stack or the API run
// locally): host 8080 is occupied on the maintainer's machine, so the dev
// compose stack publishes the API on 3010.
const DEV_API_URL = 'http://localhost:3010';

const API_TIMEOUT_MS = 5_000;

function apiBase(): string {
	if (API_INTERNAL_URL) return API_INTERNAL_URL;
	if (import.meta.env.DEV) return DEV_API_URL;
	throw new Error(
		'API_INTERNAL_URL is not set. It must point at the Minerva API over the internal ' +
			'network (e.g. http://server:8080 in the dev compose stack) — see README, "Frontend only".'
	);
}

/**
 * Call the API from server-side code (hooks, load functions) against the
 * internal service URL — never the public origin. The incoming request's
 * `Cookie` header is forwarded explicitly, because SvelteKit's automatic
 * cookie forwarding only applies to same-origin fetches. The returned
 * response's `Set-Cookie` must never be copied back to the browser:
 * sign-in and sign-out are the browser's job, calling `/api/*` through the
 * proxy.
 */
export function apiFetch(
	event: RequestEvent,
	path: string,
	init: RequestInit = {}
): Promise<Response> {
	const headers = new Headers(init.headers);
	headers.set('Accept', 'application/json');
	const cookie = event.request.headers.get('cookie');
	if (cookie) headers.set('Cookie', cookie);

	return fetch(`${apiBase()}${path}`, {
		...init,
		headers,
		signal: AbortSignal.timeout(API_TIMEOUT_MS)
	});
}
