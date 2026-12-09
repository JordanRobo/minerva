//! Goals HTTP API: the `/api/goals` handlers and their JSON DTOs.
//!
//! The DTOs are deliberately separate types from [`domain::Goal`]: the wire
//! format is a contract with API clients and should be able to evolve
//! independently of the domain model.

use actix_web::{HttpResponse, web};
use application::assignment::AssignmentService;
use application::goal_checkins::GoalCheckinService;
use application::goal_closure::GoalClosureService;
use application::goal_list::GoalListService;
use application::goal_measure::GoalMeasureService;
use application::goal_service::{GoalCreateError, GoalService};
use application::pagination::{PageRequest, PageRequestError};
use application::ports::{
    GoalListFilter, GoalListOutcome, GoalMilestoneRepository, GoalRepository, MeasureSettings,
    TaskRepository, UserRepository,
};
use application::status_override::StatusOverrideService;
use chrono::{DateTime, NaiveDate, Utc};
use domain::{
    CheckinCadence, Direction, Goal, GoalCheckin, GoalClosure, GoalId, GoalMeasure, Status,
    StatusSource, UserId, percent_complete,
};
use infrastructure::repositories::PostgresGoalRepository;
use serde::de::Deserializer;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use crate::access::{EditAccess, ViewAccess};
use crate::error::{
    ApiError, START_AFTER_TARGET_MESSAGE, assignment_error_response, goal_checkin_error_response,
    goal_measure_error_response, goal_write_error_response, repo_error_response,
    status_override_error_response,
};
use crate::goal_closures::{
    ClosureResponse, closure_person_ids, closure_response, goal_current_closures,
};
use crate::goal_progress::{GoalProgress, load_goal_progress};
use crate::openapi::{CheckinCadenceDoc, DirectionDoc, StatusDoc, StatusSourceDoc};
use crate::people::{OwnerRequest, PersonSummary, resolve_summaries};

/// Resolve the progress rollups for the given goals from the two batched
/// lookups (roadmap 3.17, D23), mapping a repository failure to an API error.
pub(crate) async fn goal_progress_for(
    links: &dyn GoalMilestoneRepository,
    tasks: &dyn TaskRepository,
    goals: &[Goal],
) -> Result<GoalProgress, ApiError> {
    load_goal_progress(links, tasks, goals)
        .await
        .map_err(repo_error_response)
}

/// JSON shape of a goal in responses.
#[derive(Serialize, ToSchema)]
pub struct GoalResponse {
    pub id: Uuid,
    pub title: String,
    pub description: Option<String>,
    /// The status as it stands now: the manual setting if one is active,
    /// otherwise the automatic value worked out from the milestones.
    #[schema(value_type = StatusDoc)]
    pub status: Status,
    /// Whether [`GoalResponse::status`] was set by hand ("manual") or worked
    /// out by the system ("automatic").
    #[schema(value_type = StatusSourceDoc)]
    pub status_source: StatusSource,
    /// The status the system works out from the goal's linked milestones,
    /// reported even while a manual setting is active — so a client can show
    /// "manually set to At Risk (automatic: On Track)" (roadmap 3.13).
    #[schema(value_type = StatusDoc)]
    pub automatic_status: Status,
    pub target_date: Option<NaiveDate>,
    /// How many milestones the goal links (roadmap 3.17, D23), resolved at
    /// read time — never stored.
    pub milestone_count: u32,
    /// How many tasks sit across the goal's linked milestones and how many are
    /// done (roadmap 3.17, D23). Read-time only; a milestone shared with other
    /// goals counts in full here too.
    pub task_counts: GoalTaskCounts,
    /// The share of the goal's tasks that are done, as a percentage from 0 to
    /// 100 (0 with no tasks). Read-time only; D21 keeps the snapshot history
    /// free of goal percentages.
    pub percent_complete: u8,
    /// What the goal measures (D24); the numeric shape also carries the
    /// derived `direction`.
    pub measure: MeasureResponse,
    /// The date the goal's measurement starts (D24).
    pub start_date: NaiveDate,
    /// The expected check-in rhythm (D24); `none` means nothing is ever
    /// overdue.
    #[schema(value_type = CheckinCadenceDoc)]
    pub checkin_cadence: CheckinCadence,
    /// The goal's latest check-in, or null when it has none (D24).
    pub latest_checkin: Option<LatestCheckinResponse>,
    /// How far the latest check-in's value has come from start to target, as
    /// a percentage from 0 to 100, clamped (D24). Null for a yes/no goal or
    /// with no check-in — unlike `percent_complete`, this is goal progress,
    /// not delivery progress.
    pub measured_percent: Option<u8>,
    /// The goal's current closure, or null while it is open (D24). The
    /// history of earlier closings is the closures list's; this is the one
    /// record that locks the goal.
    pub closure: Option<ClosureResponse>,
    /// The person the goal is owned by, or null when unowned (D17). A
    /// deactivated owner still appears, with `active` false.
    pub owner: Option<PersonSummary>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

/// How many tasks sit across a goal's linked milestones and how many are done
/// (roadmap 3.17, D23).
#[derive(Serialize, ToSchema)]
pub struct GoalTaskCounts {
    pub total: u32,
    pub done: u32,
}

/// Wire form of a goal's measure in requests (D24), mirroring the domain's
/// internally tagged JSON: `{"kind":"numeric","unit":...,"start_value":...,"target_value":...}`
/// or `{"kind":"yes_no"}`. Requests pass through [`GoalMeasure::numeric`], so
/// a blank or over-long unit, a non-finite value or a start equal to the
/// target is a 400 naming the rule it broke.
#[derive(Deserialize, ToSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum MeasureRequest {
    Numeric {
        /// Unit label; the domain trims it and bounds it at 40 characters.
        unit: String,
        start_value: f64,
        /// Always an absolute number, never a delta or percentage (D24).
        target_value: f64,
    },
    /// A yes/no outcome, for goals with no quantity.
    YesNo,
}

