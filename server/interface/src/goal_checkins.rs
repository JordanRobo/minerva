//! Goal-check-in HTTP API (roadmap 3.18 step 3, D24): the dated measurements
//! staff enter from an outside measurement. The handlers are thin — the
//! existence, measure, value and date rules live in [`GoalCheckinService`] —
//! and every response embeds `entered_by` as a person summary or null,
//! resolved with one user query per response or page (D17).

use actix_web::{HttpResponse, web};
use application::goal_checkins::GoalCheckinService;
use application::ports::UserRepository;
use chrono::{DateTime, NaiveDate, Utc};
use domain::{GoalCheckin, GoalCheckinId, GoalId};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use crate::access::{EditAccess, ViewAccess};
use crate::error::{ApiError, goal_checkin_error_response, repo_error_response};
use crate::goals::parse_page_request;
use crate::people::{PersonSummary, resolve_summaries};

/// Body for `POST /api/goals/{id}/checkins` and
/// `PUT /api/goals/{id}/checkins/{checkin_id}`: the measured value, the date
/// it was taken and an optional note (D24).
#[derive(Deserialize, ToSchema)]
pub struct CheckinRequest {
    /// The measured value: a finite number, an aggregate only, never
    /// per-pupil data (D24).
    pub value: f64,
    /// When the measurement was taken (`YYYY-MM-DD`); never in the future.
    pub measured_on: NaiveDate,
    /// An optional note; trimmed, at most 1000 characters.
    #[serde(default)]
    pub note: Option<String>,
}

/// JSON shape of a goal check-in in responses (D24): `entered_by` as a person
/// summary or null (a deleted user leaves `null`, like D17), never the email.
#[derive(Serialize, ToSchema)]
pub struct CheckinResponse {
    pub id: Uuid,
    pub goal_id: Uuid,
    pub value: f64,
    pub measured_on: NaiveDate,
    pub note: Option<String>,
    /// Who recorded it, or null when that can no longer be told. A
    /// deactivated person still appears, with `active` false.
    pub entered_by: Option<PersonSummary>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

/// One page of a goal's check-ins plus the pagination metadata (D16):
/// `total` is the number of check-ins on the goal, ignoring paging.
#[derive(Serialize, ToSchema)]
pub struct CheckinPage {
    pub items: Vec<CheckinResponse>,
    pub total: u64,
    pub limit: u32,
    pub offset: u64,
}

/// Query params for `GET /api/goals/{id}/checkins`: paging only — the path id
/// is the filter. Plain strings so the handler validates each one itself and
/// a 400 can name the offending parameter, like the other paginated lists.
#[derive(Deserialize, IntoParams)]
pub struct CheckinListQuery {
    /// How many check-ins per page (1–200). Defaults to 50.
    pub limit: Option<String>,
    /// How many check-ins to skip before the page starts. Defaults to 0.
    pub offset: Option<String>,
}

/// Build the response for one check-in, looking `entered_by` up in the batch
/// resolved by [`resolve_summaries`] — one user query per response or page,
/// never one per row (D17). An author that no longer resolves (deleted) is
/// `null`.
fn checkin_response(
    checkin: &GoalCheckin,
    people: &HashMap<Uuid, PersonSummary>,
) -> CheckinResponse {
    CheckinResponse {
        id: checkin.id.0,
        goal_id: checkin.goal_id.0,
        value: checkin.value,
        measured_on: checkin.measured_on,
        note: checkin.note.clone(),
        entered_by: checkin
            .entered_by
            .as_ref()
            .and_then(|id| people.get(&id.0).cloned()),
        created_at: checkin.created_at,
        updated_at: checkin.updated_at,
    }
}

/// List Goal Check-ins
///
/// List a goal's check-ins, one page at a time, newest first (measured-on
/// date, then entry time) — the most recent measurement on top. The goal must
/// exist; an unknown goal is a 404 even when it has no check-ins. Any
/// signed-in user may read.
#[utoipa::path(
    get,
    path = "/api/goals/{id}/checkins",
    tags = ["goal-checkins"],
    security(("session_cookie" = [])),
    params(
        ("id" = Uuid, Path, description = "Goal identifier"),
        CheckinListQuery
    ),
    responses(
        (status = 200, description = "One page of the goal's check-ins, newest first", body = CheckinPage),
        (
            status = 400,
            description = "A query parameter is missing or malformed; the message names it",
            body = ApiError
        ),
        (status = 401, description = "Missing or invalid session", body = ApiError),
        (status = 404, description = "No goal with this id", body = ApiError)
    )
)]
pub async fn list_goal_checkins(
    checkins: web::Data<GoalCheckinService>,
    users: web::Data<dyn UserRepository>,
    _access: ViewAccess,
    path: web::Path<Uuid>,
    query: web::Query<CheckinListQuery>,
) -> Result<HttpResponse, ApiError> {
    let page_request = parse_page_request(query.0.limit.as_deref(), query.0.offset.as_deref())?;
    match checkins.list(GoalId(*path), &page_request).await {
        Ok(page) => {
            // One user query for the whole page's enterers (D17).
            let people = resolve_summaries(
                users.as_ref(),
                page.items.iter().map(|checkin| checkin.entered_by),
            )
            .await
            .map_err(repo_error_response)?;
            Ok(HttpResponse::Ok().json(CheckinPage {
                items: page
                    .items
                    .iter()
                    .map(|checkin| checkin_response(checkin, &people))
                    .collect(),
                total: page.total,
                limit: page.limit,
                offset: page.offset,
            }))
        }
        Err(err) => Err(goal_checkin_error_response(err)),
    }
}

