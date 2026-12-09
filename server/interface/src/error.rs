//! Shared helpers for building HTTP error responses, so every endpoint group
//! translates failures the same way.
//!
//! Every `/api/*` error response uses one envelope shape:
//! `{"error": {"code": ..., "message": ...}}`, where `code` is a stable
//! snake_case identifier clients can branch on and `message` is
//! human-readable.

use actix_web::{HttpResponse, ResponseError, http};
use application::account_links::AccountLinkError;
use application::assignment::AssignmentError;
use application::goal_checkins::GoalCheckinError;
use application::goal_closure::GoalClosureError;
use application::goal_measure::GoalMeasureError;
use application::goal_milestone_links::GoalMilestoneLinkError;
use application::goal_service::GoalWriteError;
use application::milestone_service::MilestoneServiceError;
use application::ports::RepositoryError;
use application::status_override::StatusOverrideError;
use application::task_comments::TaskCommentError;
use application::task_relations::TaskRelationError;
use application::task_service::TaskServiceError;
use application::task_status::TaskStatusError;
use serde::Serialize;
use std::time::Duration;
use utoipa::ToSchema;

/// The standard API error envelope. Handlers return it as the `Err` of a
/// `Result<HttpResponse, ApiError>`; the [`ResponseError`] impl turns it into
/// a JSON response with the matching status code.
#[derive(Debug, Serialize, ToSchema)]
pub struct ApiError {
    /// Stable snake_case error code (e.g. `"not_found"`).
    pub code: String,
    /// Human-readable explanation of what went wrong.
    pub message: String,
    /// How long the client should wait before retrying; set only on 429
    /// responses and rendered as the `Retry-After` header, never in the body.
    #[serde(skip)]
    #[schema(ignore)]
    retry_after: Option<Duration>,
}

impl std::fmt::Display for ApiError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}: {}", self.code, self.message)
    }
}

impl ApiError {
    /// 400 — the client sent invalid input.
    pub fn bad_request(message: impl Into<String>) -> Self {
        Self {
            code: "bad_request".to_owned(),
            message: message.into(),
            retry_after: None,
        }
    }

    /// 400 — a query-string parameter is missing or malformed (the message
    /// names the offending parameter).
    pub fn invalid_query(message: impl Into<String>) -> Self {
        Self {
            code: "invalid_query".to_owned(),
            message: message.into(),
            retry_after: None,
        }
    }

    /// 401 — the request carries no valid credentials (a failed login, or a
    /// missing/expired session cookie). Deliberately generic: it must not
    /// reveal whether an account with the given email exists.
    pub fn unauthorized() -> Self {
        Self {
            code: "unauthorized".to_owned(),
            message: "invalid credentials".to_owned(),
            retry_after: None,
        }
    }

    /// 403 — the request is authenticated, but the user's role does not allow
    /// the action.
    pub fn forbidden() -> Self {
        Self {
            code: "forbidden".to_owned(),
            message: "you do not have permission to do this".to_owned(),
            retry_after: None,
        }
    }

    /// 404 — the requested resource does not exist.
    pub fn not_found() -> Self {
        Self {
            code: "not_found".to_owned(),
            message: "not found".to_owned(),
            retry_after: None,
        }
    }

    /// 404 — no goal exists with the referenced id (the goal–milestone link
    /// routes answer with this rather than the generic `not_found`, so a
    /// client can tell which of the two ids it sent was the bad one).
    pub fn goal_not_found(message: impl Into<String>) -> Self {
        Self {
            code: "goal_not_found".to_owned(),
            message: message.into(),
            retry_after: None,
        }
    }

    /// 404 — no milestone exists with the referenced id (see
    /// [`ApiError::goal_not_found`]).
    pub fn milestone_not_found(message: impl Into<String>) -> Self {
        Self {
            code: "milestone_not_found".to_owned(),
            message: message.into(),
            retry_after: None,
        }
    }

    /// 404 — both entities exist but they are not linked (roadmap 3.18,
    /// D24): only a linked pair carries a check-in reminder.
    pub fn link_not_found() -> Self {
        Self {
            code: "link_not_found".to_owned(),
            message: "That milestone isn't linked to this goal.".to_owned(),
            retry_after: None,
        }
    }