impl TryFrom<MeasureRequest> for GoalMeasure {
    type Error = ApiError;

    fn try_from(request: MeasureRequest) -> Result<Self, Self::Error> {
        match request {
            MeasureRequest::Numeric {
                unit,
                start_value,
                target_value,
            } => GoalMeasure::numeric(&unit, start_value, target_value)
                .map_err(|err| ApiError::bad_request(err.to_string())),
            MeasureRequest::YesNo => Ok(GoalMeasure::YesNo),
        }
    }
}

/// Wire form of a goal's measure in responses (D24): the domain shape plus
/// the `direction` derived from target vs start — never stored.
#[derive(Serialize, ToSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum MeasureResponse {
    Numeric {
        unit: String,
        start_value: f64,
        target_value: f64,
        /// `"up"` when the target is above the start, `"down"` when below.
        #[schema(value_type = DirectionDoc)]
        direction: Direction,
    },
    YesNo,
}

impl From<&GoalMeasure> for MeasureResponse {
    fn from(measure: &GoalMeasure) -> Self {
        match measure {
            GoalMeasure::Numeric {
                unit,
                start_value,
                target_value,
            } => MeasureResponse::Numeric {
                unit: unit.clone(),
                start_value: *start_value,
                target_value: *target_value,
                direction: Direction::from_values(*start_value, *target_value),
            },
            GoalMeasure::YesNo => MeasureResponse::YesNo,
        }
    }
}

/// Body for `PUT /api/goals/{id}/measure` (D24): the measure settings are
/// written together, all three required.
#[derive(Deserialize, ToSchema)]
pub struct MeasureSettingsRequest {
    pub measure: MeasureRequest,
    pub start_date: NaiveDate,
    #[schema(value_type = CheckinCadenceDoc)]
    pub checkin_cadence: CheckinCadence,
}

/// The latest check-in of a goal as embedded in goal responses (D24): the
/// reading alone — the history is the check-in list's.
#[derive(Serialize, ToSchema)]
pub struct LatestCheckinResponse {
    pub id: Uuid,
    pub value: f64,
    pub measured_on: NaiveDate,
}

/// Resolve the latest check-in of the given goals with exactly ONE batched
/// call (D24); an empty page makes no call at all.
pub(crate) async fn goal_latest_checkins(
    checkins: &GoalCheckinService,
    goals: &[Goal],
) -> Result<HashMap<GoalId, GoalCheckin>, ApiError> {
    let ids: Vec<GoalId> = goals.iter().map(|goal| goal.id).collect();
    checkins
        .latest_values(&ids)
        .await
        .map_err(goal_checkin_error_response)
}

/// Build the response for one goal, looking its owner (and the closer and
/// reopener of its current closure) up in the batch resolved by
/// [`resolve_summaries`], its progress in the batch resolved by
/// [`load_goal_progress`], its latest check-in in the batch resolved by
/// [`goal_latest_checkins`] and its current closure in the batch resolved by
/// [`goal_current_closures`] — batched queries per response or page, never
/// one per row (D17, roadmap 3.17, D24). `pub(crate)` so the goal–milestone
/// link lists reuse it.
pub(crate) fn goal_response(
    goal: &Goal,
    people: &HashMap<Uuid, PersonSummary>,
    progress: &GoalProgress,
    latests: &HashMap<GoalId, GoalCheckin>,
    closures: &HashMap<GoalId, GoalClosure>,
) -> GoalResponse {
    // The wire shape reports the effective status and where it came
    // from, plus the automatic value underneath any manual setting. The
    // progress figures are summed from the goal's linked milestones (D23);
    // the measured figures come from the goal's latest check-in (D24).
    let rollup = progress.rollup(goal.id);
    let latest = latests.get(&goal.id);
    let mut response = GoalResponse {
        id: goal.id.0,
        title: goal.title.clone(),
        description: goal.description.clone(),
        status: goal.effective_status(),
        status_source: goal.status_source(),
        automatic_status: goal.status,
        target_date: goal.target_date,
        milestone_count: rollup.milestone_count,
        task_counts: GoalTaskCounts {
            total: rollup.total,
            done: rollup.done,
        },
        percent_complete: (percent_complete(rollup.total, rollup.done) * 100.0).round() as u8,
        measure: MeasureResponse::from(&goal.measure),
        start_date: goal.start_date,
        checkin_cadence: goal.checkin_cadence,
        latest_checkin: latest.map(|checkin| LatestCheckinResponse {
            id: checkin.id.0,
            value: checkin.value,
            measured_on: checkin.measured_on,
        }),
        // The domain fraction is already clamped to 0..=1 and None for a
        // yes/no measure, so this is 0..=100 or null (D24).
        measured_percent: latest
            .and_then(|checkin| goal.measure.progress_fraction(checkin.value))
            .map(|fraction| (fraction * 100.0).round() as u8),
        owner: None,
        closure: closures
            .get(&goal.id)
            .map(|closure| closure_response(closure, people)),
        created_at: goal.created_at,
        updated_at: goal.updated_at,
    };
    if let Some(owner_id) = goal.owner_id {
        response.owner = people.get(&owner_id.0).cloned();
    }
    response
}

