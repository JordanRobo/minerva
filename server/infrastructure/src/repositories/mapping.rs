//! Conversions between domain types and their Postgres column values.
//!
//! Goals and milestones store their automatic status in a `status` column
//! and an optional manual override in `status_override`; the legacy
//! `status_source` column is kept for readers that query the database
//! directly, so writes fill it with the source derived from the override,
//! but reads ignore it. Tasks, task relations, and progress snapshots
//! store their enums as plain TEXT columns. These functions are the one
//! place that translation happens, so repository code never matches on raw
//! strings itself.

use chrono::{DateTime, NaiveDate, Utc};
use uuid::Uuid;

use application::ports::RepositoryError;
use domain::{
    AccountToken, AccountTokenId, AccountTokenKind, CheckinCadence, DeliverySnapshot, Goal,
    GoalCheckin, GoalCheckinId, GoalClosure, GoalClosureId, GoalId, GoalMeasure, GoalOutcome,
    GoalReopen, Milestone, MilestoneId, NewSnapshot, ProgressSnapshot, ProgressSnapshotId,
    ProgressTarget, Role, Session, SessionId, SnapshotReason, SsoGroupRule, SsoGroupRuleId, Status,
    StatusSource, Task, TaskComment, TaskCommentId, TaskId, TaskRelation, TaskRelationId,
    TaskRelationType, TaskStatus, User, UserId, UserIdentity, UserIdentityId,
};

/// A row of the `goals` table: id, title, description, status,
/// status_source, target_date, created_at, updated_at, status_override,
/// owner_id, measure_kind, measure_unit, measure_start_value,
/// measure_target_value, start_date, checkin_cadence — in that order.
/// `status_override` is `None` while no manual override is set; `owner_id`
/// is `None` while the goal has no owner (D17). Every goal has a measure
/// (D24): the three measure value columns are all `None` for a yes/no
/// measure, all set for a numeric one (the table's CHECK constraint).
pub type GoalRow = (
    Uuid,
    String,
    Option<String>,
    String,
    String,
    Option<NaiveDate>,
    DateTime<Utc>,
    DateTime<Utc>,
    Option<String>,
    Option<Uuid>,
    String,
    Option<String>,
    Option<f64>,
    Option<f64>,
    NaiveDate,
    String,
);

/// A row of the `milestones` table: id, title, description, status,
/// status_source, target_date, created_at, updated_at, status_override,
/// owner_id, completed_at — in that order. (Milestones have no measure
/// columns; only goals do, D24.)
pub type MilestoneRow = (
    Uuid,
    String,
    Option<String>,
    String,
    String,
    Option<NaiveDate>,
    DateTime<Utc>,
    DateTime<Utc>,
    Option<String>,
    Option<Uuid>,
    Option<DateTime<Utc>>,
);

/// The value stored in a `status` column for [`Status`].
pub fn status_to_db(status: Status) -> &'static str {
    match status {
        Status::OnTrack => "on_track",
        Status::AtRisk => "at_risk",
        Status::OffTrack => "off_track",
        Status::Complete => "complete",
    }
}

/// The value stored in a `status_source` column for [`StatusSource`].
pub fn status_source_to_db(source: StatusSource) -> &'static str {
    match source {
        StatusSource::Computed => "computed",
        StatusSource::ManualOverride => "manual_override",
    }
}

/// The [`StatusSource`] stored in a `status_source` column. Unknown values
/// are reported like [`status_from_db`]'s: the CHECK constraints should make
/// them impossible.
pub fn status_source_from_db(source: &str) -> Result<StatusSource, RepositoryError> {
    match source {
        "computed" => Ok(StatusSource::Computed),
        "manual_override" => Ok(StatusSource::ManualOverride),
        other => Err(RepositoryError::Unexpected(format!(
            "unknown status_source value {other:?} in database"
        ))),
    }
}

