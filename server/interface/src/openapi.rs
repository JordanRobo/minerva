//! OpenAPI document for the Minerva API, assembled from the
//! `#[utoipa::path]` annotations on the handlers in `auth`, `dashboard`,
//! `goal_checkins`, `goal_milestones`, `goals`, `milestones`, `people`,
//! `redirect`, `sso_rules`, `task_comments`, `task_relations`, `tasks`, and
//! `users`. Served as JSON at
//! `/api-docs/openapi.json` and
//! rendered by Swagger UI at `/api-docs/swagger-ui/` (wired up in `main.rs`).
//!
//! The `*Doc` schema types mirror the wire shape of domain status types:
//! `domain` is pure logic and cannot depend on utoipa, so the documentation
//! restates those JSON shapes here instead of deriving them from the domain.
// The `*Doc` types are only referenced through utoipa proc macros (which emit
// their variant/field names as strings), so rustc's dead-code analysis never
// sees a runtime use of them.
#![allow(dead_code)]

use utoipa::openapi::security::{ApiKey, ApiKeyValue, SecurityScheme};
use utoipa::{Modify, OpenApi, ToSchema};

use crate::auth::COOKIE_NAME;

/// Registers the `session_cookie` security scheme: the session cookie as an
/// API key, so Swagger UI offers an Authorize button that fills it in. The
/// cookie name comes from [`COOKIE_NAME`] — the same constant the auth code
/// reads and writes — so the document cannot drift from the implementation.
struct SessionCookieSecurity;

impl Modify for SessionCookieSecurity {
    fn modify(&self, openapi: &mut utoipa::openapi::OpenApi) {
        if let Some(components) = openapi.components.as_mut() {
            components.add_security_scheme(
                "session_cookie",
                SecurityScheme::ApiKey(ApiKey::Cookie(ApiKeyValue::new(COOKIE_NAME))),
            );
        }
    }
}

/// Wire shape of [`domain::TaskStatus`]: a snake_case string.
#[derive(ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum TaskStatusDoc {
    Backlog,
    ToDo,
    InProgress,
    Done,
}

/// Wire shape of [`domain::Role`]: a snake_case string.
#[derive(ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum RoleDoc {
    Admin,
    Staff,
    ReadOnly,
}

/// Wire shape of [`domain::AccountTokenStatus`]: a snake_case string.
#[derive(ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum InviteStatusDoc {
    Pending,
    Accepted,
    Revoked,
    Expired,
}

/// Wire shape of [`application::account_links::LinkPurpose`]: a snake_case
/// string.
#[derive(ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum LinkPurposeDoc {
    Invite,
    PasswordReset,
}

/// Wire shape of [`domain::Status`]: a snake_case string.
#[derive(ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum StatusDoc {
    OnTrack,
    AtRisk,
    OffTrack,
    Complete,
}

/// Wire shape of [`domain::StatusSource`]: `"automatic"` or `"manual"`.
#[derive(ToSchema)]
pub enum StatusSourceDoc {
    #[serde(rename = "automatic")]
    Computed,
    #[serde(rename = "manual")]
    ManualOverride,
}

/// Wire shape of [`domain::Direction`]: a snake_case string, derived from the
/// target vs the start value of a numeric measure (D24), never stored.
#[derive(ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum DirectionDoc {
    Up,
    Down,
}

/// Wire shape of [`domain::CheckinCadence`]: a snake_case string; `none`
/// means the goal sets no rhythm, so nothing is ever overdue (D24).
#[derive(ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum CheckinCadenceDoc {
    None,
    Weekly,
    Fortnightly,
    Monthly,
    Termly,
}

/// Wire shape of [`domain::GoalOutcome`]: a snake_case string naming how a
/// goal ended (D24).
#[derive(ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum GoalOutcomeDoc {
    Achieved,
    NotAchieved,
}