/// Build the full response body for one goal — current closure, owner,
/// progress and latest check-in, each from its own single batched lookup
/// (D17, roadmap 3.17, D24). The reads and the writes that answer with the
/// goal wrap this in a 200 (create in its 201); a goal page does the same
/// batchings once for the whole page instead.
pub(crate) async fn full_goal_response(
    goal: &Goal,
    closures: &GoalClosureService,
    checkins: &GoalCheckinService,
    users: &dyn UserRepository,
    links: &dyn GoalMilestoneRepository,
    tasks: &dyn TaskRepository,
) -> Result<GoalResponse, ApiError> {
    let goals = [goal.clone()];
    let current = goal_current_closures(closures, &goals).await?;
    // One user query for the owner and the people named by the closure (D17, D24).
    let people = resolve_summaries(
        users,
        goal.owner_id
            .into_iter()
            .map(Some)
            .chain(closure_person_ids(current.values())),
    )
    .await
    .map_err(repo_error_response)?;
    let latests = goal_latest_checkins(checkins, &goals).await?;
    let progress = goal_progress_for(links, tasks, &goals).await?;
    Ok(goal_response(goal, &people, &progress, &latests, &current))
}

/// Body for `PUT /api/goals/{id}`. The id, status, and timestamps are
/// server-managed and never accepted from the client; the owner is not part
/// of an ordinary update — only creation and the dedicated owner routes set
/// it (D17).
#[derive(Deserialize, ToSchema)]
pub struct GoalRequest {
    pub title: String,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub target_date: Option<NaiveDate>,
}

/// Body for `POST /api/goals`: the update fields, the goal's measure (D24)
/// and the optional owner, start date and check-in cadence.
#[derive(Deserialize, ToSchema)]
pub struct CreateGoalRequest {
    pub title: String,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub target_date: Option<NaiveDate>,
    /// What the goal measures (D24); required — a missing measure is a 400.
    pub measure: MeasureRequest,
    /// The date the measurement starts; defaults to today.
    #[serde(default)]
    pub start_date: Option<NaiveDate>,
    /// The expected check-in rhythm; defaults to `none`.
    #[serde(default)]
    #[schema(value_type = Option<CheckinCadenceDoc>)]
    pub checkin_cadence: Option<CheckinCadence>,
    /// The user to make the owner; must be an existing active account.
    /// Omitted or null leaves the goal unowned.
    #[serde(default)]
    pub owner_id: Option<Uuid>,
}

/// Body for `PUT /api/goals/{id}/status-override` and
/// `PUT /api/milestones/{id}/status-override`: the status to set by hand. An
/// unknown status string is a 400, rejected by JSON parsing before the
/// handler runs.
#[derive(Deserialize, ToSchema)]
pub struct StatusOverrideRequest {
    #[schema(value_type = StatusDoc)]
    pub status: Status,
}

/// One page of goals plus the pagination metadata (roadmap 3.10, D16):
/// `total` is the number of goals matching the filters, ignoring paging, so
/// a client can tell how many pages there are without fetching them all.
#[derive(Serialize, ToSchema)]
pub struct GoalPage {
    pub items: Vec<GoalResponse>,
    pub total: u64,
    pub limit: u32,
    pub offset: u64,
}

/// The raw form of the list query parameters shared by the goal and
/// milestone lists: every value is still a plain string because each handler
/// validates its own parameters so a 400 can name the offending one.
pub(crate) struct RawListQuery {
    pub limit: Option<String>,
    pub offset: Option<String>,
    pub status: Vec<String>,
    pub outcome: Vec<String>,
    pub q: Option<String>,
    pub target_after: Option<String>,
    pub target_before: Option<String>,
}

/// Group the raw query-string pairs into a [`RawListQuery`]. A derived
/// visitor cannot express what a query string allows: serde_urlencoded hands
/// every key=value through as a scalar (a `Vec` field would be rejected
/// outright) and errors on repeated keys, but `status` and `outcome` must
/// accept both repeats and comma-separated values. So the pairs are grouped
/// here: those two accumulate, every other parameter may appear at most once
/// (a repeat is an error naming it), and unknown parameters are ignored —
/// the same leniency the derive had.
pub(crate) fn collect_list_query(pairs: Vec<(String, String)>) -> Result<RawListQuery, String> {
    let mut query = RawListQuery {
        limit: None,
        offset: None,
        status: Vec::new(),
        outcome: Vec::new(),
        q: None,
        target_after: None,
        target_before: None,
    };
    for (key, value) in pairs {
        match key.as_str() {
            "status" | "outcome" => {
                let list = match key.as_str() {
                    "status" => &mut query.status,
                    _ => &mut query.outcome,
                };
                list.push(value);
            }
            "limit" | "offset" | "q" | "target_after" | "target_before" => {
                let slot: &mut Option<String> = match key.as_str() {
                    "limit" => &mut query.limit,
                    "offset" => &mut query.offset,
                    "q" => &mut query.q,
                    "target_after" => &mut query.target_after,
                    _ => &mut query.target_before,
                };
                if slot.is_some() {
                    return Err(format!("duplicate parameter {key}"));
                }
                *slot = Some(value);
            }
            _ => {}
        }
    }
    Ok(query)
}