    /// 404 — no task exists with the referenced id. The code stays the
    /// generic `not_found` the other task routes answer with; the message
    /// says which of the two ids named in the request was missing (the path
    /// task or the related one).
    pub fn task_not_found(message: impl Into<String>) -> Self {
        Self {
            code: "not_found".to_owned(),
            message: message.into(),
            retry_after: None,
        }
    }

    /// 404 — no relation with the referenced id exists, or it does not
    /// involve the task named in the path (reported the same way so its
    /// existence is not leaked).
    pub fn relation_not_found(message: impl Into<String>) -> Self {
        Self {
            code: "relation_not_found".to_owned(),
            message: message.into(),
            retry_after: None,
        }
    }

    /// 404 — no comment with the referenced id exists on the task named in
    /// the path. A comment that lives on another task is reported the same
    /// way, so its existence is not leaked (D20).
    pub fn comment_not_found(message: impl Into<String>) -> Self {
        Self {
            code: "comment_not_found".to_owned(),
            message: message.into(),
            retry_after: None,
        }
    }

    /// 404 — no check-in with the referenced id exists on the goal named in
    /// the path. A check-in that lives on another goal is reported the same
    /// way, so its existence is not leaked (D24).
    pub fn checkin_not_found(message: impl Into<String>) -> Self {
        Self {
            code: "checkin_not_found".to_owned(),
            message: message.into(),
            retry_after: None,
        }
    }

    /// 409 — the goal measures a yes/no outcome, so it takes no check-in
    /// (D24).
    pub fn measure_not_numeric(message: impl Into<String>) -> Self {
        Self {
            code: "measure_not_numeric".to_owned(),
            message: message.into(),
            retry_after: None,
        }
    }

    /// 409 — the goal already has check-ins, so its numeric measure cannot
    /// be traded for a yes/no outcome (D24).
    pub fn measure_has_checkins(message: impl Into<String>) -> Self {
        Self {
            code: "measure_has_checkins".to_owned(),
            message: message.into(),
            retry_after: None,
        }
    }

    /// 404 — no user with the referenced id exists (the assignee and owner
    /// routes answer with this rather than the generic `not_found`, so a
    /// client can tell which of the two ids it sent was the bad one).
    pub fn user_not_found(message: impl Into<String>) -> Self {
        Self {
            code: "user_not_found".to_owned(),
            message: message.into(),
            retry_after: None,
        }
    }

    /// 409 — the referenced user exists but is deactivated.
    pub fn user_deactivated(message: impl Into<String>) -> Self {
        Self {
            code: "user_deactivated".to_owned(),
            message: message.into(),
            retry_after: None,
        }
    }

    /// 409 — the goal is closed and every write to it is refused until an
    /// admin reopens it (roadmap 3.19, D24).
    pub fn goal_closed(message: impl Into<String>) -> Self {
        Self {
            code: "goal_closed".to_owned(),
            message: message.into(),
            retry_after: None,
        }
    }

    /// 409 — the goal already carries a current closure (roadmap 3.19, D24).
    pub fn goal_already_closed(message: impl Into<String>) -> Self {
        Self {
            code: "goal_already_closed".to_owned(),
            message: message.into(),
            retry_after: None,
        }
    }

    /// 409 — the goal was never closed, so there is nothing to reopen
    /// (roadmap 3.19, D24).
    pub fn goal_not_closed(message: impl Into<String>) -> Self {
        Self {
            code: "goal_not_closed".to_owned(),
            message: message.into(),
            retry_after: None,
        }
    }

    /// 409 — the operation conflicts with the current state (e.g. a duplicate).
    pub fn conflict(message: impl Into<String>) -> Self {
        Self {
            code: "conflict".to_owned(),
            message: message.into(),
            retry_after: None,
        }
    }

    /// 409 — an account with the referenced email already exists.
    pub fn account_exists(message: impl Into<String>) -> Self {
        Self {
            code: "account_exists".to_owned(),
            message: message.into(),
            retry_after: None,
        }
    }

    /// 409 — a group rule for this IdP group name already exists.
    pub fn group_rule_exists(message: impl Into<String>) -> Self {
        Self {
            code: "group_rule_exists".to_owned(),
            message: message.into(),
            retry_after: None,
        }
    }

    /// 409 — the user's role is managed by SSO group rules and cannot be
    /// changed by hand while any rule exists.
    pub fn role_managed_by_sso(message: impl Into<String>) -> Self {
        Self {
            code: "role_managed_by_sso".to_owned(),
            message: message.into(),
            retry_after: None,
        }
    }

