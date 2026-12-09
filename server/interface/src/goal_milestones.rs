//! Goal–milestone linkage HTTP API (roadmap 3.4): link and unlink a goal to
//! a milestone, and list each side of the relation. The handlers are thin —
//! existence checks and idempotency live in [`GoalMilestoneLinkService`], and
//! the list bodies reuse the existing goal/milestone response shapes.

use actix_web::{HttpResponse, web};
use application::goal_milestone_links::GoalMilestoneLinkService;
use application::ports::{GoalMilestoneRepository, TaskRepository, UserRepository};
use domain::{Goal, GoalId, MilestoneId};
use serde::de::Deserializer;
use serde::{Deserialize, Serialize};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use application::goal_checkins::GoalCheckinService;
use application::goal_closure::GoalClosureService;

use crate::access::{EditAccess, ViewAccess};
use crate::error::{ApiError, goal_milestone_link_error_response, repo_error_response};
use crate::goal_closures::{closure_person_ids, goal_current_closures};
use crate::goals::{
    GoalResponse, collect_list_query, goal_latest_checkins, goal_progress_for, goal_response,
    parse_page_request,
};
use crate::milestones::{MilestoneResponse, milestone_response};
use crate::people::resolve_summaries;

/// One linked milestone: the full milestone response plus the check-in
/// reminder flag of its link (roadmap 3.18, D24). The flag belongs to the
/// link, not to the milestone, so it rides beside the milestone rather than
/// inside it — and only these link lists carry it.
#[derive(Serialize, ToSchema)]
pub struct LinkedMilestoneResponse {
    #[serde(flatten)]
    pub milestone: MilestoneResponse,
    /// Whether this link asks staff to log a progress check-in (D24).
    pub prompts_checkin: bool,
}

/// One page of linked milestones plus the pagination metadata (roadmap 3.10).
#[derive(Serialize, ToSchema)]
pub struct LinkedMilestonePage {
    pub items: Vec<LinkedMilestoneResponse>,
    pub total: u64,
    pub limit: u32,
    pub offset: u64,
}

/// One linked goal: the full goal response plus the check-in reminder flag of
/// its link (roadmap 3.18, D24). See [`LinkedMilestoneResponse`].
#[derive(Serialize, ToSchema)]
pub struct LinkedGoalResponse {
    #[serde(flatten)]
    pub goal: GoalResponse,
    /// Whether this link asks staff to log a progress check-in (D24).
    pub prompts_checkin: bool,
}

/// One page of linked goals plus the pagination metadata (roadmap 3.10).
#[derive(Serialize, ToSchema)]
pub struct LinkedGoalPage {
    pub items: Vec<LinkedGoalResponse>,
    pub total: u64,
    pub limit: u32,
    pub offset: u64,
}

/// Body for `PUT /api/goals/{goal_id}/milestones/{milestone_id}/checkin-prompt`.
#[derive(Debug, Deserialize, ToSchema)]
pub struct CheckinPromptRequest {
    /// Whether this link should ask staff to log a progress check-in.
    pub enabled: bool,
}

/// Link Goal to Milestone
///
/// Link a milestone to a goal. Safe to repeat: linking a pair that is already
/// linked is a no-op that answers 204 like a fresh link. A goal and a
/// milestone may each be linked to many of the other.
/// Requires the Staff or Admin role.
#[utoipa::path(
    put,
    path = "/api/goals/{goal_id}/milestones/{milestone_id}",
    tags = ["goal-milestone-links"],
    security(("session_cookie" = [])),
    params(
        ("goal_id" = Uuid, Path, description = "Goal identifier"),
        ("milestone_id" = Uuid, Path, description = "Milestone identifier")
    ),
    responses(
        (status = 204, description = "Linked (or already linked)"),
        (status = 401, description = "Missing or invalid session", body = ApiError),
        (status = 403, description = "Requires the Staff or Admin role", body = ApiError),
        (status = 404, description = "No goal or milestone with this id", body = ApiError),
        (status = 409, description = "The goal is closed (goal_closed)", body = ApiError)
    )
)]
pub async fn link_goal_milestone(
    links: web::Data<GoalMilestoneLinkService>,
    _access: EditAccess,
    path: web::Path<(Uuid, Uuid)>,
) -> Result<HttpResponse, ApiError> {
    let (goal_id, milestone_id) = *path;
    match links.link(GoalId(goal_id), MilestoneId(milestone_id)).await {
        Ok(_) => Ok(HttpResponse::NoContent().finish()),
        Err(err) => Err(goal_milestone_link_error_response(err)),
    }
}