/// Validate the raw `limit` and `offset` into a [`PageRequest`]; every
/// failure is a 400 `invalid_query` naming the offending parameter.
pub(crate) fn parse_page_request(
    limit: Option<&str>,
    offset: Option<&str>,
) -> Result<PageRequest, ApiError> {
    let limit = limit.map(|raw| {
        raw.parse::<i32>().map_err(|_| {
            ApiError::invalid_query(format!("limit must be a whole number, got {raw:?}"))
        })
    });
    let offset = offset.map(|raw| {
        raw.parse::<i64>().map_err(|_| {
            ApiError::invalid_query(format!("offset must be a whole number, got {raw:?}"))
        })
    });
    PageRequest::new(limit.transpose()?, offset.transpose()?).map_err(|err| match err {
        PageRequestError::LimitOutOfRange(value) => ApiError::invalid_query(format!(
            "limit must be between 1 and {}, got {value}",
            PageRequest::MAX_PAGE_LIMIT
        )),
        PageRequestError::NegativeOffset(value) => {
            ApiError::invalid_query(format!("offset must not be negative, got {value}"))
        }
    })
}

/// Validate the raw `q` search term: trimmed, empty after trimming means "no
/// search", at most 100 characters.
pub(crate) fn parse_q(raw: Option<&str>) -> Result<Option<String>, ApiError> {
    let q = raw
        .map(str::trim)
        .filter(|q| !q.is_empty())
        .map(ToOwned::to_owned);
    let q_len = q.as_deref().map_or(0, |q| q.chars().count());
    if q_len > 100 {
        return Err(ApiError::invalid_query(format!(
            "q must be at most 100 characters, got {q_len}"
        )));
    }
    Ok(q)
}

/// Validate a raw `YYYY-MM-DD` date bound; every failure is a 400
/// `invalid_query` naming the offending parameter.
pub(crate) fn parse_target_date(
    raw: Option<&str>,
    param: &str,
) -> Result<Option<NaiveDate>, ApiError> {
    match raw {
        Some(raw) => Ok(Some(NaiveDate::parse_from_str(raw, "%Y-%m-%d").map_err(
            |_| {
                ApiError::invalid_query(format!(
                    "{param} must be a date in YYYY-MM-DD form, got {raw:?}"
                ))
            },
        )?)),
        None => Ok(None),
    }
}

/// Query params for `GET /api/goals`. Every parameter is optional and narrows
/// the result set; they are all plain strings here because the handler
/// validates each one itself so a 400 can name the offending parameter.
#[derive(IntoParams)]
pub struct GoalListQuery {
    /// How many goals per page (1–200). Defaults to 50.
    pub limit: Option<String>,
    /// How many matching goals to skip before the page starts. Defaults to 0.
    pub offset: Option<String>,
    /// Only goals in these statuses (`on_track`, `at_risk`, `off_track`,
    /// `complete`). The effective status is matched: a manual setting wins
    /// over the automatic one. May be given several times or comma-separated.
    pub status: Vec<String>,
    /// Only goals with one of these close-out outcomes (`open`, `achieved`,
    /// `not_achieved`); `open` matches goals that are not closed (roadmap
    /// 3.19, D24). May be given several times or comma-separated.
    pub outcome: Vec<String>,
    /// Case-insensitive substring match on the goal title.
    pub q: Option<String>,
    /// Only goals whose target date is on or after this date (`YYYY-MM-DD`).
    pub target_after: Option<String>,
    /// Only goals whose target date is on or before this date (`YYYY-MM-DD`).
    pub target_before: Option<String>,
}

impl<'de> Deserialize<'de> for GoalListQuery {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        let pairs: Vec<(String, String)> = Deserialize::deserialize(deserializer)?;
        let raw = collect_list_query(pairs).map_err(serde::de::Error::custom)?;
        Ok(GoalListQuery {
            limit: raw.limit,
            offset: raw.offset,
            status: raw.status,
            outcome: raw.outcome,
            q: raw.q,
            target_after: raw.target_after,
            target_before: raw.target_before,
        })
    }
}

/// Validate and translate the raw query string into the filter and page the
/// service takes. Every failure is a 400 `invalid_query` naming the
/// offending parameter; filters that match nothing are still valid (an empty
/// result, never an error).
fn parse_goal_list_query(
    params: &GoalListQuery,
) -> Result<(GoalListFilter, PageRequest), ApiError> {
    let page_request = parse_page_request(params.limit.as_deref(), params.offset.as_deref())?;

    let mut statuses = Vec::new();
    for raw in &params.status {
        for token in raw.split(',') {
            let token = token.trim();
            if token.is_empty() {
                continue;
            }
            statuses.push(match token {
                "on_track" => Status::OnTrack,
                "at_risk" => Status::AtRisk,
                "off_track" => Status::OffTrack,
                "complete" => Status::Complete,
                other => {
                    return Err(ApiError::invalid_query(format!(
                        "status must be one of on_track, at_risk, off_track or complete, got {other:?}"
                    )));
                }
            });
        }
    }

    let mut outcomes = Vec::new();
    for raw in &params.outcome {
        for token in raw.split(',') {
            let token = token.trim();
            if token.is_empty() {
                continue;
            }
            outcomes.push(match token {
                "open" => GoalListOutcome::Open,
                "achieved" => GoalListOutcome::Achieved,
                "not_achieved" => GoalListOutcome::NotAchieved,
                other => {
                    return Err(ApiError::invalid_query(format!(
                        "outcome must be one of open, achieved or not_achieved, got {other:?}"
                    )));
                }
            });
        }
    }

    let q = parse_q(params.q.as_deref())?;
    let target_after = parse_target_date(params.target_after.as_deref(), "target_after")?;
    let target_before = parse_target_date(params.target_before.as_deref(), "target_before")?;

    Ok((
        GoalListFilter {
            statuses,
            outcomes,
            q,
            target_after,
            target_before,
        },
        page_request,
    ))
}