/// The [`Status`] stored in a `status` column.
///
/// A value that matches no known variant is a data-integrity problem — the
/// CHECK constraints should make it impossible — so it is reported as
/// [`RepositoryError::Unexpected`] rather than guessed at.
pub fn status_from_db(status: &str) -> Result<Status, RepositoryError> {
    match status {
        "on_track" => Ok(Status::OnTrack),
        "at_risk" => Ok(Status::AtRisk),
        "off_track" => Ok(Status::OffTrack),
        "complete" => Ok(Status::Complete),
        other => Err(RepositoryError::Unexpected(format!(
            "unknown status value {other:?} in database"
        ))),
    }
}

/// Build a [`Goal`] from a `goals` row. The legacy `status_source` column is
/// ignored on read: the source is derived from the override.
pub fn goal_from_row(row: GoalRow) -> Result<Goal, RepositoryError> {
    let (
        id,
        title,
        description,
        status,
        _status_source,
        target_date,
        created_at,
        updated_at,
        status_override,
        owner_id,
        measure_kind,
        measure_unit,
        measure_start_value,
        measure_target_value,
        start_date,
        checkin_cadence,
    ) = row;
    Ok(Goal {
        id: GoalId(id),
        title,
        description,
        status: status_from_db(&status)?,
        status_override: status_override.as_deref().map(status_from_db).transpose()?,
        target_date,
        owner_id: owner_id.map(UserId),
        measure: measure_from_db(
            &measure_kind,
            measure_unit,
            measure_start_value,
            measure_target_value,
        )?,
        start_date,
        checkin_cadence: checkin_cadence_from_db(&checkin_cadence)?,
        created_at,
        updated_at,
    })
}

/// The value stored in a `measure_kind` column, with the unit and value
/// columns beside it: `(measure_kind, measure_unit, measure_start_value,
/// measure_target_value)` — all `None` for a yes/no measure, all set for a
/// numeric one (the table's CHECK constraint, D24).
pub fn measure_to_db(
    measure: &GoalMeasure,
) -> (&'static str, Option<&str>, Option<f64>, Option<f64>) {
    match measure {
        GoalMeasure::YesNo => ("yes_no", None, None, None),
        GoalMeasure::Numeric {
            unit,
            start_value,
            target_value,
        } => (
            "numeric",
            Some(unit.as_str()),
            Some(*start_value),
            Some(*target_value),
        ),
    }
}

/// The [`GoalMeasure`] stored in the measure columns. Every goal has one
/// (D24); a kind set without its columns — or an unknown kind — violates
/// the table's CHECK constraint and is a data-integrity problem, so it is
/// reported rather than guessed at.
pub fn measure_from_db(
    kind: &str,
    unit: Option<String>,
    start_value: Option<f64>,
    target_value: Option<f64>,
) -> Result<GoalMeasure, RepositoryError> {
    match (kind, unit, start_value, target_value) {
        ("yes_no", _, _, _) => Ok(GoalMeasure::YesNo),
        ("numeric", Some(unit), Some(start_value), Some(target_value)) => {
            GoalMeasure::numeric(&unit, start_value, target_value)
                .map_err(|err| RepositoryError::Unexpected(err.to_string()))
        }
        (kind, _, _, _) => Err(RepositoryError::Unexpected(format!(
            "measure row with kind {kind:?} violates the measure invariants"
        ))),
    }
}

/// The value stored in a `checkin_cadence` column for [`CheckinCadence`].
pub fn checkin_cadence_to_db(cadence: CheckinCadence) -> &'static str {
    match cadence {
        CheckinCadence::None => "none",
        CheckinCadence::Weekly => "weekly",
        CheckinCadence::Fortnightly => "fortnightly",
        CheckinCadence::Monthly => "monthly",
        CheckinCadence::Termly => "termly",
    }
}

/// The [`CheckinCadence`] stored in a `checkin_cadence` column. Unknown
/// values are reported like [`status_from_db`]'s: the CHECK constraint
/// should make them impossible.
pub fn checkin_cadence_from_db(cadence: &str) -> Result<CheckinCadence, RepositoryError> {
    match cadence {
        "none" => Ok(CheckinCadence::None),
        "weekly" => Ok(CheckinCadence::Weekly),
        "fortnightly" => Ok(CheckinCadence::Fortnightly),
        "monthly" => Ok(CheckinCadence::Monthly),
        "termly" => Ok(CheckinCadence::Termly),
        other => Err(RepositoryError::Unexpected(format!(
            "unknown checkin_cadence value {other:?} in database"
        ))),
    }
}