    /// 409 — a relation of the same type already exists between the two tasks.
    pub fn relation_exists(message: impl Into<String>) -> Self {
        Self {
            code: "relation_exists".to_owned(),
            message: message.into(),
            retry_after: None,
        }
    }

    /// 409 — a blocking relation in the opposite direction already exists:
    /// the two tasks would block each other.
    pub fn reverse_relation_exists(message: impl Into<String>) -> Self {
        Self {
            code: "reverse_relation_exists".to_owned(),
            message: message.into(),
            retry_after: None,
        }
    }

    /// 400 — the one-time link in the request is unknown or no longer usable.
    /// One code and one message for all of them, so the answer never hints
    /// which.
    pub fn invalid_token(message: impl Into<String>) -> Self {
        Self {
            code: "invalid_token".to_owned(),
            message: message.into(),
            retry_after: None,
        }
    }

    /// 400 — the request referenced an entity that does not exist.
    pub fn invalid_reference(message: impl Into<String>) -> Self {
        Self {
            code: "invalid_reference".to_owned(),
            message: message.into(),
            retry_after: None,
        }
    }

    /// 400 — the relation links a task to itself.
    pub fn self_relation(message: impl Into<String>) -> Self {
        Self {
            code: "self_relation".to_owned(),
            message: message.into(),
            retry_after: None,
        }
    }

    /// 500 — something went wrong server-side. The message is generic on
    /// purpose: internals are not leaked to clients.
    pub fn internal_error() -> Self {
        Self {
            code: "internal_error".to_owned(),
            message: "internal server error".to_owned(),
            retry_after: None,
        }
    }

    /// 429 — the client has made too many attempts in a short period. The
    /// message is deliberately generic: it says neither which limit was hit
    /// nor how many attempts remain, and `retry_after` (rendered as the
    /// `Retry-After` header) reaches the end of the current window.
    pub fn rate_limited(retry_after: Duration) -> Self {
        Self {
            code: "rate_limited".to_owned(),
            message: "Too many attempts. Try again later.".to_owned(),
            retry_after: Some(retry_after),
        }
    }
}

impl ResponseError for ApiError {
    fn status_code(&self) -> http::StatusCode {
        match self.code.as_str() {
            "unauthorized" => http::StatusCode::UNAUTHORIZED,
            "forbidden" => http::StatusCode::FORBIDDEN,
            "not_found"
            | "goal_not_found"
            | "milestone_not_found"
            | "link_not_found"
            | "relation_not_found"
            | "comment_not_found"
            | "checkin_not_found"
            | "user_not_found" => http::StatusCode::NOT_FOUND,
            "rate_limited" => http::StatusCode::TOO_MANY_REQUESTS,
            "conflict"
            | "account_exists"
            | "group_rule_exists"
            | "role_managed_by_sso"
            | "relation_exists"
            | "reverse_relation_exists"
            | "user_deactivated"
            | "measure_not_numeric"
            | "measure_has_checkins"
            | "goal_closed"
            | "goal_already_closed"
            | "goal_not_closed" => http::StatusCode::CONFLICT,
            "internal_error" => http::StatusCode::INTERNAL_SERVER_ERROR,
            // bad_request, invalid_query, invalid_reference, invalid_token, and any unknown code
            _ => http::StatusCode::BAD_REQUEST,
        }
    }

    fn error_response(&self) -> HttpResponse {
        let mut res = HttpResponse::build(self.status_code());
        if let Some(retry_after) = self.retry_after {
            // Whole seconds, rounded up: a client that waits this long is
            // never still inside the window.
            res.insert_header((
                http::header::RETRY_AFTER,
                retry_after.as_millis().div_ceil(1000).max(1) as u32,
            ));
        }
        res.json(serde_json::json!({ "error": self }))
    }
}

/// Translate a [`RepositoryError`] into the [`ApiError`] it renders as:
/// `NotFound` -> 404, `Conflict` -> 409 (detail surfaced),
/// `InvalidReference` -> 400 (detail surfaced), `Unexpected` -> 500
/// (generic message — internals are not leaked to clients).
pub fn repo_error_response(err: RepositoryError) -> ApiError {
    match err {
        RepositoryError::NotFound => ApiError::not_found(),
        RepositoryError::Conflict(detail) => ApiError::conflict(detail),
        RepositoryError::InvalidReference(detail) => ApiError::invalid_reference(detail),
        RepositoryError::Unexpected(_) => ApiError::internal_error(),
    }
}

