//! Goal close-out HTTP API (roadmap 3.19, D24): `POST /api/goals/{id}/close`,
//! `POST /api/goals/{id}/reopen` and `GET /api/goals/{id}/closures`.
//!
//! Closing freezes a `GoalClosure` record — outcome, note, closer, instant,
//! final value, measure and dates, delivery snapshot — and the write lock
//! (step 2) refuses every goal write while one is current. Only an admin
//! (`Permission::ReopenGoal`, not the edit level) can reopen one, which
//! stamps the closure with who, when and why without erasing it; the history
//! stays readable newest-first.

use actix_web::{HttpResponse, web};
use application::goal_checkins::GoalCheckinService;
use application::goal_closure::GoalClosureService;
use application::ports::{GoalMilestoneRepository, GoalRepository, TaskRepository, UserRepository};
use chrono::{DateTime, NaiveDate, Utc};
use domain::{Goal, GoalClosure, GoalId, GoalOutcome, UserId};
use infrastructure::repositories::PostgresGoalRepository;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use utoipa::ToSchema;
use uuid::Uuid;

use crate::access::{EditAccess, ReopenAccess, ViewAccess};
use crate::error::{ApiError, goal_closure_error_response, repo_error_response};
use crate::goals::{GoalResponse, MeasureResponse, full_goal_response};
use crate::openapi::GoalOutcomeDoc;
use crate::people::{PersonSummary, resolve_summaries};

/// Body for `POST /api/goals/{id}/close` (D24): how the goal ended and an
/// optional closing note. A blank or absent note stores nothing; an
/// over-long one is a 400.
#[derive(Deserialize, ToSchema)]
pub struct CloseGoalRequest {
    #[schema(value_type = GoalOutcomeDoc)]
    pub outcome: GoalOutcome,
    /// The closing note, at most 2000 characters.
    #[serde(default)]
    pub note: Option<String>,
}

/// Body for `POST /api/goals/{id}/reopen` (D24): why the protected record is
/// being opened again. A blank reason is refused — reopening must say why.
#[derive(Deserialize, ToSchema)]
pub struct ReopenGoalRequest {
    pub reason: String,
}

/// The delivery figures frozen at closing (D24): the goal's linked
/// milestones and their tasks, as they stood in the closing instant.
#[derive(Serialize, ToSchema)]
pub struct DeliveryResponse {
    pub milestones_total: u32,
    pub milestones_done: u32,
    pub tasks_total: u32,
    pub tasks_done: u32,
}

/// The reopen stamp on a closure (D24): present only once the closure is no
/// longer current.
#[derive(Serialize, ToSchema)]
pub struct ReopenResponse {
    pub reopened_at: DateTime<Utc>,
    /// Who reopened it, or null when that account is gone.
    pub reopened_by: Option<PersonSummary>,
    pub reason: String,
}

/// The wire form of one closing of a goal (D24): everything frozen at the
/// closing instant, plus the reopen stamp once reopened.
#[derive(Serialize, ToSchema)]
pub struct ClosureResponse {
    pub id: Uuid,
    pub goal_id: Uuid,
    #[schema(value_type = GoalOutcomeDoc)]
    pub outcome: GoalOutcome,
    pub note: Option<String>,
    /// Who closed it, or null when that account is gone.
    pub closed_by: Option<PersonSummary>,
    pub closed_at: DateTime<Utc>,
    /// The final measured value, frozen at closing; null for a yes/no goal
    /// or one that was never measured.
    pub final_value: Option<f64>,
    /// The measure as it stood at closing — the frozen ruler.
    pub measure: MeasureResponse,
    pub start_date: NaiveDate,
    pub target_date: Option<NaiveDate>,
    pub delivery: DeliveryResponse,
    /// The reopen stamp, or null while this closure is current.
    pub reopen: Option<ReopenResponse>,
}