/// Create Goal
///
/// Create a new goal - a strategic outcome the school is working toward,
/// measured against a numeric quantity or a yes/no outcome (D24), optionally
/// naming an owner, a start date (today by default) and a check-in rhythm
/// (none by default). Requires the Staff or Admin role.
#[utoipa::path(
    post,
    path = "/api/goals",
    tags = ["goals"],
    security(("session_cookie" = [])),
    request_body = CreateGoalRequest,
    responses(
        (status = 201, description = "Goal created", body = GoalResponse),
        (
            status = 400,
            description = "Title is missing or blank, the measure is missing or invalid, or the start date is after the target date",
            body = ApiError
        ),
        (status = 401, description = "Missing or invalid session", body = ApiError),
        (status = 403, description = "Requires the Staff or Admin role", body = ApiError),
        (status = 404, description = "No user with the given owner_id", body = ApiError),
        (status = 409, description = "The user is deactivated", body = ApiError)
    )
)]
#[allow(clippy::too_many_arguments)]
pub async fn create_goal(
    service: web::Data<GoalService>,
    assignment: web::Data<AssignmentService>,
    closures: web::Data<GoalClosureService>,
    checkins: web::Data<GoalCheckinService>,
    users: web::Data<dyn UserRepository>,
    links: web::Data<dyn GoalMilestoneRepository>,
    tasks: web::Data<dyn TaskRepository>,
    _access: EditAccess,
    body: web::Json<CreateGoalRequest>,
) -> Result<HttpResponse, ApiError> {
    let CreateGoalRequest {
        title,
        description,
        target_date,
        measure,
        start_date,
        checkin_cadence,
        owner_id,
    } = body.into_inner();
    if title.trim().is_empty() {
        return Err(ApiError::bad_request("title must not be empty"));
    }
    // The measure is required (D24), built through the domain constructor so
    // an invalid unit or value is a 400 naming the rule it broke.
    let measure = GoalMeasure::try_from(measure)?;
    // Validated exactly like the set endpoint (D17): an unknown user 404s,
    // a deactivated one 409s, before anything is written.
    let owner_id = match owner_id {
        Some(id) => {
            assignment
                .ensure_active_user(UserId(id))
                .await
                .map_err(assignment_error_response)?;
            Some(UserId(id))
        }
        None => None,
    };
    let now = Utc::now();
    let goal = Goal {
        id: GoalId::new(),
        title,
        description,
        // A new goal has no milestones yet, so the rollup rule reports OnTrack.
        status: Status::OnTrack,
        status_override: None,
        target_date,
        owner_id,
        measure,
        // Placeholders: the service replaces both with the request values or
        // its own defaults (D24).
        start_date: now.date_naive(),
        checkin_cadence: CheckinCadence::None,
        created_at: now,
        updated_at: now,
    };
    // The service owns the measuring defaults (D24): no start date means
    // today, no cadence means none.
    match service.create(goal, start_date, checkin_cadence).await {
        Ok(goal) => Ok(HttpResponse::Created().json(
            full_goal_response(
                &goal,
                closures.as_ref(),
                checkins.as_ref(),
                users.as_ref(),
                links.as_ref(),
                tasks.as_ref(),
            )
            .await?,
        )),
        Err(GoalCreateError::InvalidDates(_)) => {
            Err(ApiError::bad_request(START_AFTER_TARGET_MESSAGE))
        }
        Err(GoalCreateError::Repository(err)) => Err(repo_error_response(err)),
    }
}

/// List Goals
///
/// List goals, one page at a time. Every query parameter is optional and
/// narrows the result set; together they are combined with AND. The status
/// filter matches the effective status — a manual setting wins over the
/// automatic value. The order is fixed: target date ascending (goals without
/// one last), then creation time, then id — so pages are stable. A filter
/// that matches nothing is an empty page, not an error. Any signed-in user
/// may read.
#[utoipa::path(
    get,
    path = "/api/goals",
    tags = ["goals"],
    security(("session_cookie" = [])),
    params(GoalListQuery),
    responses(
        (status = 200, description = "One page of the matching goals plus the total count", body = GoalPage),
        (
            status = 400,
            description = "A query parameter is missing or malformed; the message names it",
            body = ApiError
        ),
        (status = 401, description = "Missing or invalid session", body = ApiError)
    )
)]
#[allow(clippy::too_many_arguments)]
pub async fn list_goals(
    query: web::Query<GoalListQuery>,
    service: web::Data<GoalListService>,
    closures: web::Data<GoalClosureService>,
    checkins: web::Data<GoalCheckinService>,
    users: web::Data<dyn UserRepository>,
    links: web::Data<dyn GoalMilestoneRepository>,
    tasks: web::Data<dyn TaskRepository>,
    _access: ViewAccess,
) -> Result<HttpResponse, ApiError> {
    let (filter, page_request) = parse_goal_list_query(&query.0)?;
    match service.list_page(&filter, &page_request).await {
        Ok(page) => {
            // One batched call for the whole page's current closures; an
            // empty page touches no store at all (D24).
            let current = goal_current_closures(closures.as_ref(), &page.items).await?;
            // One user query for the whole page's owners and the people its
            // closures name (D17, D24).
            let people = resolve_summaries(
                users.as_ref(),
                page.items
                    .iter()
                    .map(|goal| goal.owner_id)
                    .chain(closure_person_ids(current.values())),
            )
            .await
            .map_err(repo_error_response)?;
            // Two batched lookups for the whole page's progress (roadmap 3.17, D23).
            let progress = goal_progress_for(links.as_ref(), tasks.as_ref(), &page.items).await?;
            // One batched call for the whole page's latest check-ins (D24).
            let latests = goal_latest_checkins(checkins.as_ref(), &page.items).await?;
            Ok(HttpResponse::Ok().json(GoalPage {
                items: page
                    .items
                    .iter()
                    .map(|goal| goal_response(goal, &people, &progress, &latests, &current))
                    .collect(),
                total: page.total,
                limit: page.limit,
                offset: page.offset,
            }))
        }
        Err(err) => Err(repo_error_response(err)),
    }
}