/// The OpenAPI 3 document for the Minerva API.
#[derive(OpenApi)]
#[openapi(
    info(
        title = "Minerva API",
        version = "0.1.0",
        description = "REST API for Minerva, a goal/milestone-first project-management platform for schools. Any signed-in user can read; Staff and Admin can create, edit and delete; Admin manages users. A 401 means the request has no valid session; a 403 means the session's role lacks the permission.",
    ),
    modifiers(&SessionCookieSecurity),
    tags(
        (name = "auth", description = "Authentication: login, logout, the current user, and account links (invites, password resets)."),
        (name = "dashboard", description = "Dashboard: read-only status summaries, trends, and the timeline of goals and milestones. Any signed-in role may read."),
        (name = "goal-checkins", description = "Goal check-ins: the dated measurements of a goal's measure, entered from outside the app and listed newest first. Any signed-in role may read; Staff and Admin may record, edit and delete."),
        (name = "goal-milestone-links", description = "Goal–milestone links: relate a milestone to a goal and list each side of the relation. Linking and unlinking are safe to repeat."),
        (name = "goals", description = "Goals: the top-level outcomes a school works toward."),
        (name = "invites", description = "Invites: one-time links that create new accounts. Admin only."),
        (name = "milestones", description = "Milestones: dated checkpoints within a goal."),
        (name = "people", description = "People picker: the active accounts tasks can be assigned to. Any signed-in role may read."),
        (name = "sso", description = "SSO group-to-role rules: which IdP group maps to which role while any rule exists. Admin only."),
        (name = "task-comments", description = "Task comments: flat notes on a task, listed oldest first. Any signed-in role may read; Staff and Admin may comment; only the author may edit, and the author or an Admin may delete."),
        (name = "task-relations", description = "Task relations: how one task connects to another — blocks, blocked_by and relates_to."),
        (name = "tasks", description = "Tasks: day-to-day work, optionally attached to a milestone."),
        (name = "users", description = "User administration: roles and active state. Admin only."),
    ),
    paths(
        crate::auth::login,
        crate::auth::logout,
        crate::auth::me,
        crate::auth::list_auth_providers,
        crate::account_links::inspect_token,
        crate::account_links::accept_invite,
        crate::account_links::reset_password,
        crate::redirect::redirect_login,
        crate::redirect::redirect_callback,
        crate::dashboard::summary,
        crate::dashboard::trends,
        crate::dashboard::timeline,
        crate::goals::create_goal,
        crate::goals::list_goals,
        crate::goals::get_goal,
        crate::goals::update_goal,
        crate::goals::delete_goal,
        crate::goals::set_goal_status_override,
        crate::goals::clear_goal_status_override,
        crate::goals::set_goal_owner,
        crate::goals::clear_goal_owner,
        crate::goals::set_goal_measure,
        crate::goal_checkins::list_goal_checkins,
        crate::goal_checkins::create_goal_checkin,
        crate::goal_checkins::update_goal_checkin,
        crate::goal_checkins::delete_goal_checkin,
        crate::goal_closures::close_goal,
        crate::goal_closures::reopen_goal,
        crate::goal_closures::list_goal_closures,
        crate::milestones::create_milestone,
        crate::milestones::list_milestones,
        crate::milestones::get_milestone,
        crate::milestones::update_milestone,
        crate::milestones::delete_milestone,
        crate::milestones::set_milestone_status_override,
        crate::milestones::clear_milestone_status_override,
        crate::milestones::set_milestone_owner,
        crate::milestones::clear_milestone_owner,
        crate::goal_milestones::link_goal_milestone,
        crate::goal_milestones::unlink_goal_milestone,
        crate::goal_milestones::set_checkin_prompt,
        crate::goal_milestones::list_goal_milestones,
        crate::goal_milestones::list_milestone_goals,
        crate::sso_rules::list_group_rules,
        crate::sso_rules::create_group_rule,
        crate::sso_rules::update_group_rule,
        crate::sso_rules::delete_group_rule,
        crate::tasks::create_task,
        crate::tasks::list_tasks,
        crate::tasks::get_task,
        crate::tasks::update_task,
        crate::tasks::delete_task,
        crate::tasks::set_task_status,
        crate::tasks::set_task_assignee,
        crate::tasks::clear_task_assignee,
        crate::task_relations::create_task_relation,
        crate::task_relations::list_task_relations,
        crate::task_relations::delete_task_relation,
        crate::task_comments::list_task_comments,
        crate::task_comments::create_task_comment,
        crate::task_comments::update_task_comment,
        crate::task_comments::delete_task_comment,
        crate::users::list_users,
        crate::users::change_user_role,
        crate::users::deactivate_user,
        crate::users::reactivate_user,
        crate::users::create_password_reset,
        crate::people::list_people,
        crate::invites::create_invite,
        crate::invites::list_invites,
        crate::invites::revoke_invite,
        crate::invites::reissue_invite,
    ),
    components(schemas(
        crate::error::ApiError,
        crate::auth::LoginRequest,
        crate::auth::UserResponse,
        crate::auth::AuthProvidersResponse,
        crate::auth::ProviderInfoResponse,
        crate::redirect::ProviderPath,
        crate::redirect::RedirectLoginQuery,
        crate::goals::CreateGoalRequest,
        crate::goals::GoalPage,
        crate::goals::GoalRequest,
        crate::goals::GoalResponse,
        crate::goals::LatestCheckinResponse,
        crate::goals::MeasureRequest,
        crate::goals::MeasureResponse,
        crate::goals::MeasureSettingsRequest,
        crate::goals::StatusOverrideRequest,
        crate::goal_checkins::CheckinPage,
        crate::goal_checkins::CheckinRequest,
        crate::goal_checkins::CheckinResponse,
        crate::goal_closures::ClosureResponse,
        crate::goal_closures::CloseGoalRequest,
        crate::goal_closures::DeliveryResponse,
        crate::goal_closures::ReopenGoalRequest,
        crate::goal_closures::ReopenResponse,
        crate::goal_milestones::CheckinPromptRequest,
        crate::goal_milestones::LinkedGoalPage,
        crate::goal_milestones::LinkedGoalResponse,
        crate::goal_milestones::LinkedMilestonePage,
        crate::goal_milestones::LinkedMilestoneResponse,
        crate::milestones::CreateMilestoneRequest,
        crate::milestones::MilestonePage,
        crate::milestones::MilestoneRequest,
        crate::milestones::MilestoneResponse,
        crate::milestones::MilestoneTaskCounts,
        crate::tasks::TaskPage,
        crate::tasks::TaskRequest,
        crate::tasks::CreateTaskRequest,
        crate::tasks::TaskResponse,
        crate::tasks::TaskStatusRequest,
        crate::tasks::TaskAssigneeRequest,
        crate::task_relations::CreateRelationRequest,
        crate::task_relations::RelationType,
        crate::task_relations::RelatedTaskResponse,
        crate::task_relations::TaskRelationResponse,
        crate::task_comments::CommentRequest,
        crate::task_comments::TaskCommentResponse,
        crate::task_comments::TaskCommentPage,
        crate::sso_rules::SsoGroupRuleResponse,
        crate::sso_rules::GroupRuleRequest,
        crate::people::OwnerRequest,
        crate::people::PersonSummary,
        crate::users::UserAdminResponse,
        crate::users::ChangeRoleRequest,
        crate::users::PasswordResetCreatedResponse,
        crate::invites::CreateInviteRequest,
        crate::invites::InviteResponse,
        crate::invites::InviteCreatedResponse,
        crate::account_links::InspectTokenRequest,
        crate::account_links::LinkInfoResponse,
        crate::account_links::AcceptInviteRequest,
        crate::account_links::ResetPasswordRequest,
        crate::dashboard::DashboardSummaryResponse,
        crate::dashboard::KindSummary,
        crate::dashboard::ByStatus,
        crate::dashboard::StatusCountResponse,
        crate::dashboard::ManuallySetItemResponse,
        crate::dashboard::DashboardKindDoc,
        crate::dashboard::TrendsResponse,
        crate::dashboard::TrendPointResponse,
        crate::dashboard::TrendCounts,
        crate::dashboard::TimelineResponse,
        crate::dashboard::TimelineGoalResponse,
        crate::dashboard::TimelineMilestoneResponse,
        CheckinCadenceDoc,
        DirectionDoc,
        GoalOutcomeDoc,
        InviteStatusDoc,
        LinkPurposeDoc,
        RoleDoc,
        StatusDoc,
        StatusSourceDoc,
        TaskStatusDoc,
    ))
)]
pub struct ApiDoc;