/// Unlink Goal from Milestone
///
/// Remove the link between a goal and a milestone. Safe to repeat: unlinking
/// a pair that is not linked is a no-op that answers 204 like a real unlink.
/// Requires the Staff or Admin role.
#[utoipa::path(
    delete,
    path = "/api/goals/{goal_id}/milestones/{milestone_id}",
    tags = ["goal-milestone-links"],
    security(("session_cookie" = [])),
    params(
        ("goal_id" = Uuid, Path, description = "Goal identifier"),
        ("milestone_id" = Uuid, Path, description = "Milestone identifier")
    ),
    responses(
        (status = 204, description = "Unlinked (or not linked)"),
        (status = 401, description = "Missing or invalid session", body = ApiError),
        (status = 403, description = "Requires the Staff or Admin role", body = ApiError),
        (status = 404, description = "No goal or milestone with this id", body = ApiError),
        (status = 409, description = "The goal is closed (goal_closed)", body = ApiError)
    )
)]
pub async fn unlink_goal_milestone(
    links: web::Data<GoalMilestoneLinkService>,
    _access: EditAccess,
    path: web::Path<(Uuid, Uuid)>,
) -> Result<HttpResponse, ApiError> {
    let (goal_id, milestone_id) = *path;
    match links
        .unlink(GoalId(goal_id), MilestoneId(milestone_id))
        .await
    {
        Ok(_) => Ok(HttpResponse::NoContent().finish()),
        Err(err) => Err(goal_milestone_link_error_response(err)),
    }
}

/// Set Milestone Check-in Reminder
///
/// Turn the check-in reminder of a goal–milestone link on or off (roadmap
/// 3.18, D24). The reminder only marks the link as worth a progress
/// check-in — it never blocks or requires anything. Safe to repeat: setting
/// the stored value answers 204 and writes nothing.
/// Requires the Staff or Admin role.
#[utoipa::path(
    put,
    path = "/api/goals/{goal_id}/milestones/{milestone_id}/checkin-prompt",
    request_body = CheckinPromptRequest,
    tags = ["goal-milestone-links"],
    security(("session_cookie" = [])),
    params(
        ("goal_id" = Uuid, Path, description = "Goal identifier"),
        ("milestone_id" = Uuid, Path, description = "Milestone identifier")
    ),
    responses(
        (status = 204, description = "Reminder set (or already set)"),
        (
            status = 400,
            description = "The body is missing or malformed",
            body = ApiError
        ),
        (status = 401, description = "Missing or invalid session", body = ApiError),
        (status = 403, description = "Requires the Staff or Admin role", body = ApiError),
        (
            status = 404,
            description = "No goal or milestone with this id, or the pair is not linked (link_not_found)",
            body = ApiError
        ),
        (status = 409, description = "The goal is closed (goal_closed)", body = ApiError)
    )
)]
pub async fn set_checkin_prompt(
    links: web::Data<GoalMilestoneLinkService>,
    _access: EditAccess,
    path: web::Path<(Uuid, Uuid)>,
    body: web::Json<CheckinPromptRequest>,
) -> Result<HttpResponse, ApiError> {
    let (goal_id, milestone_id) = *path;
    match links
        .set_checkin_prompt(GoalId(goal_id), MilestoneId(milestone_id), body.enabled)
        .await
    {
        Ok(_) => Ok(HttpResponse::NoContent().finish()),
        Err(err) => Err(goal_milestone_link_error_response(err)),
    }
}

/// Query params for the goal–milestone link lists: paging only — the path id
/// is the filter, so there are no other parameters. Plain strings because the
/// handler validates each one itself so a 400 can name the offending
/// parameter.
#[derive(IntoParams)]
pub struct LinkListQuery {
    /// How many linked rows per page (1–200). Defaults to 50.
    pub limit: Option<String>,
    /// How many matching rows to skip before the page starts. Defaults to 0.
    pub offset: Option<String>,
}

impl<'de> Deserialize<'de> for LinkListQuery {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        let pairs: Vec<(String, String)> = Deserialize::deserialize(deserializer)?;
        let raw = collect_list_query(pairs).map_err(serde::de::Error::custom)?;
        Ok(LinkListQuery {
            limit: raw.limit,
            offset: raw.offset,
        })
    }
}