/// Get Individual Goal
///
/// Fetch a single goal by its ID. Any signed-in user may read.
#[utoipa::path(
    get,
    path = "/api/goals/{id}",
    tags = ["goals"],
    security(("session_cookie" = [])),
    params(("id" = Uuid, Path, description = "Goal identifier")),
    responses(
        (status = 200, description = "The goal", body = GoalResponse),
        (status = 401, description = "Missing or invalid session", body = ApiError),
        (status = 404, description = "No goal with this id", body = ApiError)
    )
)]
#[allow(clippy::too_many_arguments)]
pub async fn get_goal(
    goals: web::Data<PostgresGoalRepository>,
    closures: web::Data<GoalClosureService>,
    checkins: web::Data<GoalCheckinService>,
    users: web::Data<dyn UserRepository>,
    links: web::Data<dyn GoalMilestoneRepository>,
    tasks: web::Data<dyn TaskRepository>,
    _access: ViewAccess,
    path: web::Path<Uuid>,
) -> Result<HttpResponse, ApiError> {
    match goals.find_by_id(GoalId(*path)).await {
        Ok(Some(goal)) => Ok(HttpResponse::Ok().json(
            full_goal_response(
                &goal,
                closures.as_ref(),
                checkins.as_ref(),
                users.as_ref(),
                links.as_ref(),
                tasks.as_ref(),
            )
            .await?,
        )),
        Ok(None) => Err(ApiError::not_found()),
        Err(err) => Err(repo_error_response(err)),
    }
}

/// Update Goal
///
/// Update a goal's title, description, or target date. Status and timestamps
/// are managed by the server, and the measure settings are untouched — only
/// the dedicated measure endpoint writes them (D24). A target date before the
/// goal's stored start date is a 400. Requires the Staff or Admin role.
#[utoipa::path(
    put,
    path = "/api/goals/{id}",
    tags = ["goals"],
    security(("session_cookie" = [])),
    params(("id" = Uuid, Path, description = "Goal identifier")),
    request_body = GoalRequest,
    responses(
        (status = 200, description = "The updated goal", body = GoalResponse),
        (
            status = 400,
            description = "Title is missing or blank, or the target date is before the start date",
            body = ApiError
        ),
        (status = 401, description = "Missing or invalid session", body = ApiError),
        (status = 403, description = "Requires the Staff or Admin role", body = ApiError),
        (status = 404, description = "No goal with this id", body = ApiError),
        (status = 409, description = "The goal is closed (goal_closed)", body = ApiError)
    )
)]
#[allow(clippy::too_many_arguments)]
pub async fn update_goal(
    goals: web::Data<PostgresGoalRepository>,
    service: web::Data<GoalService>,
    closures: web::Data<GoalClosureService>,
    checkins: web::Data<GoalCheckinService>,
    users: web::Data<dyn UserRepository>,
    links: web::Data<dyn GoalMilestoneRepository>,
    tasks: web::Data<dyn TaskRepository>,
    _access: EditAccess,
    path: web::Path<Uuid>,
    body: web::Json<GoalRequest>,
) -> Result<HttpResponse, ApiError> {
    if body.title.trim().is_empty() {
        return Err(ApiError::bad_request("title must not be empty"));
    }
    let id = GoalId(*path);
    // A thin read for the untouched fields; the date rule and the closed-goal
    // lock live in the service (roadmap 3.19, D24).
    let existing = goals
        .find_by_id(id)
        .await
        .map_err(repo_error_response)?
        .ok_or_else(ApiError::not_found)?;
    // The spread carries the owner through untouched: an ordinary
    // update neither sets nor clears it (D17).
    let updated = Goal {
        title: body.title.clone(),
        description: body.description.clone(),
        target_date: body.target_date,
        status: existing.status,
        created_at: existing.created_at,
        updated_at: Utc::now(),
        ..existing
    };
    let goal = service
        .update(updated)
        .await
        .map_err(goal_write_error_response)?;
    Ok(HttpResponse::Ok().json(
        full_goal_response(
            &goal,
            closures.as_ref(),
            checkins.as_ref(),
            users.as_ref(),
            links.as_ref(),
            tasks.as_ref(),
        )
        .await?,
    ))
}