/// A row of the `goal_checkins` table: id, goal_id, value, measured_on,
/// note, entered_by, created_at, updated_at — in that order. `entered_by`
/// is `None` when the person who entered the check-in has since been
/// deleted (ON DELETE SET NULL, like D17).
pub type GoalCheckinRow = (
    Uuid,
    Uuid,
    f64,
    NaiveDate,
    Option<String>,
    Option<Uuid>,
    DateTime<Utc>,
    DateTime<Utc>,
);

/// Build a [`GoalCheckin`] from a `goal_checkins` row.
pub fn goal_checkin_from_row(row: GoalCheckinRow) -> Result<GoalCheckin, RepositoryError> {
    let (id, goal_id, value, measured_on, note, entered_by, created_at, updated_at) = row;
    Ok(GoalCheckin {
        id: GoalCheckinId(id),
        goal_id: GoalId(goal_id),
        value,
        measured_on,
        note,
        entered_by: entered_by.map(UserId),
        created_at,
        updated_at,
    })
}

/// The value stored in a `goal_closures.outcome` column (D24).
pub fn outcome_to_db(outcome: GoalOutcome) -> &'static str {
    match outcome {
        GoalOutcome::Achieved => "achieved",
        GoalOutcome::NotAchieved => "not_achieved",
    }
}

/// The [`GoalOutcome`] stored in an outcome column. Unknown values are
/// reported like [`status_from_db`]'s: the CHECK constraint should make them
/// impossible.
pub fn outcome_from_db(outcome: &str) -> Result<GoalOutcome, RepositoryError> {
    match outcome {
        "achieved" => Ok(GoalOutcome::Achieved),
        "not_achieved" => Ok(GoalOutcome::NotAchieved),
        other => Err(RepositoryError::Unexpected(format!(
            "unknown closure outcome value {other:?} in database"
        ))),
    }
}

/// A row of the `goal_closures` table: id, goal_id, outcome, note,
/// closed_by, closed_at, final_value, measure_kind, measure_unit,
/// measure_start_value, measure_target_value, start_date, target_date,
/// milestones_total, milestones_done, tasks_total, tasks_done, reopened_at,
/// reopened_by, reopen_reason — in that order. `closed_by` and `reopened_by`
/// are `None` when those people have since been deleted (ON DELETE SET
/// NULL, like D17); the reopen fields are all `None` together while the
/// closure is current (the table's CHECK, D24).
#[allow(clippy::type_complexity)]
pub type GoalClosureRow = (
    Uuid,
    Uuid,
    String,
    Option<String>,
    Option<Uuid>,
    DateTime<Utc>,
    Option<f64>,
    String,
    Option<String>,
    Option<f64>,
    Option<f64>,
    NaiveDate,
    Option<NaiveDate>,
    i32,
    i32,
    i32,
    i32,
    Option<DateTime<Utc>>,
    Option<Uuid>,
    Option<String>,
);

/// Build a [`GoalClosure`] from a `goal_closures` row. The frozen invariants
/// were checked at write time (the table's CHECKs); a row that violates them
/// is a data-integrity problem and is reported, never guessed at.
#[allow(clippy::too_many_arguments)]
pub fn goal_closure_from_row(row: GoalClosureRow) -> Result<GoalClosure, RepositoryError> {
    let (
        id,
        goal_id,
        outcome,
        note,
        closed_by,
        closed_at,
        final_value,
        measure_kind,
        measure_unit,
        measure_start_value,
        measure_target_value,
        start_date,
        target_date,
        milestones_total,
        milestones_done,
        tasks_total,
        tasks_done,
        reopened_at,
        reopened_by,
        reopen_reason,
    ) = row;
    if let Some(value) = final_value
        && !value.is_finite()
    {
        return Err(RepositoryError::Unexpected(
            "frozen final value is not finite".to_owned(),
        ));
    }
    let count = |value: i32| -> Result<u32, RepositoryError> {
        u32::try_from(value).map_err(|_| {
            RepositoryError::Unexpected("delivery count is negative in database".to_owned())
        })
    };
    let delivery = DeliverySnapshot::new(
        count(milestones_total)?,
        count(milestones_done)?,
        count(tasks_total)?,
        count(tasks_done)?,
    )
    .map_err(|err| RepositoryError::Unexpected(err.to_string()))?;
    let reopen = match (reopened_at, reopened_by, reopen_reason) {
        (Some(reopened_at), by, Some(reason)) => Some(GoalReopen {
            reopened_at,
            reopened_by: by.map(UserId),
            reason,
        }),
        (None, None, None) => None,
        _ => {
            return Err(RepositoryError::Unexpected(
                "reopen row with when and why out of step".to_owned(),
            ));
        }
    };
    Ok(GoalClosure {
        id: GoalClosureId(id),
        goal_id: GoalId(goal_id),
        outcome: outcome_from_db(&outcome)?,
        note,
        closed_by: closed_by.map(UserId),
        closed_at,
        final_value,
        measure: measure_from_db(
            &measure_kind,
            measure_unit,
            measure_start_value,
            measure_target_value,
        )?,
        start_date,
        target_date,
        delivery,
        reopen,
    })
}