/// List Goal's Milestones
///
/// List the milestones linked to a goal, one page at a time, ordered by
/// target date (goals and milestones without one last), then creation date —
/// so pages are stable. Each row carries the check-in reminder flag of its
/// link. Any signed-in user may read.
#[utoipa::path(
    get,
    path = "/api/goals/{id}/milestones",
    tags = ["goal-milestone-links"],
    security(("session_cookie" = [])),
    params(
        ("id" = Uuid, Path, description = "Goal identifier"),
        LinkListQuery
    ),
    responses(
        (status = 200, description = "One page of the linked milestones plus the total count", body = LinkedMilestonePage),
        (
            status = 400,
            description = "A query parameter is missing or malformed; the message names it",
            body = ApiError
        ),
        (status = 401, description = "Missing or invalid session", body = ApiError),
        (status = 404, description = "No goal with this id", body = ApiError)
    )
)]
pub async fn list_goal_milestones(
    links: web::Data<GoalMilestoneLinkService>,
    users: web::Data<dyn UserRepository>,
    tasks: web::Data<dyn TaskRepository>,
    _access: ViewAccess,
    path: web::Path<Uuid>,
    query: web::Query<LinkListQuery>,
) -> Result<HttpResponse, ApiError> {
    let page_request = parse_page_request(query.0.limit.as_deref(), query.0.offset.as_deref())?;
    match links
        .milestones_for_goal_page(GoalId(*path), &page_request)
        .await
    {
        Ok(page) => {
            // One user query for the whole page's owners (D17), one grouped
            // lookup for the whole page's task counts (roadmap 3.13).
            let people = resolve_summaries(
                users.as_ref(),
                page.items.iter().map(|linked| linked.milestone.owner_id),
            )
            .await
            .map_err(repo_error_response)?;
            let ids: Vec<MilestoneId> = page
                .items
                .iter()
                .map(|linked| linked.milestone.id)
                .collect();
            let counts = tasks
                .task_counts_for_milestones(&ids)
                .await
                .map_err(repo_error_response)?;
            Ok(HttpResponse::Ok().json(LinkedMilestonePage {
                items: page
                    .items
                    .iter()
                    .map(|linked| LinkedMilestoneResponse {
                        milestone: milestone_response(&linked.milestone, &people, &counts),
                        prompts_checkin: linked.prompts_checkin,
                    })
                    .collect(),
                total: page.total,
                limit: page.limit,
                offset: page.offset,
            }))
        }
        Err(err) => Err(goal_milestone_link_error_response(err)),
    }
}

/// List Milestone's Goals
///
/// List the goals linked to a milestone, one page at a time, ordered by
/// target date (goals and milestones without one last), then creation date —
/// so pages are stable. Each row carries the check-in reminder flag of its
/// link. Any signed-in user may read.
#[utoipa::path(
    get,
    path = "/api/milestones/{id}/goals",
    tags = ["goal-milestone-links"],
    security(("session_cookie" = [])),
    params(
        ("id" = Uuid, Path, description = "Milestone identifier"),
        LinkListQuery
    ),
    responses(
        (status = 200, description = "One page of the linked goals plus the total count", body = LinkedGoalPage),
        (
            status = 400,
            description = "A query parameter is missing or malformed; the message names it",
            body = ApiError
        ),
        (status = 401, description = "Missing or invalid session", body = ApiError),
        (status = 404, description = "No milestone with this id", body = ApiError)
    )
)]
#[allow(clippy::too_many_arguments)]
pub async fn list_milestone_goals(
    links: web::Data<GoalMilestoneLinkService>,
    closures: web::Data<GoalClosureService>,
    checkins: web::Data<GoalCheckinService>,
    users: web::Data<dyn UserRepository>,
    goal_links: web::Data<dyn GoalMilestoneRepository>,
    tasks: web::Data<dyn TaskRepository>,
    _access: ViewAccess,
    path: web::Path<Uuid>,
    query: web::Query<LinkListQuery>,
) -> Result<HttpResponse, ApiError> {
    let page_request = parse_page_request(query.0.limit.as_deref(), query.0.offset.as_deref())?;
    match links
        .goals_for_milestone_page(MilestoneId(*path), &page_request)
        .await
    {
        Ok(page) => {
            // The batched helpers below speak in plain goals; the link flag
            // is added to each row afterwards.
            let goals: Vec<Goal> = page
                .items
                .iter()
                .map(|linked| linked.goal.clone())
                .collect();
            // One batched call for the whole page's current closures; an
            // empty page touches no store at all (D24).
            let current = goal_current_closures(closures.as_ref(), &goals).await?;
            // One user query for the whole page's owners and the people its
            // closures name (D17, D24).
            let people = resolve_summaries(
                users.as_ref(),
                goals
                    .iter()
                    .map(|goal| goal.owner_id)
                    .chain(closure_person_ids(current.values())),
            )
            .await
            .map_err(repo_error_response)?;
            // Two batched lookups for the whole page's progress (roadmap 3.17, D23).
            let progress = goal_progress_for(goal_links.as_ref(), tasks.as_ref(), &goals).await?;
            // One batched call for the whole page's latest check-ins (D24).
            let latests = goal_latest_checkins(checkins.as_ref(), &goals).await?;
            Ok(HttpResponse::Ok().json(LinkedGoalPage {
                items: page
                    .items
                    .iter()
                    .map(|linked| LinkedGoalResponse {
                        goal: goal_response(&linked.goal, &people, &progress, &latests, &current),
                        prompts_checkin: linked.prompts_checkin,
                    })
                    .collect(),
                total: page.total,
                limit: page.limit,
                offset: page.offset,
            }))
        }
        Err(err) => Err(goal_milestone_link_error_response(err)),
    }
}