/// Create Goal Check-in
///
/// Record a measurement of a goal. The acting user is stored as
/// `entered_by` and `created_at` equals `updated_at` until the check-in is
/// edited. The goal must be numeric — a yes/no goal takes no check-ins — and
/// the measured-on date may not lie in the future. Any Staff or Admin may
/// record a check-in on any goal.
#[utoipa::path(
    post,
    path = "/api/goals/{id}/checkins",
    tags = ["goal-checkins"],
    security(("session_cookie" = [])),
    params(("id" = Uuid, Path, description = "Goal identifier")),
    request_body = CheckinRequest,
    responses(
        (status = 201, description = "The created check-in", body = CheckinResponse),
        (
            status = 400,
            description = "The value is not finite, the measured-on date is in the future, or the note is too long",
            body = ApiError
        ),
        (status = 401, description = "Missing or invalid session", body = ApiError),
        (status = 403, description = "Requires the Staff or Admin role", body = ApiError),
        (status = 404, description = "No goal with this id", body = ApiError),
        (
            status = 409,
            description = "The goal is a yes/no goal, or the goal is closed (goal_closed)",
            body = ApiError
        )
    )
)]
pub async fn create_goal_checkin(
    checkins: web::Data<GoalCheckinService>,
    users: web::Data<dyn UserRepository>,
    access: EditAccess,
    path: web::Path<Uuid>,
    body: web::Json<CheckinRequest>,
) -> Result<HttpResponse, ApiError> {
    match checkins
        .create(
            &access.user,
            GoalId(*path),
            body.value,
            body.measured_on,
            body.note.as_deref(),
        )
        .await
    {
        Ok(checkin) => {
            let people = resolve_summaries(users.as_ref(), [checkin.entered_by])
                .await
                .map_err(repo_error_response)?;
            Ok(HttpResponse::Created().json(checkin_response(&checkin, &people)))
        }
        Err(err) => Err(goal_checkin_error_response(err)),
    }
}

/// Update Goal Check-in
///
/// Replace a check-in's value, measured-on date and note in place. Any Staff
/// or Admin may edit any check-in — there are no ownership rules, unlike
/// comments (D20). Re-submitting the stored values writes nothing and leaves
/// `updated_at` alone. A check-in that lives on another goal is a 404 like an
/// unknown id, so its existence is not leaked.
#[utoipa::path(
    put,
    path = "/api/goals/{id}/checkins/{checkin_id}",
    tags = ["goal-checkins"],
    security(("session_cookie" = [])),
    params(
        ("id" = Uuid, Path, description = "Goal identifier"),
        ("checkin_id" = Uuid, Path, description = "Check-in identifier")
    ),
    request_body = CheckinRequest,
    responses(
        (status = 200, description = "The updated check-in", body = CheckinResponse),
        (
            status = 400,
            description = "The value is not finite, the measured-on date is in the future, or the note is too long",
            body = ApiError
        ),
        (status = 401, description = "Missing or invalid session", body = ApiError),
        (status = 403, description = "Requires the Staff or Admin role", body = ApiError),
        (
            status = 404,
            description = "No goal, or no check-in on that goal, with this id",
            body = ApiError
        ),
        (status = 409, description = "The goal is closed (goal_closed)", body = ApiError)
    )
)]
pub async fn update_goal_checkin(
    checkins: web::Data<GoalCheckinService>,
    users: web::Data<dyn UserRepository>,
    _access: EditAccess,
    path: web::Path<(Uuid, Uuid)>,
    body: web::Json<CheckinRequest>,
) -> Result<HttpResponse, ApiError> {
    let (goal_id, checkin_id) = *path;
    match checkins
        .update(
            GoalId(goal_id),
            GoalCheckinId(checkin_id),
            body.value,
            body.measured_on,
            body.note.as_deref(),
        )
        .await
    {
        Ok(checkin) => {
            let people = resolve_summaries(users.as_ref(), [checkin.entered_by])
                .await
                .map_err(repo_error_response)?;
            Ok(HttpResponse::Ok().json(checkin_response(&checkin, &people)))
        }
        Err(err) => Err(goal_checkin_error_response(err)),
    }
}

/// Delete Goal Check-in
///
/// Remove a check-in (a hard delete — a mistaken entry is corrected, not
/// kept, D24). Any Staff or Admin may delete any check-in. A check-in that
/// lives on another goal is a 404 like an unknown id, so its existence is not
/// leaked.
#[utoipa::path(
    delete,
    path = "/api/goals/{id}/checkins/{checkin_id}",
    tags = ["goal-checkins"],
    security(("session_cookie" = [])),
    params(
        ("id" = Uuid, Path, description = "Goal identifier"),
        ("checkin_id" = Uuid, Path, description = "Check-in identifier")
    ),
    responses(
        (status = 204, description = "The check-in was deleted"),
        (status = 401, description = "Missing or invalid session", body = ApiError),
        (status = 403, description = "Requires the Staff or Admin role", body = ApiError),
        (
            status = 404,
            description = "No goal, or no check-in on that goal, with this id",
            body = ApiError
        ),
        (status = 409, description = "The goal is closed (goal_closed)", body = ApiError)
    )
)]
pub async fn delete_goal_checkin(
    checkins: web::Data<GoalCheckinService>,
    _access: EditAccess,
    path: web::Path<(Uuid, Uuid)>,
) -> Result<HttpResponse, ApiError> {
    let (goal_id, checkin_id) = *path;
    match checkins
        .delete(GoalId(goal_id), GoalCheckinId(checkin_id))
        .await
    {
        Ok(()) => Ok(HttpResponse::NoContent().finish()),
        Err(err) => Err(goal_checkin_error_response(err)),
    }
}
