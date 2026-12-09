//! The route table: every route the server serves, in one place. `main` and
//! the tests both build their apps through [`configure`], so a test that
//! passes exercises the real routes — adding a route here without an access
//! extractor (or an allowlist entry in the access tests) is a conscious
//! choice, not an accident.

use actix_web::{HttpResponse, web};
use utoipa::OpenApi;
use utoipa_swagger_ui::SwaggerUi;

use crate::error::ApiError;
use crate::openapi::ApiDoc;
use crate::{
    account_links, auth, dashboard, debug, goal_checkins, goal_closures, goal_milestones, goals,
    invites, milestones, people, redirect, sso_rules, task_comments, task_relations, tasks, users,
};

async fn health() -> HttpResponse {
    HttpResponse::Ok().json(serde_json::json!({ "status": "ok" }))
}

/// Register every route on the app.
pub fn configure(cfg: &mut web::ServiceConfig) {
    cfg.route("/health", web::get().to(health))
        // The real API surface, built endpoint-group by endpoint-group.
        .service(
            web::scope("/api")
                // Malformed or unparsable JSON bodies get the standard
                // error envelope instead of Actix's default plaintext.
                .app_data(web::JsonConfig::default().error_handler(|err, _req| {
                    ApiError::bad_request(format!("invalid JSON body: {err}")).into()
                }))
                // Unparsable query strings get the standard error envelope
                // instead of Actix's default plaintext.
                .app_data(web::QueryConfig::default().error_handler(|err, _req| {
                    ApiError::invalid_query(format!("invalid query parameters: {err}")).into()
                }))
                .route("/goals", web::post().to(goals::create_goal))
                .route("/goals", web::get().to(goals::list_goals))
                .route("/goals/{id}", web::get().to(goals::get_goal))
                .route("/goals/{id}", web::put().to(goals::update_goal))
                .route("/goals/{id}", web::delete().to(goals::delete_goal))
                .route(
                    "/goals/{id}/status-override",
                    web::put().to(goals::set_goal_status_override),
                )
                .route(
                    "/goals/{id}/status-override",
                    web::delete().to(goals::clear_goal_status_override),
                )
                // Goal owners (roadmap 3.11, D17): the dedicated
                // single-column writers; an ordinary PUT never touches them.
                .route("/goals/{id}/owner", web::put().to(goals::set_goal_owner))
                .route(
                    "/goals/{id}/owner",
                    web::delete().to(goals::clear_goal_owner),
                )
                // Measured goals (roadmap 3.18, D24): the measure settings'
                // dedicated writer and the dated check-ins that record them.
                .route(
                    "/goals/{id}/measure",
                    web::put().to(goals::set_goal_measure),
                )
                .route(
                    "/goals/{id}/checkins",
                    web::get().to(goal_checkins::list_goal_checkins),
                )
                .route(
                    "/goals/{id}/checkins",
                    web::post().to(goal_checkins::create_goal_checkin),
                )
                .route(
                    "/goals/{id}/checkins/{checkin_id}",
                    web::put().to(goal_checkins::update_goal_checkin),
                )
                .route(
                    "/goals/{id}/checkins/{checkin_id}",
                    web::delete().to(goal_checkins::delete_goal_checkin),
                )
                // Goal close-out (roadmap 3.19, D24): closing freezes the
                // record and locks the goal; only an admin reopens it.
                .route(
                    "/goals/{id}/close",
                    web::post().to(goal_closures::close_goal),
                )
                .route(
                    "/goals/{id}/reopen",
                    web::post().to(goal_closures::reopen_goal),
                )
                .route(
                    "/goals/{id}/closures",
                    web::get().to(goal_closures::list_goal_closures),
                )
                .route("/milestones", web::post().to(milestones::create_milestone))
                .route("/milestones", web::get().to(milestones::list_milestones))
                .route("/milestones/{id}", web::get().to(milestones::get_milestone))
                .route(
                    "/milestones/{id}",
                    web::put().to(milestones::update_milestone),
                )
                .route(
                    "/milestones/{id}",
                    web::delete().to(milestones::delete_milestone),
                )
                .route(
                    "/milestones/{id}/status-override",
                    web::put().to(milestones::set_milestone_status_override),
                )
                .route(
                    "/milestones/{id}/status-override",
                    web::delete().to(milestones::clear_milestone_status_override),
                )
                // Milestone owners (roadmap 3.11, D17): the dedicated
                // single-column writers; an ordinary PUT never touches them.
                .route(
                    "/milestones/{id}/owner",
                    web::put().to(milestones::set_milestone_owner),
                )
                .route(
                    "/milestones/{id}/owner",
                    web::delete().to(milestones::clear_milestone_owner),
                )
                // Goal–milestone linkage (roadmap 3.4): one module owns both
                // sides of the relation.
                .route(
                    "/goals/{goal_id}/milestones/{milestone_id}",
                    web::put().to(goal_milestones::link_goal_milestone),
                )
                .route(
                    "/goals/{goal_id}/milestones/{milestone_id}",
                    web::delete().to(goal_milestones::unlink_goal_milestone),
                )
                .route(
                    "/goals/{goal_id}/milestones/{milestone_id}/checkin-prompt",
                    web::put().to(goal_milestones::set_checkin_prompt),
                )
                .route(
                    "/goals/{id}/milestones",
                    web::get().to(goal_milestones::list_goal_milestones),
                )
                .route(
                    "/milestones/{id}/goals",
                    web::get().to(goal_milestones::list_milestone_goals),
                )
                .route("/tasks", web::post().to(tasks::create_task))
                .route("/tasks", web::get().to(tasks::list_tasks))
                .route("/tasks/{id}", web::get().to(tasks::get_task))
                .route("/tasks/{id}", web::put().to(tasks::update_task))
                .route("/tasks/{id}", web::delete().to(tasks::delete_task))
                // Board-state transitions (roadmap 3.7): the drag-and-drop
                // column move, changing only the status column.
                .route(
                    "/tasks/{id}/status",
                    web::patch().to(tasks::set_task_status),
                )
                // Task assignees (roadmap 3.11, D17): the dedicated
                // single-column writers; an ordinary PUT never touches them.
                .route(
                    "/tasks/{id}/assignee",
                    web::put().to(tasks::set_task_assignee),
                )
                .route(
                    "/tasks/{id}/assignee",
                    web::delete().to(tasks::clear_task_assignee),
                )
                // Task relations (roadmap 3.6): one module owns the relation
                // endpoints.
                .route(
                    "/tasks/{id}/relations",
                    web::post().to(task_relations::create_task_relation),
                )
                .route(
                    "/tasks/{id}/relations",
                    web::get().to(task_relations::list_task_relations),
                )
                .route(
                    "/tasks/{id}/relations/{relation_id}",
                    web::delete().to(task_relations::delete_task_relation),
                )
                // Task comments (roadmap 3.12, D20): flat notes on a task;
                // the thread reads top to bottom.
                .route(
                    "/tasks/{id}/comments",
                    web::get().to(task_comments::list_task_comments),
                )
                .route(
                    "/tasks/{id}/comments",
                    web::post().to(task_comments::create_task_comment),
                )
                .route(
                    "/tasks/{id}/comments/{comment_id}",
                    web::put().to(task_comments::update_task_comment),
                )
                .route(
                    "/tasks/{id}/comments/{comment_id}",
                    web::delete().to(task_comments::delete_task_comment),
                )
                .route("/users", web::get().to(users::list_users))
                // The people picker (roadmap 3.11, D17): active accounts any
                // signed-in role may read.
                .route("/people", web::get().to(people::list_people))
                // Dashboard (roadmap 3.15, D22): read-only status summaries,
                // trends and the timeline for any signed-in role.
                .route("/dashboard/summary", web::get().to(dashboard::summary))
                .route("/dashboard/trends", web::get().to(dashboard::trends))
                .route("/dashboard/timeline", web::get().to(dashboard::timeline))
                .route("/users/{id}/role", web::put().to(users::change_user_role))
                .route(
                    "/users/{id}/deactivate",
                    web::post().to(users::deactivate_user),
                )
                .route(
                    "/users/{id}/reactivate",
                    web::post().to(users::reactivate_user),
                )
                .route(
                    "/users/{id}/password-reset",
                    web::post().to(users::create_password_reset),
                )
                .route("/invites", web::post().to(invites::create_invite))
                .route("/invites", web::get().to(invites::list_invites))
                .route(
                    "/invites/{id}/revoke",
                    web::post().to(invites::revoke_invite),
                )
                .route(
                    "/invites/{id}/reissue",
                    web::post().to(invites::reissue_invite),
                )
                .route(
                    "/sso/group-rules",
                    web::get().to(sso_rules::list_group_rules),
                )
                .route(
                    "/sso/group-rules",
                    web::post().to(sso_rules::create_group_rule),
                )
                .route(
                    "/sso/group-rules/{id}",
                    web::put().to(sso_rules::update_group_rule),
                )
                .route(
                    "/sso/group-rules/{id}",
                    web::delete().to(sso_rules::delete_group_rule),
                )
                .route("/auth/login", web::post().to(auth::login))
                .route("/auth/logout", web::post().to(auth::logout))
                .route("/auth/me", web::get().to(auth::me))
                .route("/auth/providers", web::get().to(auth::list_auth_providers))
                .route(
                    "/auth/tokens/inspect",
                    web::post().to(account_links::inspect_token),
                )
                .route(
                    "/auth/accept-invite",
                    web::post().to(account_links::accept_invite),
                )
                .route(
                    "/auth/reset-password",
                    web::post().to(account_links::reset_password),
                )
                .route(
                    "/auth/{provider}/login",
                    web::get().to(redirect::redirect_login),
                )
                .route(
                    "/auth/{provider}/callback",
                    web::get().to(redirect::redirect_callback),
                ),
        )
        // TEMPORARY: verifies repository wiring end-to-end; locked down to
        // Admin until roadmap 3.4/3.6 provide real endpoints (removal is 8.5).
        .service(
            web::scope("/debug")
                .route("/task-relations", web::get().to(debug::list_task_relations))
                .route(
                    "/progress-snapshots",
                    web::get().to(debug::list_progress_snapshots),
                )
                .route(
                    "/goal-milestones",
                    web::get().to(debug::list_goal_milestones),
                ),
        )
        // API documentation (not part of the /api surface): a Swagger UI
        // rendering the generated OpenAPI 3 document, plus the raw JSON at
        // /api-docs/openapi.json (registered by `.url`). Unauthenticated on
        // purpose — it documents the API; documenting its auth requirements
        // is roadmap 2.4 step 3.
        .service(
            SwaggerUi::new("/api-docs/swagger-ui/{_:.*}")
                .url("/api-docs/openapi.json", ApiDoc::openapi()),
        );
}