#[cfg(test)]
mod tests {
    use super::*;
    use actix_web::http::Method;
    use utoipa::openapi::RefOr;
    use utoipa::openapi::path::{Operation, PathItem};
    use utoipa::openapi::security::SecurityRequirement;

    use crate::public_routes::PUBLIC_OPERATIONS;
    use crate::rate_limit_tests::RATE_LIMITED_OPERATIONS;

    /// The goal write operations locked while a closure is current (roadmap
    /// 3.19, D24): each answers 409 `goal_closed` for a closed goal. The
    /// lock lives in the services; like the rate-limit lists, the list and
    /// the document must agree. Goal create and every milestone write stay
    /// unlocked, so they are absent.
    const LOCKED_GOAL_OPERATIONS: [(&str, &str); 13] = [
        ("PUT", "/api/goals/{id}"),
        ("DELETE", "/api/goals/{id}"),
        ("PUT", "/api/goals/{id}/owner"),
        ("DELETE", "/api/goals/{id}/owner"),
        ("PUT", "/api/goals/{id}/status-override"),
        ("DELETE", "/api/goals/{id}/status-override"),
        ("PUT", "/api/goals/{id}/measure"),
        ("POST", "/api/goals/{id}/checkins"),
        ("PUT", "/api/goals/{id}/checkins/{checkin_id}"),
        ("DELETE", "/api/goals/{id}/checkins/{checkin_id}"),
        ("PUT", "/api/goals/{goal_id}/milestones/{milestone_id}"),
        ("DELETE", "/api/goals/{goal_id}/milestones/{milestone_id}"),
        (
            "PUT",
            "/api/goals/{goal_id}/milestones/{milestone_id}/checkin-prompt",
        ),
    ];