/// Build a [`Milestone`] from a `milestones` row. The legacy `status_source`
/// column is ignored on read: the source is derived from the override.
pub fn milestone_from_row(row: MilestoneRow) -> Result<Milestone, RepositoryError> {
    let (
        id,
        title,
        description,
        status,
        _status_source,
        target_date,
        created_at,
        updated_at,
        status_override,
        owner_id,
        completed_at,
    ) = row;
    Ok(Milestone {
        id: MilestoneId(id),
        title,
        description,
        status: status_from_db(&status)?,
        status_override: status_override.as_deref().map(status_from_db).transpose()?,
        target_date,
        owner_id: owner_id.map(UserId),
        completed_at,
        created_at,
        updated_at,
    })
}

/// A row of the `tasks` table: id, milestone_id, title, description,
/// status, target_date, created_at, updated_at, assignee_id — in that order.
/// `assignee_id` is `None` while the task has no assignee (D17).
pub type TaskRow = (
    Uuid,
    Option<Uuid>,
    String,
    Option<String>,
    String,
    Option<NaiveDate>,
    DateTime<Utc>,
    DateTime<Utc>,
    Option<Uuid>,
);

/// The value stored in a `tasks.status` column for [`TaskStatus`].
pub fn task_status_to_db(status: TaskStatus) -> &'static str {
    match status {
        TaskStatus::Backlog => "backlog",
        TaskStatus::ToDo => "to_do",
        TaskStatus::InProgress => "in_progress",
        TaskStatus::Done => "done",
    }
}

/// The [`TaskStatus`] stored in a `tasks.status` column.
pub fn task_status_from_db(status: &str) -> Result<TaskStatus, RepositoryError> {
    match status {
        "backlog" => Ok(TaskStatus::Backlog),
        "to_do" => Ok(TaskStatus::ToDo),
        "in_progress" => Ok(TaskStatus::InProgress),
        "done" => Ok(TaskStatus::Done),
        other => Err(RepositoryError::Unexpected(format!(
            "unknown task status value {other:?} in database"
        ))),
    }
}

/// Build a [`Task`] from a `tasks` row.
pub fn task_from_row(row: TaskRow) -> Result<Task, RepositoryError> {
    let (
        id,
        milestone_id,
        title,
        description,
        status,
        target_date,
        created_at,
        updated_at,
        assignee_id,
    ) = row;
    Ok(Task {
        id: TaskId(id),
        milestone_id: milestone_id.map(MilestoneId),
        title,
        description,
        status: task_status_from_db(&status)?,
        target_date,
        assignee_id: assignee_id.map(UserId),
        created_at,
        updated_at,
    })
}

/// A row of the `task_comments` table: id, task_id, author_id, body,
/// created_at, updated_at — in that order. `author_id` is `None` when the
/// author's user has since been deleted (ON DELETE SET NULL, D20).
pub type TaskCommentRow = (
    Uuid,
    Uuid,
    Option<Uuid>,
    String,
    DateTime<Utc>,
    DateTime<Utc>,
);