/// Translate an [`AccountLinkError`] into the [`ApiError`] it renders as:
/// an unusable link -> 400 `invalid_token` (one answer for unknown, expired,
/// used and revoked alike), bad input -> 400 `bad_request`, a registered
/// email -> 409 `account_exists`, the remaining policy rejections -> 409
/// `conflict` with the service's message, a missing id -> 404. Repository
/// failures map like any other; a hash failure is a 500 whose detail is
/// logged server-side only (never a token or a link).
pub fn account_link_error_response(error: AccountLinkError) -> ApiError {
    match error {
        AccountLinkError::InvalidToken => ApiError::invalid_token(error.to_string()),
        AccountLinkError::InvalidEmail(_) | AccountLinkError::PasswordTooShort => {
            ApiError::bad_request(error.to_string())
        }
        AccountLinkError::EmailAlreadyRegistered => ApiError::account_exists(error.to_string()),
        AccountLinkError::NotFound => ApiError::not_found(),
        AccountLinkError::Repository(err) => repo_error_response(err),
        AccountLinkError::Hash(err) => {
            eprintln!("password hashing failed: {err}");
            ApiError::internal_error()
        }
        other => ApiError::conflict(other.to_string()),
    }
}

/// Translate a [`StatusOverrideError`] into the [`ApiError`] it renders as:
/// a missing goal or milestone -> 404, repository failures map like any
/// other.
pub fn status_override_error_response(error: StatusOverrideError) -> ApiError {
    match error {
        StatusOverrideError::NotFound => ApiError::not_found(),
        StatusOverrideError::GoalClosed => ApiError::goal_closed(GOAL_CLOSED_MESSAGE),
        StatusOverrideError::Repository(err) => repo_error_response(err),
    }
}

/// Translate a [`TaskStatusError`] into the [`ApiError`] it renders as:
/// a missing task -> 404 (the generic `not_found` code the other task routes
/// answer with), repository failures map like any other.
pub fn task_status_error_response(error: TaskStatusError) -> ApiError {
    match error {
        TaskStatusError::NotFound => ApiError::not_found(),
        TaskStatusError::Repository(err) => repo_error_response(err),
    }
}

/// Translate a [`TaskServiceError`] into the [`ApiError`] it renders as:
/// a missing task -> 404 (the generic `not_found` code the other task routes
/// answer with), repository failures map like any other.
pub fn task_service_error_response(error: TaskServiceError) -> ApiError {
    match error {
        TaskServiceError::NotFound => ApiError::not_found(),
        TaskServiceError::Repository(err) => repo_error_response(err),
    }
}

/// Translate a [`MilestoneServiceError`] into the [`ApiError`] it renders as:
/// a missing milestone -> 404, repository failures map like any other.
pub fn milestone_service_error_response(error: MilestoneServiceError) -> ApiError {
    match error {
        MilestoneServiceError::NotFound => ApiError::not_found(),
        MilestoneServiceError::Repository(err) => repo_error_response(err),
    }
}

/// Translate a [`GoalMilestoneLinkError`] into the [`ApiError`] it renders as:
/// a missing goal or milestone -> 404 with the distinct code that names which
/// one, an unlinked pair -> 404 `link_not_found`, repository failures map
/// like any other.
pub fn goal_milestone_link_error_response(error: GoalMilestoneLinkError) -> ApiError {
    match error {
        GoalMilestoneLinkError::GoalNotFound => ApiError::goal_not_found(error.to_string()),
        GoalMilestoneLinkError::MilestoneNotFound => {
            ApiError::milestone_not_found(error.to_string())
        }
        GoalMilestoneLinkError::LinkNotFound => ApiError::link_not_found(),
        GoalMilestoneLinkError::GoalClosed => ApiError::goal_closed(GOAL_CLOSED_MESSAGE),
        GoalMilestoneLinkError::Repository(err) => repo_error_response(err),
    }
}

/// Translate an [`AssignmentError`] into the [`ApiError`] it renders as:
/// a missing task, goal or milestone -> 404 (the generic `not_found` code
/// the other routes answer with), an unknown user -> 404 `user_not_found`,
/// a deactivated user -> 409 `user_deactivated`, repository failures map
/// like any other.
pub fn assignment_error_response(error: AssignmentError) -> ApiError {
    match error {
        AssignmentError::NotFound => ApiError::not_found(),
        AssignmentError::UserNotFound => ApiError::user_not_found(error.to_string()),
        AssignmentError::UserDeactivated => ApiError::user_deactivated(error.to_string()),
        AssignmentError::GoalClosed => ApiError::goal_closed(GOAL_CLOSED_MESSAGE),
        AssignmentError::Repository(err) => repo_error_response(err),
    }
}