/// Build the response for one closure, looking its closer and reopener up in
/// the batch resolved by [`resolve_summaries`].
pub(crate) fn closure_response(
    closure: &GoalClosure,
    people: &HashMap<Uuid, PersonSummary>,
) -> ClosureResponse {
    ClosureResponse {
        id: closure.id.0,
        goal_id: closure.goal_id.0,
        outcome: closure.outcome,
        note: closure.note.clone(),
        closed_by: closure.closed_by.and_then(|id| people.get(&id.0).cloned()),
        closed_at: closure.closed_at,
        final_value: closure.final_value,
        measure: MeasureResponse::from(&closure.measure),
        start_date: closure.start_date,
        target_date: closure.target_date,
        delivery: DeliveryResponse {
            milestones_total: closure.delivery.milestones_total,
            milestones_done: closure.delivery.milestones_done,
            tasks_total: closure.delivery.tasks_total,
            tasks_done: closure.delivery.tasks_done,
        },
        reopen: closure.reopen.as_ref().map(|reopen| ReopenResponse {
            reopened_at: reopen.reopened_at,
            reopened_by: reopen.reopened_by.and_then(|id| people.get(&id.0).cloned()),
            reason: reopen.reason.clone(),
        }),
    }
}

/// Resolve the current closures of the given goals with exactly ONE batched
/// call (D24); an empty page makes no store call at all — the service skips
/// empty input — so a goal list never queries the closure table for nothing.
pub(crate) async fn goal_current_closures(
    closures: &GoalClosureService,
    goals: &[Goal],
) -> Result<HashMap<GoalId, GoalClosure>, ApiError> {
    let ids: Vec<GoalId> = goals.iter().map(|goal| goal.id).collect();
    closures
        .current_for(&ids)
        .await
        .map_err(goal_closure_error_response)
}

/// The people a batch of closures names — closers and reopeners — for the
/// one shared summaries lookup beside the owners'. A deleted closer or a
/// never-reopened closure yields `None`, which the lookup ignores.
pub(crate) fn closure_person_ids<'a>(
    closures: impl IntoIterator<Item = &'a GoalClosure> + 'a,
) -> impl Iterator<Item = Option<UserId>> + 'a {
    closures.into_iter().flat_map(|closure| {
        [
            closure.closed_by,
            Option::flatten(closure.reopen.as_ref().map(|reopen| reopen.reopened_by)),
        ]
    })
}

/// Close Goal
///
/// Close a goal as achieved or not achieved (D24), freezing the close-out
/// record: outcome, note, closer, instant, the latest measured value, the
/// measure and dates as they stand, and the delivery snapshot of its linked
/// milestones. A closed goal is a protected record — every write to it is
/// refused with 409 `goal_closed` until an admin reopens it. Requires the
/// Staff or Admin role.
#[utoipa::path(
    post,
    path = "/api/goals/{id}/close",
    tags = ["goals"],
    security(("session_cookie" = [])),
    params(("id" = Uuid, Path, description = "Goal identifier")),
    request_body = CloseGoalRequest,
    responses(
        (status = 200, description = "The goal, carrying its new current closure", body = GoalResponse),
        (status = 400, description = "The outcome is unknown or the closing note is too long", body = ApiError),
        (status = 401, description = "Missing or invalid session", body = ApiError),
        (status = 403, description = "Requires the Staff or Admin role", body = ApiError),
        (status = 404, description = "No goal with this id", body = ApiError),
        (status = 409, description = "The goal is already closed", body = ApiError)
    )
)]
#[allow(clippy::too_many_arguments)]
pub async fn close_goal(
    closures: web::Data<GoalClosureService>,
    goals: web::Data<PostgresGoalRepository>,
    checkins: web::Data<GoalCheckinService>,
    users: web::Data<dyn UserRepository>,
    links: web::Data<dyn GoalMilestoneRepository>,
    tasks: web::Data<dyn TaskRepository>,
    access: EditAccess,
    path: web::Path<Uuid>,
    body: web::Json<CloseGoalRequest>,
) -> Result<HttpResponse, ApiError> {
    let goal_id = GoalId(*path);
    let CloseGoalRequest { outcome, note } = body.into_inner();
    closures
        .close(
            access.user.id,
            goal_id,
            outcome,
            note.as_deref().unwrap_or(""),
        )
        .await
        .map_err(goal_closure_error_response)?;
    // Closing writes only the closure row; re-read the goal itself so the
    // response is the untouched goal plus its now-current closure.
    let goal = goals
        .find_by_id(goal_id)
        .await
        .map_err(repo_error_response)?
        .ok_or_else(|| ApiError::goal_not_found("no goal with this id"))?;
    let response = full_goal_response(
        &goal,
        &closures,
        &checkins,
        users.as_ref(),
        links.as_ref(),
        tasks.as_ref(),
    )
    .await?;
    Ok(HttpResponse::Ok().json(response))
}