/// Build a [`TaskComment`] from a `task_comments` row.
pub fn task_comment_from_row(row: TaskCommentRow) -> Result<TaskComment, RepositoryError> {
    let (id, task_id, author_id, body, created_at, updated_at) = row;
    Ok(TaskComment {
        id: TaskCommentId(id),
        task_id: TaskId(task_id),
        author_id: author_id.map(UserId),
        body,
        created_at,
        updated_at,
    })
}

/// A row of the `task_relations` table: id, source_task_id,
/// target_task_id, relation_type, created_at — in that order.
pub type TaskRelationRow = (Uuid, Uuid, Uuid, String, DateTime<Utc>);

/// The value stored in a `relation_type` column for [`TaskRelationType`].
///
/// [`TaskRelationType`] is `#[non_exhaustive]`, so the wildcard arm is
/// required: a variant added to `domain` later has no database
/// representation until one is chosen here, and storing an invented string
/// would corrupt data, so it is reported instead.
pub fn relation_type_to_db(
    relation_type: TaskRelationType,
) -> Result<&'static str, RepositoryError> {
    match relation_type {
        TaskRelationType::Blocks => Ok("blocks"),
        TaskRelationType::BlockedBy => Ok("blocked_by"),
        TaskRelationType::RelatesTo => Ok("relates_to"),
        _ => Err(RepositoryError::Unexpected(format!(
            "no database representation for relation type {relation_type:?}"
        ))),
    }
}

/// The [`TaskRelationType`] stored in a `relation_type` column.
pub fn relation_type_from_db(relation_type: &str) -> Result<TaskRelationType, RepositoryError> {
    match relation_type {
        "blocks" => Ok(TaskRelationType::Blocks),
        "blocked_by" => Ok(TaskRelationType::BlockedBy),
        "relates_to" => Ok(TaskRelationType::RelatesTo),
        other => Err(RepositoryError::Unexpected(format!(
            "unknown relation_type value {other:?} in database"
        ))),
    }
}

/// Build a [`TaskRelation`] from a `task_relations` row.
pub fn task_relation_from_row(row: TaskRelationRow) -> Result<TaskRelation, RepositoryError> {
    let (id, source_task_id, target_task_id, relation_type, created_at) = row;
    Ok(TaskRelation {
        id: TaskRelationId(id),
        source_task_id: TaskId(source_task_id),
        target_task_id: TaskId(target_task_id),
        relation_type: relation_type_from_db(&relation_type)?,
        created_at,
    })
}

/// The value stored in a `reason` column for [`SnapshotReason`].
pub fn snapshot_reason_to_db(reason: SnapshotReason) -> &'static str {
    match reason {
        SnapshotReason::Daily => "daily",
        SnapshotReason::ManualChange => "manual_change",
    }
}

/// The [`SnapshotReason`] stored in a `reason` column. Unknown values are
/// reported like [`status_from_db`]'s: the CHECK constraints should make
/// them impossible.
pub fn snapshot_reason_from_db(reason: &str) -> Result<SnapshotReason, RepositoryError> {
    match reason {
        "daily" => Ok(SnapshotReason::Daily),
        "manual_change" => Ok(SnapshotReason::ManualChange),
        other => Err(RepositoryError::Unexpected(format!(
            "unknown reason value {other:?} in database"
        ))),
    }
}

/// A row of the `progress_snapshots` table: id, goal_id, milestone_id,
/// taken_at, status, status_source, reason, percent_complete — in that
/// order. The stored `snapshot_date` is a pure function of `taken_at` (its
/// UTC calendar day), so it is not selected: the domain re-derives it.
pub type ProgressSnapshotRow = (
    Uuid,
    Option<Uuid>,
    Option<Uuid>,
    DateTime<Utc>,
    String,
    String,
    String,
    Option<i16>,
);