/// Translate a [`TaskRelationError`] into the [`ApiError`] it renders as:
/// a missing task -> 404 (the message names which of the two ids was
/// missing), a missing or unrelated relation -> 404 `relation_not_found`,
/// a self-relation -> 400, a duplicate or reverse-blocking relation -> 409.
/// Repository failures map like any other.
pub fn task_relation_error_response(error: TaskRelationError) -> ApiError {
    match error {
        TaskRelationError::TaskNotFound(_) => ApiError::task_not_found(error.to_string()),
        TaskRelationError::RelationNotFound => ApiError::relation_not_found(error.to_string()),
        TaskRelationError::SelfRelation => ApiError::self_relation(error.to_string()),
        TaskRelationError::RelationExists => ApiError::relation_exists(error.to_string()),
        TaskRelationError::ReverseRelationExists => {
            ApiError::reverse_relation_exists("the opposite blocking relationship already exists")
        }
        TaskRelationError::Repository(err) => repo_error_response(err),
    }
}

/// The plain-language 400 when a goal's start date falls after its target
/// date (D24): the same answer from create, ordinary update and the measure
/// settings — the date rule is one rule, so it reads as one sentence.
pub(crate) const START_AFTER_TARGET_MESSAGE: &str =
    "The target date can't be before the start date. The start date is today unless you set one.";

/// The plain-language 409 when a goal that already has check-ins would be
/// switched to a yes/no outcome (D24): the recorded values would measure
/// nothing.
pub(crate) const MEASURE_HAS_CHECKINS_MESSAGE: &str =
    "This goal already has check-ins, so it can't be switched to yes/no. Remove them first.";

/// The plain-language 409 when a check-in is recorded against a yes/no
/// goal, which has no value to record (D24).
pub(crate) const MEASURE_NOT_NUMERIC_MESSAGE: &str =
    "This goal is a yes/no goal, so it doesn't take check-ins.";

/// The plain-language 400 when a check-in claims a measurement dated after
/// today (D24).
pub(crate) const FUTURE_MEASURED_ON_MESSAGE: &str = "The measured-on date can't be in the future.";

/// The plain-language 409 when any write touches a closed goal (D24): the
/// close-out record is protected until an admin reopens it.
pub(crate) const GOAL_CLOSED_MESSAGE: &str = "This goal is closed. An administrator can reopen it.";

/// The plain-language 409 when closing a goal that already carries a current
/// closure (D24): it must be reopened first.
pub(crate) const GOAL_ALREADY_CLOSED_MESSAGE: &str = "This goal is already closed.";

/// The plain-language 409 when reopening a goal that was never closed (D24).
pub(crate) const GOAL_NOT_CLOSED_MESSAGE: &str = "This goal isn't closed.";

/// The plain-language 400 when a closing note is longer than the record
/// allows (D24).
pub(crate) const CLOSURE_NOTE_MESSAGE: &str = "The closing note can be at most 2000 characters.";

/// The plain-language 400 when a reopen reason is blank or too long (D24):
/// reopening a protected record must say why.
pub(crate) const REOPEN_REASON_MESSAGE: &str =
    "A reason is required to reopen a goal, up to 1000 characters.";

/// Translate a [`GoalMeasureError`] into the [`ApiError`] it renders as: a
/// missing goal -> 404 `goal_not_found`, a start date after the target -> 400
/// with the shared plain-language date message, a numeric measure with
/// check-ins traded for a yes/no outcome -> 409 `measure_has_checkins`.
/// Repository failures map like any other.
pub fn goal_measure_error_response(error: GoalMeasureError) -> ApiError {
    match error {
        GoalMeasureError::GoalNotFound => ApiError::goal_not_found(error.to_string()),
        GoalMeasureError::GoalClosed => ApiError::goal_closed(GOAL_CLOSED_MESSAGE),
        GoalMeasureError::InvalidDates(_) => ApiError::bad_request(START_AFTER_TARGET_MESSAGE),
        GoalMeasureError::MeasureHasCheckins => {
            ApiError::measure_has_checkins(MEASURE_HAS_CHECKINS_MESSAGE)
        }
        GoalMeasureError::Repository(err) => repo_error_response(err),
    }
}