    /// The (method, operation) pairs a path item declares.
    fn operations(item: &PathItem) -> impl Iterator<Item = (Method, &Operation)> {
        [
            (Method::GET, item.get.as_ref()),
            (Method::POST, item.post.as_ref()),
            (Method::PUT, item.put.as_ref()),
            (Method::DELETE, item.delete.as_ref()),
        ]
        .into_iter()
        .filter_map(|(method, operation)| operation.map(|operation| (method, operation)))
    }

    /// The document must match the access rules: every operation is either in
    /// the shared public allowlist or requires the session cookie and
    /// documents a 401; every protected write outside /api/auth/ also
    /// documents a 403. A new `#[utoipa::path]` without security (or an
    /// allowlist entry) fails here.
    #[test]
    fn openapi_document_matches_the_access_rules() {
        let doc = ApiDoc::openapi();

        // Every allowlisted operation exists in the document, so a renamed or
        // removed path cannot hide behind the allowlist.
        // Every allowlisted or rate-limited operation exists in the document,
        // so a renamed or removed path cannot hide behind either list.
        for (method, path) in PUBLIC_OPERATIONS
            .iter()
            .chain(RATE_LIMITED_OPERATIONS.iter())
        {
            let item = doc
                .paths
                .paths
                .get(*path)
                .unwrap_or_else(|| panic!("{method} {path} missing from document"));
            assert!(
                operations(item).any(|(m, _)| m == *method),
                "{method} {path} documented"
            );
        }

        for (path, item) in &doc.paths.paths {
            for (method, operation) in operations(item) {
                let public = PUBLIC_OPERATIONS
                    .iter()
                    .any(|(m, p)| *m == method && p == path);
                if public {
                    assert!(
                        operation.security.is_none(),
                        "{method} {path} is public; must not declare security"
                    );
                    continue;
                }
                let session = SecurityRequirement::new("session_cookie", Vec::<&str>::new());
                assert!(
                    operation
                        .security
                        .as_ref()
                        .is_some_and(|security| security.contains(&session)),
                    "{method} {path} must require the session cookie"
                );
                assert!(
                    operation.responses.responses.contains_key("401"),
                    "{method} {path} must document a 401"
                );
                if method != Method::GET && !path.starts_with("/api/auth/") {
                    assert!(
                        operation.responses.responses.contains_key("403"),
                        "{method} {path} must document a 403"
                    );
                }
                // Exactly the rate-limited operations document a 429: a new
                // limiter check without a documented response (or a stale one)
                // fails here.
                let rate_limited = RATE_LIMITED_OPERATIONS
                    .iter()
                    .any(|(m, p)| *m == method && p == path);
                assert!(
                    operation.responses.responses.contains_key("429") == rate_limited,
                    "{method} {path}: a 429 is documented exactly for the rate-limited operations"
                );
            }
        }
    }

    /// Every locked goal write documents the close-out lock's 409, and
    /// every list entry still exists in the document — dropping a closed-
    /// goal 409, unlocking an operation or deleting one without updating
    /// the list fails here (roadmap 3.19, D24).
    #[test]
    fn locked_goal_operations_document_the_closed_conflict() {
        let doc = ApiDoc::openapi();
        for (method, path) in LOCKED_GOAL_OPERATIONS {
            let item = doc
                .paths
                .paths
                .get(path)
                .unwrap_or_else(|| panic!("{method} {path} missing from document"));
            let operation = operations(item)
                .find(|(m, _)| m.as_str() == method)
                .unwrap_or_else(|| panic!("{method} {path} documented"))
                .1;
            let conflict =
                operation.responses.responses.get("409").unwrap_or_else(|| {
                    panic!("{method} {path} must document a 409 for a closed goal")
                });
            let description = match conflict {
                RefOr::T(response) => response.description.clone(),
                RefOr::Ref(_) => String::new(),
            };
            assert!(
                description.contains("closed"),
                "{method} {path}: the documented 409 must mention the closed-goal conflict"
            );
        }
    }
}