/// Build a [`ProgressSnapshot`] from a `progress_snapshots` row.
///
/// The row is reconstructed through [`NewSnapshot::new`] so the 0..=100
/// `percent_complete` invariant is enforced in Rust as well as by the
/// database CHECK constraint.
pub fn progress_snapshot_from_row(
    row: ProgressSnapshotRow,
) -> Result<ProgressSnapshot, RepositoryError> {
    let (id, goal_id, milestone_id, taken_at, status, source, reason, percent_complete) = row;
    // The CHECK constraint says exactly one of the two is set; a row that
    // violates it is a data-integrity problem, not something to guess at.
    let target = match (goal_id, milestone_id) {
        (Some(goal_id), None) => ProgressTarget::Goal(GoalId(goal_id)),
        (None, Some(milestone_id)) => ProgressTarget::Milestone(MilestoneId(milestone_id)),
        _ => {
            return Err(RepositoryError::Unexpected(
                "progress snapshot must reference exactly one of a goal or a milestone".to_owned(),
            ));
        }
    };
    let percent_complete = match percent_complete {
        Some(value) => Some(u8::try_from(value).map_err(|_| {
            RepositoryError::Unexpected(format!("percent_complete out of range: {value}"))
        })?),
        None => None,
    };
    // `new` mints a fresh id and re-derives the stored snapshot_date from
    // taken_at; restore the row's own id.
    let new = NewSnapshot::new(
        target,
        status_from_db(&status)?,
        status_source_from_db(&source)?,
        taken_at,
        snapshot_reason_from_db(&reason)?,
        percent_complete,
    )
    .map_err(|err| RepositoryError::Unexpected(err.to_string()))?;
    let mut snapshot = ProgressSnapshot::from_new(new);
    snapshot.id = ProgressSnapshotId(id);
    Ok(snapshot)
}

/// A row of the `users` table: id, email, password_hash, display_name,
/// created_at, updated_at, role, deactivated_at, role_managed_by_sso,
/// sso_role_exempt — in that order.
/// `password_hash` is `None` for a user who can only sign in via an external
/// identity provider; `deactivated_at` is `None` while the account is active.
pub type UserRow = (
    Uuid,
    String,
    Option<String>,
    String,
    DateTime<Utc>,
    DateTime<Utc>,
    String,
    Option<DateTime<Utc>>,
    bool,
    bool,
);

/// The value stored in a `role` column for [`Role`].
pub fn role_to_db(role: Role) -> &'static str {
    match role {
        Role::Admin => "admin",
        Role::Staff => "staff",
        Role::ReadOnly => "read_only",
    }
}

/// The [`Role`] stored in a `role` column.
///
/// A value that matches no known variant is a data-integrity problem — the
/// CHECK constraint should make it impossible — so it is reported as
/// [`RepositoryError::Unexpected`] rather than guessed at.
pub fn role_from_db(role: &str) -> Result<Role, RepositoryError> {
    match role {
        "admin" => Ok(Role::Admin),
        "staff" => Ok(Role::Staff),
        "read_only" => Ok(Role::ReadOnly),
        other => Err(RepositoryError::Unexpected(format!(
            "unknown role value {other:?} in database"
        ))),
    }
}

/// Build a [`User`] from a `users` row.
pub fn user_from_row(row: UserRow) -> Result<User, RepositoryError> {
    let (
        id,
        email,
        password_hash,
        display_name,
        created_at,
        updated_at,
        role,
        deactivated_at,
        role_managed_by_sso,
        sso_role_exempt,
    ) = row;
    Ok(User {
        id: UserId(id),
        email,
        password_hash,
        display_name,
        role: role_from_db(&role)?,
        role_managed_by_sso,
        sso_role_exempt,
        deactivated_at,
        created_at,
        updated_at,
    })
}

/// A row of the `sessions` table: id, user_id, token_hash, created_at,
/// expires_at, last_seen_at — in that order.
pub type SessionRow = (
    Uuid,
    Uuid,
    String,
    DateTime<Utc>,
    DateTime<Utc>,
    DateTime<Utc>,
);

/// Build a [`Session`] from a `sessions` row.
pub fn session_from_row(row: SessionRow) -> Result<Session, RepositoryError> {
    let (id, user_id, token_hash, created_at, expires_at, last_seen_at) = row;
    Ok(Session {
        id: SessionId(id),
        user_id: UserId(user_id),
        token_hash,
        created_at,
        expires_at,
        last_seen_at,
    })
}

/// A row of the `user_identities` table: id, user_id, issuer, subject,
/// email, created_at — in that order.
pub type UserIdentityRow = (Uuid, Uuid, String, String, Option<String>, DateTime<Utc>);