/// Delete Goal
///
/// Delete a goal, including its links to any milestones.
/// Requires the Staff or Admin role.
#[utoipa::path(
    delete,
    path = "/api/goals/{id}",
    tags = ["goals"],
    security(("session_cookie" = [])),
    params(("id" = Uuid, Path, description = "Goal identifier")),
    responses(
        (status = 204, description = "Goal deleted"),
        (status = 401, description = "Missing or invalid session", body = ApiError),
        (status = 403, description = "Requires the Staff or Admin role", body = ApiError),
        (status = 404, description = "No goal with this id", body = ApiError),
        (status = 409, description = "The goal is closed (goal_closed)", body = ApiError)
    )
)]
pub async fn delete_goal(
    service: web::Data<GoalService>,
    _access: EditAccess,
    path: web::Path<Uuid>,
) -> Result<HttpResponse, ApiError> {
    // Existence check and the closed-goal lock (D24) live in the service.
    service
        .delete(GoalId(*path))
        .await
        .map_err(goal_write_error_response)?;
    Ok(HttpResponse::NoContent().finish())
}

/// Set Goal Status Override
///
/// Manually set a goal's status. The manual setting is sticky: it holds until
/// cleared, even if the goal's milestones change in the meantime.
/// Requires the Staff or Admin role.
#[utoipa::path(
    put,
    path = "/api/goals/{id}/status-override",
    tags = ["goals"],
    security(("session_cookie" = [])),
    params(("id" = Uuid, Path, description = "Goal identifier")),
    request_body = StatusOverrideRequest,
    responses(
        (status = 200, description = "The goal with its new status", body = GoalResponse),
        (status = 400, description = "Unknown status value", body = ApiError),
        (status = 401, description = "Missing or invalid session", body = ApiError),
        (status = 403, description = "Requires the Staff or Admin role", body = ApiError),
        (status = 404, description = "No goal with this id", body = ApiError),
        (status = 409, description = "The goal is closed (goal_closed)", body = ApiError)
    )
)]
#[allow(clippy::too_many_arguments)]
pub async fn set_goal_status_override(
    overrides: web::Data<StatusOverrideService>,
    closures: web::Data<GoalClosureService>,
    checkins: web::Data<GoalCheckinService>,
    users: web::Data<dyn UserRepository>,
    links: web::Data<dyn GoalMilestoneRepository>,
    tasks: web::Data<dyn TaskRepository>,
    _access: EditAccess,
    path: web::Path<Uuid>,
    body: web::Json<StatusOverrideRequest>,
) -> Result<HttpResponse, ApiError> {
    match overrides
        .set_goal_override(GoalId(*path), body.status)
        .await
    {
        Ok(goal) => Ok(HttpResponse::Ok().json(
            full_goal_response(
                &goal,
                closures.as_ref(),
                checkins.as_ref(),
                users.as_ref(),
                links.as_ref(),
                tasks.as_ref(),
            )
            .await?,
        )),
        Err(err) => Err(status_override_error_response(err)),
    }
}

/// Clear Goal Status Override
///
/// Remove a goal's manual status setting so it returns to automatic — the
/// status worked out from its milestones.
/// Requires the Staff or Admin role.
#[utoipa::path(
    delete,
    path = "/api/goals/{id}/status-override",
    tags = ["goals"],
    security(("session_cookie" = [])),
    params(("id" = Uuid, Path, description = "Goal identifier")),
    responses(
        (status = 200, description = "The goal with its automatic status", body = GoalResponse),
        (status = 401, description = "Missing or invalid session", body = ApiError),
        (status = 403, description = "Requires the Staff or Admin role", body = ApiError),
        (status = 404, description = "No goal with this id", body = ApiError),
        (status = 409, description = "The goal is closed (goal_closed)", body = ApiError)
    )
)]
#[allow(clippy::too_many_arguments)]
pub async fn clear_goal_status_override(
    overrides: web::Data<StatusOverrideService>,
    closures: web::Data<GoalClosureService>,
    checkins: web::Data<GoalCheckinService>,
    users: web::Data<dyn UserRepository>,
    links: web::Data<dyn GoalMilestoneRepository>,
    tasks: web::Data<dyn TaskRepository>,
    _access: EditAccess,
    path: web::Path<Uuid>,
) -> Result<HttpResponse, ApiError> {
    match overrides.clear_goal_override(GoalId(*path)).await {
        Ok(goal) => Ok(HttpResponse::Ok().json(
            full_goal_response(
                &goal,
                closures.as_ref(),
                checkins.as_ref(),
                users.as_ref(),
                links.as_ref(),
                tasks.as_ref(),
            )
            .await?,
        )),
        Err(err) => Err(status_override_error_response(err)),
    }
}