/// Reopen Goal
///
/// Reopen a closed goal (D24): its current closure is stamped with who, when
/// and why — never erased — and the goal becomes writable again. Requires the
/// Admin role.
#[utoipa::path(
    post,
    path = "/api/goals/{id}/reopen",
    tags = ["goals"],
    security(("session_cookie" = [])),
    params(("id" = Uuid, Path, description = "Goal identifier")),
    request_body = ReopenGoalRequest,
    responses(
        (status = 200, description = "The goal, open again with no current closure", body = GoalResponse),
        (status = 400, description = "The reopen reason is missing, blank or too long", body = ApiError),
        (status = 401, description = "Missing or invalid session", body = ApiError),
        (status = 403, description = "Requires the Admin role", body = ApiError),
        (status = 404, description = "No goal with this id", body = ApiError),
        (status = 409, description = "The goal isn't closed", body = ApiError)
    )
)]
#[allow(clippy::too_many_arguments)]
pub async fn reopen_goal(
    closures: web::Data<GoalClosureService>,
    goals: web::Data<PostgresGoalRepository>,
    checkins: web::Data<GoalCheckinService>,
    users: web::Data<dyn UserRepository>,
    links: web::Data<dyn GoalMilestoneRepository>,
    tasks: web::Data<dyn TaskRepository>,
    access: ReopenAccess,
    path: web::Path<Uuid>,
    body: web::Json<ReopenGoalRequest>,
) -> Result<HttpResponse, ApiError> {
    let goal_id = GoalId(*path);
    closures
        .reopen(access.user.id, goal_id, &body.reason)
        .await
        .map_err(goal_closure_error_response)?;
    let goal = goals
        .find_by_id(goal_id)
        .await
        .map_err(repo_error_response)?
        .ok_or_else(|| ApiError::goal_not_found("no goal with this id"))?;
    let response = full_goal_response(
        &goal,
        &closures,
        &checkins,
        users.as_ref(),
        links.as_ref(),
        tasks.as_ref(),
    )
    .await?;
    Ok(HttpResponse::Ok().json(response))
}

/// List Goal Closures
///
/// Every closing of a goal, newest first — reopened ones included, each
/// carrying its reopen stamp (D24). Any signed-in user may read.
#[utoipa::path(
    get,
    path = "/api/goals/{id}/closures",
    tags = ["goals"],
    security(("session_cookie" = [])),
    params(("id" = Uuid, Path, description = "Goal identifier")),
    responses(
        (status = 200, description = "Every closure of the goal, newest first", body = [ClosureResponse]),
        (status = 401, description = "Missing or invalid session", body = ApiError),
        (status = 404, description = "No goal with this id", body = ApiError)
    )
)]
pub async fn list_goal_closures(
    closures: web::Data<GoalClosureService>,
    users: web::Data<dyn UserRepository>,
    _access: ViewAccess,
    path: web::Path<Uuid>,
) -> Result<HttpResponse, ApiError> {
    let history = closures
        .list(GoalId(*path))
        .await
        .map_err(goal_closure_error_response)?;
    let people = resolve_summaries(users.as_ref(), closure_person_ids(&history))
        .await
        .map_err(repo_error_response)?;
    Ok(HttpResponse::Ok().json(
        history
            .iter()
            .map(|closure| closure_response(closure, &people))
            .collect::<Vec<_>>(),
    ))
}