/// Build a [`UserIdentity`] from a `user_identities` row.
pub fn user_identity_from_row(row: UserIdentityRow) -> Result<UserIdentity, RepositoryError> {
    let (id, user_id, issuer, subject, email, created_at) = row;
    Ok(UserIdentity {
        id: UserIdentityId(id),
        user_id: UserId(user_id),
        issuer,
        subject,
        email,
        created_at,
    })
}

/// The values stored in an `account_tokens.purpose` column. Kept here so
/// repository code never names purposes with raw strings.
pub const PURPOSE_INVITE: &str = "invite";
pub const PURPOSE_PASSWORD_RESET: &str = "password_reset";

/// A row of the `account_tokens` table: id, purpose, token_hash, email,
/// role, user_id, created_by, created_at, expires_at, consumed_at,
/// revoked_at — in that order. `email` and `role` are set for invites only;
/// `user_id` for resets only (the table's CHECK constraint enforces this).
pub type AccountTokenRow = (
    Uuid,
    String,
    String,
    Option<String>,
    Option<String>,
    Option<Uuid>,
    Option<Uuid>,
    DateTime<Utc>,
    DateTime<Utc>,
    Option<DateTime<Utc>>,
    Option<DateTime<Utc>>,
);

/// The subject columns of an [`AccountTokenKind`]: the `purpose`, `email`,
/// `role` and `user_id` values to store. An invite fills the email and role
/// columns; a reset leaves them NULL (its subject is `user_id`).
pub fn account_token_subject_to_db(
    kind: &AccountTokenKind,
) -> (
    &'static str,
    Option<&str>,
    Option<&'static str>,
    Option<Uuid>,
) {
    match kind {
        AccountTokenKind::Invite { email, role } => (
            PURPOSE_INVITE,
            Some(email.as_str()),
            Some(role_to_db(*role)),
            None,
        ),
        AccountTokenKind::PasswordReset { user_id } => {
            (PURPOSE_PASSWORD_RESET, None, None, Some(user_id.0))
        }
    }
}

/// Build an [`AccountToken`] from an `account_tokens` row.
///
/// The kind is reconstructed from the subject columns; a row with an unknown
/// purpose or mixed-up subject columns violates the table's CHECK constraint
/// and is a data-integrity problem, so it is reported as
/// [`RepositoryError::Unexpected`] rather than guessed at.
pub fn account_token_from_row(row: AccountTokenRow) -> Result<AccountToken, RepositoryError> {
    let (
        id,
        purpose,
        token_hash,
        email,
        role,
        user_id,
        created_by,
        created_at,
        expires_at,
        consumed_at,
        revoked_at,
    ) = row;
    let kind = match (purpose.as_str(), email, role, user_id) {
        (PURPOSE_INVITE, Some(email), Some(role), None) => AccountTokenKind::Invite {
            email,
            role: role_from_db(&role)?,
        },
        (PURPOSE_PASSWORD_RESET, None, None, Some(user_id)) => AccountTokenKind::PasswordReset {
            user_id: UserId(user_id),
        },
        _ => {
            return Err(RepositoryError::Unexpected(format!(
                "account token row with purpose {purpose:?} violates the kind invariants"
            )));
        }
    };
    Ok(AccountToken {
        id: AccountTokenId(id),
        kind,
        token_hash,
        created_by: created_by.map(UserId),
        created_at,
        expires_at,
        consumed_at,
        revoked_at,
    })
}

/// A row of the `sso_group_role_rules` table: id, group_name, role,
/// created_at, updated_at — in that order.
pub type SsoGroupRuleRow = (Uuid, String, String, DateTime<Utc>, DateTime<Utc>);

/// Build an [`SsoGroupRule`] from an `sso_group_role_rules` row.
pub fn sso_group_rule_from_row(row: SsoGroupRuleRow) -> Result<SsoGroupRule, RepositoryError> {
    let (id, group_name, role, created_at, updated_at) = row;
    Ok(SsoGroupRule {
        id: SsoGroupRuleId(id),
        group_name,
        role: role_from_db(&role)?,
        created_at,
        updated_at,
    })
}