/// Set Goal Owner
///
/// Name the person who owns the goal. Setting the person it is already owned
/// by is harmless and leaves `updated_at` alone. Requires the Staff or Admin role.
#[utoipa::path(
    put,
    path = "/api/goals/{id}/owner",
    tags = ["goals"],
    security(("session_cookie" = [])),
    params(("id" = Uuid, Path, description = "Goal identifier")),
    request_body = OwnerRequest,
    responses(
        (status = 200, description = "The updated goal", body = GoalResponse),
        (status = 400, description = "Malformed body or owner_id is not a UUID", body = ApiError),
        (status = 401, description = "Missing or invalid session", body = ApiError),
        (status = 403, description = "Requires the Staff or Admin role", body = ApiError),
        (
            status = 404,
            description = "No goal with this id, or no user with the given owner_id",
            body = ApiError
        ),
        (
            status = 409,
            description = "The user is deactivated, or the goal is closed (goal_closed)",
            body = ApiError
        )
    )
)]
#[allow(clippy::too_many_arguments)]
pub async fn set_goal_owner(
    assignment: web::Data<AssignmentService>,
    closures: web::Data<GoalClosureService>,
    checkins: web::Data<GoalCheckinService>,
    users: web::Data<dyn UserRepository>,
    links: web::Data<dyn GoalMilestoneRepository>,
    tasks: web::Data<dyn TaskRepository>,
    _access: EditAccess,
    path: web::Path<Uuid>,
    body: web::Json<OwnerRequest>,
) -> Result<HttpResponse, ApiError> {
    match assignment
        .set_goal_owner(GoalId(*path), UserId(body.owner_id))
        .await
    {
        Ok(goal) => Ok(HttpResponse::Ok().json(
            full_goal_response(
                &goal,
                closures.as_ref(),
                checkins.as_ref(),
                users.as_ref(),
                links.as_ref(),
                tasks.as_ref(),
            )
            .await?,
        )),
        Err(err) => Err(assignment_error_response(err)),
    }
}

/// Clear Goal Owner
///
/// Remove the goal's owner. Works even when the current owner has since been
/// deactivated, and clearing an unowned goal is harmless. Requires the Staff or Admin role.
#[utoipa::path(
    delete,
    path = "/api/goals/{id}/owner",
    tags = ["goals"],
    security(("session_cookie" = [])),
    params(("id" = Uuid, Path, description = "Goal identifier")),
    responses(
        (status = 200, description = "The updated goal", body = GoalResponse),
        (status = 401, description = "Missing or invalid session", body = ApiError),
        (status = 403, description = "Requires the Staff or Admin role", body = ApiError),
        (status = 404, description = "No goal with this id", body = ApiError),
        (status = 409, description = "The goal is closed (goal_closed)", body = ApiError)
    )
)]
#[allow(clippy::too_many_arguments)]
pub async fn clear_goal_owner(
    assignment: web::Data<AssignmentService>,
    closures: web::Data<GoalClosureService>,
    checkins: web::Data<GoalCheckinService>,
    users: web::Data<dyn UserRepository>,
    links: web::Data<dyn GoalMilestoneRepository>,
    tasks: web::Data<dyn TaskRepository>,
    _access: EditAccess,
    path: web::Path<Uuid>,
) -> Result<HttpResponse, ApiError> {
    match assignment.clear_goal_owner(GoalId(*path)).await {
        Ok(goal) => Ok(HttpResponse::Ok().json(
            full_goal_response(
                &goal,
                closures.as_ref(),
                checkins.as_ref(),
                users.as_ref(),
                links.as_ref(),
                tasks.as_ref(),
            )
            .await?,
        )),
        Err(err) => Err(assignment_error_response(err)),
    }
}

/// Set Goal Measure
///
/// Set what a goal measures, when measuring starts and the expected check-in
/// rhythm (D24). The three settings are written together; an ordinary goal
/// update never touches them. Repeating the stored settings changes nothing
/// and leaves `updated_at` alone. A start date after the goal's current target
/// date is a 400, and a goal that already has check-ins cannot be switched
/// from a numeric measure to a yes/no outcome. Requires the Staff or Admin
/// role.
#[utoipa::path(
    put,
    path = "/api/goals/{id}/measure",
    tags = ["goals"],
    security(("session_cookie" = [])),
    params(("id" = Uuid, Path, description = "Goal identifier")),
    request_body = MeasureSettingsRequest,
    responses(
        (status = 200, description = "The goal with its new measure settings", body = GoalResponse),
        (
            status = 400,
            description = "The measure is invalid, or the start date is after the target date",
            body = ApiError
        ),
        (status = 401, description = "Missing or invalid session", body = ApiError),
        (status = 403, description = "Requires the Staff or Admin role", body = ApiError),
        (status = 404, description = "No goal with this id", body = ApiError),
        (
            status = 409,
            description =
                "The goal already has check-ins, so its measure cannot become yes/no, or the goal is closed (goal_closed)",
            body = ApiError
        )
    )
)]
#[allow(clippy::too_many_arguments)]
pub async fn set_goal_measure(
    measures: web::Data<GoalMeasureService>,
    closures: web::Data<GoalClosureService>,
    checkins: web::Data<GoalCheckinService>,
    users: web::Data<dyn UserRepository>,
    links: web::Data<dyn GoalMilestoneRepository>,
    tasks: web::Data<dyn TaskRepository>,
    _access: EditAccess,
    path: web::Path<Uuid>,
    body: web::Json<MeasureSettingsRequest>,
) -> Result<HttpResponse, ApiError> {
    let request = body.into_inner();
    let settings = MeasureSettings {
        measure: request.measure.try_into()?,
        start_date: request.start_date,
        checkin_cadence: request.checkin_cadence,
    };
    match measures.set_measure_settings(GoalId(*path), settings).await {
        Ok(goal) => Ok(HttpResponse::Ok().json(
            full_goal_response(
                &goal,
                closures.as_ref(),
                checkins.as_ref(),
                users.as_ref(),
                links.as_ref(),
                tasks.as_ref(),
            )
            .await?,
        )),
        Err(err) => Err(goal_measure_error_response(err)),
    }
}