/// Translate a [`GoalCheckinError`] into the [`ApiError`] it renders as: a
/// missing goal -> 404 `goal_not_found`, a missing or off-goal check-in -> 404
/// `checkin_not_found` (no existence leak, the comment rule), a yes/no goal
/// -> 409 `measure_not_numeric`, an invalid value, a future measured-on date
/// or an over-long note -> 400 with a plain-language message. Repository
/// failures map like any other.
pub fn goal_checkin_error_response(error: GoalCheckinError) -> ApiError {
    match error {
        GoalCheckinError::GoalNotFound => ApiError::goal_not_found(error.to_string()),
        GoalCheckinError::GoalClosed => ApiError::goal_closed(GOAL_CLOSED_MESSAGE),
        GoalCheckinError::CheckinNotFound => ApiError::checkin_not_found(error.to_string()),
        GoalCheckinError::NotNumeric => ApiError::measure_not_numeric(MEASURE_NOT_NUMERIC_MESSAGE),
        GoalCheckinError::InvalidValue => ApiError::bad_request(error.to_string()),
        GoalCheckinError::FutureDate => ApiError::bad_request(FUTURE_MEASURED_ON_MESSAGE),
        GoalCheckinError::InvalidNote(_) => ApiError::bad_request(error.to_string()),
        GoalCheckinError::Repository(err) => repo_error_response(err),
    }
}

/// Translate a [`GoalClosureError`] into the [`ApiError`] it renders as: a
/// missing goal -> 404 `goal_not_found`, closing an already-closed goal ->
/// 409 `goal_already_closed`, reopening a goal that was never closed -> 409
/// `goal_not_closed`, an over-long closing note or a blank/over-long reopen
/// reason -> 400 with a plain-language message. Repository failures map like
/// any other (D24).
pub fn goal_closure_error_response(error: GoalClosureError) -> ApiError {
    match error {
        GoalClosureError::GoalNotFound => ApiError::goal_not_found(error.to_string()),
        GoalClosureError::AlreadyClosed => {
            ApiError::goal_already_closed(GOAL_ALREADY_CLOSED_MESSAGE)
        }
        GoalClosureError::NotClosed => ApiError::goal_not_closed(GOAL_NOT_CLOSED_MESSAGE),
        GoalClosureError::InvalidNote(_) => ApiError::bad_request(CLOSURE_NOTE_MESSAGE),
        GoalClosureError::InvalidReason(_) => ApiError::bad_request(REOPEN_REASON_MESSAGE),
        GoalClosureError::Repository(err) => repo_error_response(err),
    }
}

/// Translate a [`GoalWriteError`] into the [`ApiError`] it renders as: a
/// missing goal -> 404 (the generic `not_found` code the goal routes answer
/// with), a closed goal -> 409 `goal_closed` (D24), a start date after the
/// target -> 400 with the shared plain-language date message. Repository
/// failures map like any other.
pub fn goal_write_error_response(error: GoalWriteError) -> ApiError {
    match error {
        GoalWriteError::GoalNotFound => ApiError::not_found(),
        GoalWriteError::GoalClosed => ApiError::goal_closed(GOAL_CLOSED_MESSAGE),
        GoalWriteError::InvalidDates(_) => ApiError::bad_request(START_AFTER_TARGET_MESSAGE),
        GoalWriteError::Repository(err) => repo_error_response(err),
    }
}

/// Translate a [`TaskCommentError`] into the [`ApiError`] it renders as:
/// a missing task -> 404 (the generic `not_found` code the other task routes
/// answer with, the message says which id was missing), a missing or
/// off-task comment -> 404 `comment_not_found`, an ownership refusal -> 403,
/// a blank or over-long body -> 400 (the same validation code the SSO
/// group-rule name uses). Repository failures map like any other.
pub fn task_comment_error_response(error: TaskCommentError) -> ApiError {
    match error {
        TaskCommentError::TaskNotFound => ApiError::task_not_found(error.to_string()),
        TaskCommentError::CommentNotFound => ApiError::comment_not_found(error.to_string()),
        TaskCommentError::InvalidBody(_) => ApiError::bad_request(error.to_string()),
        TaskCommentError::Forbidden => ApiError::forbidden(),
        TaskCommentError::Repository(err) => repo_error_response(err),
    }
}
