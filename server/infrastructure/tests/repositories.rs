//! Round-trip tests for the Postgres repositories against a real database.
//!
//! Skipped unless `DATABASE_URL` is set (compose Postgres in local dev);
//! each test cleans up after itself, so it is safe to run repeatedly.

use application::pagination::PageRequest;
use application::ports::{
    AccessChange, DashboardEntityId, DashboardKind, DashboardRepository, GoalCheckinRepository,
    GoalClosureCreateError, GoalClosureRepository, GoalListFilter, GoalMilestoneRepository,
    GoalReopenError, GoalRepository, MeasureSettings, MilestoneListFilter, MilestoneRepository,
    ProgressSnapshotRepository, RepositoryError, StatusCount, StatusRollup, TaskCommentRepository,
    TaskCounts, TaskListFilter, TaskRelationCreateError, TaskRelationRepository, TaskRepository,
    TimelineFilter, TrendRow, UserIdentityRepository, UserRepository,
};
use chrono::{DateTime, NaiveDate, TimeZone, Utc};
use diesel::connection::SimpleConnection;
use diesel::prelude::*;
use diesel::result::DatabaseErrorKind;
use std::collections::{HashMap, HashSet};

use domain::{
    CheckinCadence, DeliverySnapshot, Goal, GoalCheckin, GoalCheckinId, GoalClosure, GoalClosureId,
    GoalId, GoalMeasure, GoalMilestone, GoalOutcome, Milestone, MilestoneId, NewSnapshot,
    ProgressSnapshotId, ProgressTarget, Role, SnapshotReason, Status, StatusSource, Task,
    TaskComment, TaskCommentId, TaskId, TaskRelation, TaskRelationId, TaskRelationType, TaskStatus,
    User, UserId, UserIdentity, UserSummary,
};

/// `Utc::now()` has nanosecond precision but Postgres `timestamptz` only
/// stores microseconds, so quantize to milliseconds for exact round-trips.
fn now() -> DateTime<Utc> {
    Utc.timestamp_millis_opt(Utc::now().timestamp_millis())
        .unwrap()
}
use infrastructure::db::PgPool;
use infrastructure::repositories::mapping::{TaskRelationRow, task_relation_from_row};
use infrastructure::repositories::{
    PostgresDashboardRepository, PostgresGoalCheckinRepository, PostgresGoalClosureRepository,
    PostgresGoalMilestoneRepository, PostgresGoalRepository, PostgresMilestoneRepository,
    PostgresProgressSnapshotRepository, PostgresTaskCommentRepository,
    PostgresTaskRelationRepository, PostgresTaskRepository, PostgresUserIdentityRepository,
    PostgresUserRepository,
};
use infrastructure::schema::{goal_closures, goals, milestones, task_relations, tasks};
use uuid::Uuid;

/// Set once the migrations have been applied by [`pool`], so the tests are
/// self-sufficient against a fresh database.
static MIGRATIONS_APPLIED: std::sync::OnceLock<()> = std::sync::OnceLock::new();

fn pool() -> Option<PgPool> {
    let Some(url) = std::env::var("DATABASE_URL").ok() else {
        // In CI these tests must run: a green build that skipped them proves nothing.
        if std::env::var_os("CI").is_some() {
            panic!("DATABASE_URL is not set; refusing to skip Postgres tests in CI");
        }
        return None;
    };
    // One connection per test: the default settings (max_size 10,
    // min_idle = max_size) times every parallel test binary would exceed
    // local Postgres's `max_connections` (see oidc.rs's test_pool). Every
    // test here uses a single connection at a time.
    let pool = diesel::r2d2::Pool::builder()
        .max_size(1)
        .build(diesel::r2d2::ConnectionManager::<diesel::PgConnection>::new(&url))
        .expect("could not create test pool");
    MIGRATIONS_APPLIED.get_or_init(|| {
        infrastructure::migrations::run_migrations(&pool)
            .expect("could not apply migrations in tests");
    });
    Some(pool)
}

fn test_goal() -> Goal {
    let now = now();
    Goal {
        id: GoalId(Uuid::new_v4()),
        title: "Test goal".into(),
        description: None,
        status: Status::OnTrack,
        status_override: None,
        target_date: None,
        owner_id: None,
        measure: GoalMeasure::YesNo,
        start_date: now.date_naive(),
        checkin_cadence: CheckinCadence::None,
        created_at: now,
        updated_at: now,
    }
}

fn test_milestone() -> Milestone {
    let now = now();
    Milestone {
        id: MilestoneId(Uuid::new_v4()),
        title: "Test milestone".into(),
        description: None,
        status: Status::OnTrack,
        status_override: None,
        target_date: None,
        owner_id: None,
        completed_at: None,
        created_at: now,
        updated_at: now,
    }
}

/// A fixed timestamp in 2026, exact to the second so Postgres round-trips it.
fn at(month: u32, day: u32) -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, month, day, 9, 0, 0).unwrap()
}

fn date(month: u32, day: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(2026, month, day).unwrap()
}

/// A milestone with a fixed id, target date and created_at for ordering tests.
fn milestone_on(id: u128, target_date: Option<NaiveDate>, created_at: DateTime<Utc>) -> Milestone {
    let mut milestone = test_milestone();
    milestone.id = MilestoneId(Uuid::from_u128(id));
    milestone.target_date = target_date;
    milestone.created_at = created_at;
    milestone.updated_at = created_at;
    milestone
}

/// A goal with a fixed id, target date and created_at for ordering tests.
fn goal_on(id: u128, target_date: Option<NaiveDate>, created_at: DateTime<Utc>) -> Goal {
    let mut goal = test_goal();
    goal.id = GoalId(Uuid::from_u128(id));
    goal.target_date = target_date;
    goal.created_at = created_at;
    goal.updated_at = created_at;
    goal
}

/// A goal with a fixed id, title, status, override, target date and
/// created_at for the list-ordering, paging and filter tests.
fn goal_row(
    id: u128,
    title: &str,
    status: Status,
    status_override: Option<Status>,
    target_date: Option<NaiveDate>,
    created_at: DateTime<Utc>,
) -> Goal {
    let mut goal = test_goal();
    goal.id = GoalId(Uuid::from_u128(id));
    goal.title = title.to_owned();
    goal.status = status;
    goal.status_override = status_override;
    goal.target_date = target_date;
    goal.created_at = created_at;
    goal.updated_at = created_at;
    goal
}

/// A milestone with a fixed id, title, status, override, target date and
/// created_at for the list-ordering, paging and filter tests.
fn milestone_row(
    id: u128,
    title: &str,
    status: Status,
    status_override: Option<Status>,
    target_date: Option<NaiveDate>,
    created_at: DateTime<Utc>,
) -> Milestone {
    let mut milestone = test_milestone();
    milestone.id = MilestoneId(Uuid::from_u128(id));
    milestone.title = title.to_owned();
    milestone.status = status;
    milestone.status_override = status_override;
    milestone.target_date = target_date;
    milestone.created_at = created_at;
    milestone.updated_at = created_at;
    milestone
}

fn test_task(milestone_id: Option<MilestoneId>) -> Task {
    let now = now();
    Task {
        id: TaskId(Uuid::new_v4()),
        milestone_id,
        title: "Test task".into(),
        description: None,
        status: TaskStatus::Backlog,
        target_date: None,
        assignee_id: None,
        created_at: now,
        updated_at: now,
    }
}

/// A task with a fixed id, status, title, target date and created_at for the
/// list-ordering and paging tests.
fn task_on(
    id: u128,
    milestone_id: Option<MilestoneId>,
    status: TaskStatus,
    title: &str,
    target_date: Option<NaiveDate>,
    created_at: DateTime<Utc>,
) -> Task {
    let mut task = test_task(milestone_id);
    task.id = TaskId(Uuid::from_u128(id));
    task.status = status;
    task.title = title.to_owned();
    task.target_date = target_date;
    task.created_at = created_at;
    task.updated_at = created_at;
    task
}

#[tokio::test]
async fn goal_repository_round_trip() {
    let Some(pool) = pool() else { return };
    let repo = PostgresGoalRepository::new(pool);
    let now = now();
    let goal = Goal {
        id: GoalId(Uuid::new_v4()),
        title: "Test goal".into(),
        description: Some("round trip".into()),
        status: Status::OnTrack,
        status_override: None,
        target_date: None,
        owner_id: None,
        measure: GoalMeasure::YesNo,
        start_date: now.date_naive(),
        checkin_cadence: CheckinCadence::None,
        created_at: now,
        updated_at: now,
    };

    let created = repo.create(goal.clone()).await.unwrap();
    assert_eq!(created.id, goal.id);

    let found = repo
        .find_by_id(goal.id)
        .await
        .unwrap()
        .expect("goal to exist");
    assert_eq!(found, goal);
    assert!(repo.list().await.unwrap().iter().any(|g| g.id == goal.id));

    let mut updated = found;
    updated.title = "Updated title".into();
    updated.apply_computed_status(Status::AtRisk);
    repo.update(updated.clone()).await.unwrap();
    assert_eq!(repo.find_by_id(goal.id).await.unwrap().unwrap(), updated);

    repo.delete(goal.id).await.unwrap();
    assert!(repo.find_by_id(goal.id).await.unwrap().is_none());
}

#[tokio::test]
async fn milestone_repository_round_trip() {
    let Some(pool) = pool() else { return };
    let repo = PostgresMilestoneRepository::new(pool);
    let now = now();
    let milestone = Milestone {
        id: MilestoneId(Uuid::new_v4()),
        title: "Test milestone".into(),
        description: None,
        status: Status::OnTrack,
        status_override: None,
        target_date: None,
        owner_id: None,
        completed_at: None,
        created_at: now,
        updated_at: now,
    };

    let created = repo.create(milestone.clone()).await.unwrap();
    assert_eq!(created.id, milestone.id);

    let found = repo
        .find_by_id(milestone.id)
        .await
        .unwrap()
        .expect("milestone to exist");
    assert_eq!(found, milestone);
    assert!(
        repo.list()
            .await
            .unwrap()
            .iter()
            .any(|m| m.id == milestone.id)
    );

    let mut updated = found;
    updated.title = "Updated title".into();
    repo.update(updated.clone()).await.unwrap();
    assert_eq!(
        repo.find_by_id(milestone.id).await.unwrap().unwrap(),
        updated
    );

    repo.delete(milestone.id).await.unwrap();
    assert!(repo.find_by_id(milestone.id).await.unwrap().is_none());
}

#[tokio::test]
async fn goal_status_override_round_trip() {
    let Some(pool) = pool() else { return };
    let repo = PostgresGoalRepository::new(pool);
    let now = now();
    let goal = Goal {
        id: GoalId(Uuid::new_v4()),
        title: "Override goal".into(),
        description: None,
        status: Status::OnTrack,
        status_override: None,
        target_date: None,
        owner_id: None,
        measure: GoalMeasure::YesNo,
        start_date: now.date_naive(),
        checkin_cadence: CheckinCadence::None,
        created_at: now,
        updated_at: now,
    };
    repo.create(goal.clone()).await.unwrap();

    // Setting an override persists and reloads; the automatic status is untouched.
    repo.set_status_override(goal.id, Some(Status::AtRisk))
        .await
        .unwrap();
    let found = repo
        .find_by_id(goal.id)
        .await
        .unwrap()
        .expect("goal to exist");
    assert_eq!(found.status_override, Some(Status::AtRisk));
    assert_eq!(found.status, Status::OnTrack);
    assert_eq!(found.effective_status(), Status::AtRisk);
    assert_eq!(found.status_source(), StatusSource::ManualOverride);

    // A normal update of other fields (including the automatic status) leaves
    // the override intact.
    let mut updated = found;
    updated.title = "Updated title".into();
    updated.apply_computed_status(Status::OffTrack);
    repo.update(updated).await.unwrap();
    let after_update = repo
        .find_by_id(goal.id)
        .await
        .unwrap()
        .expect("goal to exist");
    assert_eq!(after_update.status_override, Some(Status::AtRisk));
    assert_eq!(after_update.status, Status::OffTrack);
    assert_eq!(after_update.effective_status(), Status::AtRisk);

    // Clearing persists NULL and returns the goal to its automatic status.
    repo.set_status_override(goal.id, None).await.unwrap();
    let cleared = repo
        .find_by_id(goal.id)
        .await
        .unwrap()
        .expect("goal to exist");
    assert_eq!(cleared.status_override, None);
    assert_eq!(cleared.status, Status::OffTrack);
    assert_eq!(cleared.effective_status(), Status::OffTrack);
    assert_eq!(cleared.status_source(), StatusSource::Computed);

    repo.delete(goal.id).await.unwrap();
}

#[tokio::test]
async fn milestone_status_override_round_trip() {
    let Some(pool) = pool() else { return };
    let repo = PostgresMilestoneRepository::new(pool);
    let now = now();
    let milestone = Milestone {
        id: MilestoneId(Uuid::new_v4()),
        title: "Override milestone".into(),
        description: None,
        status: Status::OnTrack,
        status_override: None,
        target_date: None,
        owner_id: None,
        completed_at: None,
        created_at: now,
        updated_at: now,
    };
    repo.create(milestone.clone()).await.unwrap();

    // Setting an override persists and reloads; the automatic status is untouched.
    repo.set_status_override(milestone.id, Some(Status::AtRisk))
        .await
        .unwrap();
    let found = repo
        .find_by_id(milestone.id)
        .await
        .unwrap()
        .expect("milestone to exist");
    assert_eq!(found.status_override, Some(Status::AtRisk));
    assert_eq!(found.status, Status::OnTrack);
    assert_eq!(found.effective_status(), Status::AtRisk);
    assert_eq!(found.status_source(), StatusSource::ManualOverride);

    // A normal update of other fields (including the automatic status) leaves
    // the override intact.
    let mut updated = found;
    updated.title = "Updated title".into();
    updated.apply_computed_status(Status::OffTrack);
    repo.update(updated).await.unwrap();
    let after_update = repo
        .find_by_id(milestone.id)
        .await
        .unwrap()
        .expect("milestone to exist");
    assert_eq!(after_update.status_override, Some(Status::AtRisk));
    assert_eq!(after_update.status, Status::OffTrack);
    assert_eq!(after_update.effective_status(), Status::AtRisk);

    // Clearing persists NULL and returns the milestone to its automatic status.
    repo.set_status_override(milestone.id, None).await.unwrap();
    let cleared = repo
        .find_by_id(milestone.id)
        .await
        .unwrap()
        .expect("milestone to exist");
    assert_eq!(cleared.status_override, None);
    assert_eq!(cleared.status, Status::OffTrack);
    assert_eq!(cleared.effective_status(), Status::OffTrack);
    assert_eq!(cleared.status_source(), StatusSource::Computed);

    repo.delete(milestone.id).await.unwrap();
}

/// Roadmap 3.13: one lookup returns every requested milestone's task counts —
/// total and Done-column only — with zero-task milestones present as zeros and
/// unrequested ids absent.
#[tokio::test]
async fn task_counts_for_milestones_groups_by_milestone_and_counts_only_done() {
    let Some(pool) = pool() else { return };
    let milestones_repo = PostgresMilestoneRepository::new(pool.clone());
    let tasks_repo = PostgresTaskRepository::new(pool);

    let milestone_a = test_milestone();
    let milestone_b = test_milestone();
    let milestone_c = test_milestone(); // no tasks: must come back as zeros
    milestones_repo.create(milestone_a.clone()).await.unwrap();
    milestones_repo.create(milestone_b.clone()).await.unwrap();
    milestones_repo.create(milestone_c.clone()).await.unwrap();

    let base = Uuid::new_v4().as_u128();
    let task_1 = task_on(
        base,
        Some(milestone_a.id),
        TaskStatus::Backlog,
        "counted",
        None,
        at(1, 1),
    );
    let task_2 = task_on(
        base + 1,
        Some(milestone_a.id),
        TaskStatus::Done,
        "done",
        None,
        at(1, 2),
    );
    let task_3 = task_on(
        base + 2,
        Some(milestone_b.id),
        TaskStatus::InProgress,
        "not done",
        None,
        at(1, 3),
    );
    tasks_repo.create(task_1.clone()).await.unwrap();
    tasks_repo.create(task_2.clone()).await.unwrap();
    tasks_repo.create(task_3.clone()).await.unwrap();

    let counts = tasks_repo
        .task_counts_for_milestones(&[milestone_a.id, milestone_b.id, milestone_c.id])
        .await
        .unwrap();
    assert_eq!(counts[&milestone_a.id], TaskCounts { total: 2, done: 1 });
    assert_eq!(counts[&milestone_b.id], TaskCounts { total: 1, done: 0 });
    assert_eq!(counts[&milestone_c.id], TaskCounts { total: 0, done: 0 });
    // Only the requested ids are present.
    assert_eq!(counts.len(), 3);

    tasks_repo.delete(task_1.id).await.unwrap();
    tasks_repo.delete(task_2.id).await.unwrap();
    tasks_repo.delete(task_3.id).await.unwrap();
    milestones_repo.delete(milestone_a.id).await.unwrap();
    milestones_repo.delete(milestone_b.id).await.unwrap();
    milestones_repo.delete(milestone_c.id).await.unwrap();
}

/// Roadmap 3.13: set_automatic_status is a single-column write — it changes
/// only the stored status (and the derived legacy source), leaves updated_at
/// and the override untouched, reports unchanged on a repeat, and answers
/// NotFound for an unknown id.
#[tokio::test]
async fn milestone_set_automatic_status_changes_only_the_status_column() {
    let Some(pool) = pool() else { return };
    let repo = PostgresMilestoneRepository::new(pool.clone());
    let mut milestone = test_milestone();
    milestone.created_at = at(1, 1);
    milestone.updated_at = at(1, 1);
    repo.create(milestone.clone()).await.unwrap();

    assert!(
        repo.set_automatic_status(milestone.id, Status::AtRisk, now())
            .await
            .unwrap()
    );
    {
        let mut conn = pool.get().expect("pool connection");
        let (status, source, updated_at, override_status): (
            String,
            String,
            DateTime<Utc>,
            Option<String>,
        ) = milestones::table
            .find(milestone.id.0)
            .select((
                milestones::status,
                milestones::status_source,
                milestones::updated_at,
                milestones::status_override,
            ))
            .first(&mut *conn)
            .expect("milestone to exist");
        assert_eq!(status, "at_risk");
        assert_eq!(source, "computed");
        // The writer must not bump updated_at or touch the override.
        assert_eq!(updated_at, at(1, 1));
        assert_eq!(override_status, None);
    }

    // Repeating the current value writes nothing.
    assert!(
        !repo
            .set_automatic_status(milestone.id, Status::AtRisk, now())
            .await
            .unwrap()
    );

    let unknown = MilestoneId::new();
    assert!(matches!(
        repo.set_automatic_status(unknown, Status::OnTrack, now())
            .await,
        Err(RepositoryError::NotFound)
    ));

    repo.delete(milestone.id).await.unwrap();
}

/// Roadmap 3.13: the goal writer has the same single-column contract as the
/// milestone one.
#[tokio::test]
async fn goal_set_automatic_status_changes_only_the_status_column() {
    let Some(pool) = pool() else { return };
    let repo = PostgresGoalRepository::new(pool.clone());
    let mut goal = test_goal();
    goal.created_at = at(1, 1);
    goal.updated_at = at(1, 1);
    repo.create(goal.clone()).await.unwrap();

    assert!(
        repo.set_automatic_status(goal.id, Status::OffTrack)
            .await
            .unwrap()
    );
    {
        let mut conn = pool.get().expect("pool connection");
        let (status, source, updated_at, override_status): (
            String,
            String,
            DateTime<Utc>,
            Option<String>,
        ) = goals::table
            .find(goal.id.0)
            .select((
                goals::status,
                goals::status_source,
                goals::updated_at,
                goals::status_override,
            ))
            .first(&mut *conn)
            .expect("goal to exist");
        assert_eq!(status, "off_track");
        assert_eq!(source, "computed");
        // The writer must not bump updated_at or touch the override.
        assert_eq!(updated_at, at(1, 1));
        assert_eq!(override_status, None);
    }

    // Repeating the current value writes nothing.
    assert!(
        !repo
            .set_automatic_status(goal.id, Status::OffTrack)
            .await
            .unwrap()
    );

    let unknown = GoalId::new();
    assert!(matches!(
        repo.set_automatic_status(unknown, Status::OnTrack).await,
        Err(RepositoryError::NotFound)
    ));

    repo.delete(goal.id).await.unwrap();
}

/// Roadmap 3.13: the automatic-status writer never clears a manual override —
/// the effective status stays the override's, and the legacy source column
/// keeps reporting it.
#[tokio::test]
async fn set_automatic_status_leaves_an_override_in_place() {
    let Some(pool) = pool() else { return };
    let goals_repo = PostgresGoalRepository::new(pool.clone());
    let milestones_repo = PostgresMilestoneRepository::new(pool.clone());

    let goal = test_goal();
    let milestone = test_milestone();
    goals_repo.create(goal.clone()).await.unwrap();
    milestones_repo.create(milestone.clone()).await.unwrap();

    goals_repo
        .set_status_override(goal.id, Some(Status::Complete))
        .await
        .unwrap();
    milestones_repo
        .set_status_override(milestone.id, Some(Status::Complete))
        .await
        .unwrap();

    assert!(
        goals_repo
            .set_automatic_status(goal.id, Status::OffTrack)
            .await
            .unwrap()
    );
    assert!(
        milestones_repo
            .set_automatic_status(milestone.id, Status::OffTrack, now())
            .await
            .unwrap()
    );

    let found_goal = goals_repo
        .find_by_id(goal.id)
        .await
        .unwrap()
        .expect("goal to exist");
    assert_eq!(found_goal.status, Status::OffTrack);
    assert_eq!(found_goal.status_override, Some(Status::Complete));
    assert_eq!(found_goal.effective_status(), Status::Complete);

    let found_milestone = milestones_repo
        .find_by_id(milestone.id)
        .await
        .unwrap()
        .expect("milestone to exist");
    assert_eq!(found_milestone.status, Status::OffTrack);
    assert_eq!(found_milestone.status_override, Some(Status::Complete));
    assert_eq!(found_milestone.effective_status(), Status::Complete);

    {
        let mut conn = pool.get().expect("pool connection");
        let goal_source: String = goals::table
            .find(goal.id.0)
            .select(goals::status_source)
            .first(&mut *conn)
            .expect("goal to exist");
        assert_eq!(goal_source, "manual_override");
        let milestone_source: String = milestones::table
            .find(milestone.id.0)
            .select(milestones::status_source)
            .first(&mut *conn)
            .expect("milestone to exist");
        assert_eq!(milestone_source, "manual_override");
    }

    goals_repo.delete(goal.id).await.unwrap();
    milestones_repo.delete(milestone.id).await.unwrap();
}

/// Roadmap 3.13: find_by_ids returns only the known ids, in id order —
/// created_at is irrelevant to the ordering.
#[tokio::test]
async fn milestone_find_by_ids_skips_unknown_ids_and_orders_by_id() {
    let Some(pool) = pool() else { return };
    let repo = PostgresMilestoneRepository::new(pool);

    // created_at runs opposite to id order to prove the ordering is by id.
    let base = Uuid::new_v4().as_u128();
    let a = milestone_on(base, None, at(1, 3));
    let b = milestone_on(base + 1, None, at(1, 2));
    let c = milestone_on(base + 2, None, at(1, 1));
    repo.create(a.clone()).await.unwrap();
    repo.create(b.clone()).await.unwrap();
    repo.create(c.clone()).await.unwrap();

    let found = repo
        .find_by_ids(&[c.id, MilestoneId::new(), a.id, b.id])
        .await
        .unwrap();
    assert_eq!(
        found.iter().map(|m| m.id.0).collect::<Vec<_>>(),
        vec![a.id.0, b.id.0, c.id.0]
    );

    assert!(repo.find_by_ids(&[]).await.unwrap().is_empty());

    repo.delete(a.id).await.unwrap();
    repo.delete(b.id).await.unwrap();
    repo.delete(c.id).await.unwrap();
}

/// Roadmap 3.13's sweep reads every id: both repositories list all of their
/// ids in id order. Other tests may hold rows in the shared database while
/// this one runs, so each triple is asserted as an increasing subsequence
/// rather than the whole list.
#[tokio::test]
async fn list_all_ids_returns_every_id_in_id_order() {
    let Some(pool) = pool() else { return };
    let goals_repo = PostgresGoalRepository::new(pool.clone());
    let milestones_repo = PostgresMilestoneRepository::new(pool);

    // created_at runs opposite to id order to prove the ordering is by id.
    let base = Uuid::new_v4().as_u128();
    let goal_a = goal_on(base, None, at(1, 3));
    let goal_b = goal_on(base + 1, None, at(1, 2));
    let goal_c = goal_on(base + 2, None, at(1, 1));
    goals_repo.create(goal_a.clone()).await.unwrap();
    goals_repo.create(goal_b.clone()).await.unwrap();
    goals_repo.create(goal_c.clone()).await.unwrap();

    let milestone_a = milestone_on(base + 10, None, at(1, 3));
    let milestone_b = milestone_on(base + 11, None, at(1, 2));
    let milestone_c = milestone_on(base + 12, None, at(1, 1));
    milestones_repo.create(milestone_a.clone()).await.unwrap();
    milestones_repo.create(milestone_b.clone()).await.unwrap();
    milestones_repo.create(milestone_c.clone()).await.unwrap();

    let goal_ids = goals_repo.list_all_ids().await.unwrap();
    let goal_positions: HashMap<GoalId, usize> = goal_ids
        .iter()
        .enumerate()
        .map(|(position, id)| (*id, position))
        .collect();
    for pair in [goal_a.id, goal_b.id, goal_c.id].windows(2) {
        assert!(
            goal_positions[&pair[0]] < goal_positions[&pair[1]],
            "expected {:?} before {:?} in the listed order",
            pair[0],
            pair[1]
        );
    }

    let milestone_ids = milestones_repo.list_all_ids().await.unwrap();
    let milestone_positions: HashMap<MilestoneId, usize> = milestone_ids
        .iter()
        .enumerate()
        .map(|(position, id)| (*id, position))
        .collect();
    for pair in [milestone_a.id, milestone_b.id, milestone_c.id].windows(2) {
        assert!(
            milestone_positions[&pair[0]] < milestone_positions[&pair[1]],
            "expected {:?} before {:?} in the listed order",
            pair[0],
            pair[1]
        );
    }

    goals_repo.delete(goal_a.id).await.unwrap();
    goals_repo.delete(goal_b.id).await.unwrap();
    goals_repo.delete(goal_c.id).await.unwrap();
    milestones_repo.delete(milestone_a.id).await.unwrap();
    milestones_repo.delete(milestone_b.id).await.unwrap();
    milestones_repo.delete(milestone_c.id).await.unwrap();
}

/// D17: the owner column round-trips — create persists it, an ordinary update
/// leaves it alone, set/clear are the only writers, and deleting the user
/// NULLs the reference.
#[tokio::test]
async fn goal_owner_round_trip() {
    let Some(pool) = pool() else { return };
    let repo = PostgresGoalRepository::new(pool.clone());
    let users = PostgresUserRepository::new(pool.clone());

    // Any user may be an owner; the repository only stores the reference.
    let now = now();
    let user = User {
        id: UserId::new(),
        email: format!("owner-{}@example.com", Uuid::new_v4()),
        password_hash: None,
        display_name: "Owner test user".into(),
        role: Role::Staff,
        deactivated_at: None,
        role_managed_by_sso: false,
        sso_role_exempt: false,
        created_at: now,
        updated_at: now,
    };
    users.create(user.clone()).await.unwrap();

    // create persists the field.
    let mut goal = test_goal();
    goal.description = Some("Details".into());
    goal.target_date = Some(date(3, 1));
    goal.owner_id = Some(user.id);
    goal.created_at = at(1, 1);
    goal.updated_at = at(1, 1);
    repo.create(goal.clone()).await.unwrap();
    assert_eq!(repo.find_by_id(goal.id).await.unwrap().unwrap(), goal);

    // An ordinary update neither changes nor clears it (D17): the submitted
    // entity carries a different owner, the stored column keeps its own.
    let mut edited = goal.clone();
    edited.title = "Edited title".into();
    edited.owner_id = None;
    repo.update(edited).await.unwrap();
    let after_update = repo.find_by_id(goal.id).await.unwrap().unwrap();
    assert_eq!(after_update.title, "Edited title");
    assert_eq!(after_update.owner_id, Some(user.id));

    // Clearing writes only the column and updated_at...
    let cleared = repo.set_owner(goal.id, None).await.unwrap();
    assert_eq!(cleared.owner_id, None);
    assert_eq!(cleared.title, "Edited title");
    assert_eq!(cleared.description, Some("Details".into()));
    assert_eq!(cleared.status, Status::OnTrack);
    assert_eq!(cleared.status_override, None);
    assert_eq!(cleared.target_date, Some(date(3, 1)));
    assert_eq!(cleared.created_at, at(1, 1));
    assert!(cleared.updated_at > at(1, 1));
    // ...and the stored row agrees with what the setter returned.
    assert_eq!(repo.find_by_id(goal.id).await.unwrap().unwrap(), cleared);

    // An unknown id is a typed NotFound.
    assert!(matches!(
        repo.set_owner(GoalId::new(), Some(user.id)).await,
        Err(RepositoryError::NotFound)
    ));

    // Setting persists and reloads; deleting the user NULLs the reference
    // (ON DELETE SET NULL, D17).
    repo.set_owner(goal.id, Some(user.id)).await.unwrap();
    assert_eq!(
        repo.find_by_id(goal.id).await.unwrap().unwrap().owner_id,
        Some(user.id)
    );
    {
        let mut conn = pool.get().expect("pool connection");
        diesel::sql_query(format!("DELETE FROM users WHERE id = '{}'", user.id.0))
            .execute(&mut conn)
            .unwrap();
    }
    assert_eq!(
        repo.find_by_id(goal.id).await.unwrap().unwrap().owner_id,
        None
    );

    repo.delete(goal.id).await.unwrap();
}

/// D17: the milestone owner column round-trips the same way as the goal one.
#[tokio::test]
async fn milestone_owner_round_trip() {
    let Some(pool) = pool() else { return };
    let repo = PostgresMilestoneRepository::new(pool.clone());
    let users = PostgresUserRepository::new(pool.clone());

    // Any user may be an owner; the repository only stores the reference.
    let now = now();
    let user = User {
        id: UserId::new(),
        email: format!("owner-{}@example.com", Uuid::new_v4()),
        password_hash: None,
        display_name: "Owner test user".into(),
        role: Role::Staff,
        deactivated_at: None,
        role_managed_by_sso: false,
        sso_role_exempt: false,
        created_at: now,
        updated_at: now,
    };
    users.create(user.clone()).await.unwrap();

    // create persists the field.
    let mut milestone = test_milestone();
    milestone.description = Some("Details".into());
    milestone.target_date = Some(date(3, 1));
    milestone.owner_id = Some(user.id);
    milestone.created_at = at(1, 1);
    milestone.updated_at = at(1, 1);
    repo.create(milestone.clone()).await.unwrap();
    assert_eq!(
        repo.find_by_id(milestone.id).await.unwrap().unwrap(),
        milestone
    );

    // An ordinary update neither changes nor clears it (D17): the submitted
    // entity carries a different owner, the stored column keeps its own.
    let mut edited = milestone.clone();
    edited.title = "Edited title".into();
    edited.owner_id = None;
    repo.update(edited).await.unwrap();
    let after_update = repo.find_by_id(milestone.id).await.unwrap().unwrap();
    assert_eq!(after_update.title, "Edited title");
    assert_eq!(after_update.owner_id, Some(user.id));

    // Clearing writes only the column and updated_at...
    let cleared = repo.set_owner(milestone.id, None).await.unwrap();
    assert_eq!(cleared.owner_id, None);
    assert_eq!(cleared.title, "Edited title");
    assert_eq!(cleared.description, Some("Details".into()));
    assert_eq!(cleared.status, Status::OnTrack);
    assert_eq!(cleared.status_override, None);
    assert_eq!(cleared.target_date, Some(date(3, 1)));
    assert_eq!(cleared.created_at, at(1, 1));
    assert!(cleared.updated_at > at(1, 1));
    // ...and the stored row agrees with what the setter returned.
    assert_eq!(
        repo.find_by_id(milestone.id).await.unwrap().unwrap(),
        cleared
    );

    // An unknown id is a typed NotFound.
    assert!(matches!(
        repo.set_owner(MilestoneId::new(), Some(user.id)).await,
        Err(RepositoryError::NotFound)
    ));

    // Setting persists and reloads; deleting the user NULLs the reference
    // (ON DELETE SET NULL, D17).
    repo.set_owner(milestone.id, Some(user.id)).await.unwrap();
    assert_eq!(
        repo.find_by_id(milestone.id)
            .await
            .unwrap()
            .unwrap()
            .owner_id,
        Some(user.id)
    );
    {
        let mut conn = pool.get().expect("pool connection");
        diesel::sql_query(format!("DELETE FROM users WHERE id = '{}'", user.id.0))
            .execute(&mut conn)
            .unwrap();
    }
    assert_eq!(
        repo.find_by_id(milestone.id)
            .await
            .unwrap()
            .unwrap()
            .owner_id,
        None
    );

    repo.delete(milestone.id).await.unwrap();
}

/// D17: `summaries_by_ids` answers one query for any number of ids, omits
/// unknown ids, falls back to the email local part for a blank display name,
/// flags deactivated users instead of omitting them, and never carries the
/// email or password hash on the summary.
#[tokio::test]
async fn user_summaries_by_ids_omits_unknown_ids_and_falls_back_to_the_email() {
    let Some(pool) = pool() else { return };
    let users = PostgresUserRepository::new(pool.clone());

    let now = now();
    let make_user = |display_name: &str, deactivated_at: Option<DateTime<Utc>>| User {
        id: UserId::new(),
        email: format!("summary-{}@example.com", Uuid::new_v4()),
        password_hash: None,
        display_name: display_name.into(),
        role: Role::Staff,
        deactivated_at,
        role_managed_by_sso: false,
        sso_role_exempt: false,
        created_at: now,
        updated_at: now,
    };
    let named = make_user("Named person", None);
    let blank = make_user("", None);
    let departed = make_user("Departed person", Some(now));
    for user in [&named, &blank, &departed] {
        users.create(user.clone()).await.unwrap();
    }

    let unknown = UserId::new();
    let summaries = users
        .summaries_by_ids(&[named.id, blank.id, departed.id, unknown])
        .await
        .unwrap();
    assert_eq!(summaries.len(), 3, "the unknown id is omitted");

    let by_id: HashMap<UserId, UserSummary> = summaries
        .into_iter()
        .map(|summary| (summary.id, summary))
        .collect();
    assert_eq!(by_id[&named.id].display_name, "Named person");
    assert!(by_id[&named.id].active);
    // A blank display name falls back to the local part of the email.
    let blank_local = blank.email.split('@').next().unwrap().to_owned();
    assert_eq!(by_id[&blank.id].display_name, blank_local);
    assert!(by_id[&blank.id].active);
    // Deactivated users are flagged, not omitted.
    assert!(!by_id[&departed.id].active);

    // The summary type carries no email or password hash: rendered in full,
    // it names neither (a Uuid and a display name contain no '@').
    for summary in by_id.values() {
        assert!(!format!("{summary:?}").contains('@'));
    }

    // An empty id list is an empty result, not an error.
    assert!(users.summaries_by_ids(&[]).await.unwrap().is_empty());

    {
        let mut conn = pool.get().expect("pool connection");
        for user in [named.id, blank.id, departed.id] {
            diesel::sql_query(format!("DELETE FROM users WHERE id = '{}'", user.0))
                .execute(&mut conn)
                .unwrap();
        }
    }
}

/// D17: `list_active_summaries` excludes deactivated users and orders by
/// display name (case-insensitive) then id. The order is asserted as a
/// subsequence, because other tests may hold their own rows in the shared
/// database while this one runs.
#[tokio::test]
async fn list_active_summaries_excludes_deactivated_and_orders_by_name_then_id() {
    let Some(pool) = pool() else { return };
    let users = PostgresUserRepository::new(pool.clone());

    let now = now();
    let make_user = |display_name: &str, deactivated_at: Option<DateTime<Utc>>| User {
        id: UserId::new(),
        email: format!("list-{}@example.com", Uuid::new_v4()),
        password_hash: None,
        display_name: display_name.into(),
        role: Role::Staff,
        deactivated_at,
        role_managed_by_sso: false,
        sso_role_exempt: false,
        created_at: now,
        updated_at: now,
    };
    // "Zed" sorts before "Alpha" case-sensitively but after it
    // case-insensitively, so the pair proves the comparison ignores case.
    // The two "Twin" rows tie on name; the id breaks the tie.
    let alpha = make_user("Alpha", None);
    let zed = make_user("Zed", None);
    let twin_a = make_user("Twin", None);
    let twin_b = make_user("Twin", None);
    let departed = make_user("Departed", Some(now));
    for user in [&alpha, &zed, &twin_a, &twin_b, &departed] {
        users.create(user.clone()).await.unwrap();
    }

    let listed = users.list_active_summaries().await.unwrap();
    assert!(listed.iter().all(|summary| summary.active));
    assert!(
        !listed.iter().any(|summary| summary.id == departed.id),
        "deactivated users are excluded"
    );

    let mut twins = [twin_a.id, twin_b.id];
    twins.sort_by_key(|id| id.0);
    let expected_order = [alpha.id, twins[0], twins[1], zed.id];
    let positions: HashMap<UserId, usize> = listed
        .iter()
        .enumerate()
        .map(|(position, summary)| (summary.id, position))
        .collect();
    for pair in expected_order.windows(2) {
        assert!(
            positions[&pair[0]] < positions[&pair[1]],
            "expected {:?} before {:?} in the listed order",
            pair[0],
            pair[1]
        );
    }

    {
        let mut conn = pool.get().expect("pool connection");
        for user in [alpha.id, zed.id, twin_a.id, twin_b.id, departed.id] {
            diesel::sql_query(format!("DELETE FROM users WHERE id = '{}'", user.0))
                .execute(&mut conn)
                .unwrap();
        }
    }
}

#[tokio::test]
async fn status_override_check_rejects_unknown_values() {
    let Some(pool) = pool() else { return };
    let goals = PostgresGoalRepository::new(pool.clone());
    let milestones = PostgresMilestoneRepository::new(pool.clone());
    let goal = test_goal();
    let milestone = test_milestone();
    goals.create(goal.clone()).await.unwrap();
    milestones.create(milestone.clone()).await.unwrap();

    for (table, id) in [("goals", goal.id.0), ("milestones", milestone.id.0)] {
        let mut conn = pool.get().expect("pool connection");
        let err = diesel::sql_query(format!(
            "UPDATE {table} SET status_override = 'not_a_status' WHERE id = '{id}'"
        ))
        .execute(&mut conn)
        .expect_err("the CHECK constraint must reject an unknown status string");
        assert!(
            err.to_string().contains("check"),
            "expected a check-constraint violation, got: {err}"
        );
    }

    // The rejected writes left both rows without an override.
    assert_eq!(
        goals
            .find_by_id(goal.id)
            .await
            .unwrap()
            .expect("goal to exist")
            .status_override,
        None
    );
    assert_eq!(
        milestones
            .find_by_id(milestone.id)
            .await
            .unwrap()
            .expect("milestone to exist")
            .status_override,
        None
    );

    goals.delete(goal.id).await.unwrap();
    milestones.delete(milestone.id).await.unwrap();
}

#[tokio::test]
async fn goal_milestone_repository_round_trip() {
    let Some(pool) = pool() else { return };
    let links = PostgresGoalMilestoneRepository::new(pool.clone());
    let goals = PostgresGoalRepository::new(pool.clone());
    let milestones = PostgresMilestoneRepository::new(pool);

    let goal = test_goal();
    let milestone = test_milestone();
    goals.create(goal.clone()).await.unwrap();
    milestones.create(milestone.clone()).await.unwrap();
    let goal_id = goal.id;
    let milestone_id = milestone.id;

    assert!(
        links
            .link(GoalMilestone::new(goal_id, milestone_id))
            .await
            .unwrap()
    );
    // The listing returns the full entity, not just the id.
    let listed = links.milestones_for_goal(goal_id).await.unwrap();
    assert_eq!(listed, vec![milestone]);
    let back = links.goals_for_milestone(milestone_id).await.unwrap();
    assert_eq!(back, vec![goal]);

    assert!(links.unlink(goal_id, milestone_id).await.unwrap());
    assert!(links.milestones_for_goal(goal_id).await.unwrap().is_empty());
    assert!(
        links
            .goals_for_milestone(milestone_id)
            .await
            .unwrap()
            .is_empty()
    );

    goals.delete(goal_id).await.unwrap();
    milestones.delete(milestone_id).await.unwrap();
}

#[tokio::test]
async fn duplicate_goal_milestone_link_is_a_no_op_leaving_one_row() {
    let Some(pool) = pool() else { return };
    let links = PostgresGoalMilestoneRepository::new(pool.clone());
    let goals = PostgresGoalRepository::new(pool.clone());
    let milestones = PostgresMilestoneRepository::new(pool);

    let goal = test_goal();
    let milestone = test_milestone();
    goals.create(goal.clone()).await.unwrap();
    milestones.create(milestone.clone()).await.unwrap();

    // A repeated link is not an error; the second reports nothing created.
    assert!(
        links
            .link(GoalMilestone::new(goal.id, milestone.id))
            .await
            .unwrap()
    );
    assert!(
        !links
            .link(GoalMilestone::new(goal.id, milestone.id))
            .await
            .unwrap()
    );
    assert_eq!(links.milestones_for_goal(goal.id).await.unwrap().len(), 1);

    goals.delete(goal.id).await.unwrap();
    milestones.delete(milestone.id).await.unwrap();
}

#[tokio::test]
async fn concurrent_duplicate_goal_milestone_links_yield_exactly_one_row() {
    let Some(pool) = pool() else { return };
    // A second single-connection pool so both inserts are genuinely in flight
    // at once; the shared `pool()` allows only one connection.
    let url = std::env::var("DATABASE_URL").expect("checked by pool()");
    let other = diesel::r2d2::Pool::builder()
        .max_size(1)
        .build(diesel::r2d2::ConnectionManager::<diesel::PgConnection>::new(&url))
        .expect("could not create second test pool");

    let links_a = PostgresGoalMilestoneRepository::new(pool.clone());
    let links_b = PostgresGoalMilestoneRepository::new(other);
    let goals = PostgresGoalRepository::new(pool.clone());
    let milestones = PostgresMilestoneRepository::new(pool);

    let goal = test_goal();
    let milestone = test_milestone();
    goals.create(goal.clone()).await.unwrap();
    milestones.create(milestone.clone()).await.unwrap();

    let pair = GoalMilestone::new(goal.id, milestone.id);
    let (created_a, created_b) = tokio::join!(links_a.link(pair.clone()), links_b.link(pair));
    // Exactly one of the racers created the row; neither errored.
    assert_eq!(created_a.unwrap() as u8 + created_b.unwrap() as u8, 1);
    assert_eq!(links_a.milestones_for_goal(goal.id).await.unwrap().len(), 1);

    goals.delete(goal.id).await.unwrap();
    milestones.delete(milestone.id).await.unwrap();
}

#[tokio::test]
async fn deleting_a_goal_or_milestone_cascades_its_links() {
    let Some(pool) = pool() else { return };
    let links = PostgresGoalMilestoneRepository::new(pool.clone());
    let goals = PostgresGoalRepository::new(pool.clone());
    let milestones = PostgresMilestoneRepository::new(pool);

    // Without ON DELETE CASCADE the delete itself would fail; a surviving
    // link row would still join to the milestone in the listing below.
    let goal = test_goal();
    let milestone = test_milestone();
    goals.create(goal.clone()).await.unwrap();
    milestones.create(milestone.clone()).await.unwrap();
    links
        .link(GoalMilestone::new(goal.id, milestone.id))
        .await
        .unwrap();

    goals.delete(goal.id).await.unwrap();
    assert!(links.milestones_for_goal(goal.id).await.unwrap().is_empty());
    assert!(
        links
            .goals_for_milestone(milestone.id)
            .await
            .unwrap()
            .is_empty()
    );
    milestones.delete(milestone.id).await.unwrap();

    // And the other direction.
    let goal = test_goal();
    let milestone = test_milestone();
    goals.create(goal.clone()).await.unwrap();
    milestones.create(milestone.clone()).await.unwrap();
    links
        .link(GoalMilestone::new(goal.id, milestone.id))
        .await
        .unwrap();

    milestones.delete(milestone.id).await.unwrap();
    assert!(links.milestones_for_goal(goal.id).await.unwrap().is_empty());
    assert!(
        links
            .goals_for_milestone(milestone.id)
            .await
            .unwrap()
            .is_empty()
    );
    goals.delete(goal.id).await.unwrap();
}

#[tokio::test]
async fn milestones_for_goal_is_ordered_by_target_date_created_at_id() {
    let Some(pool) = pool() else { return };
    let links = PostgresGoalMilestoneRepository::new(pool.clone());
    let goals = PostgresGoalRepository::new(pool.clone());
    let milestones = PostgresMilestoneRepository::new(pool);

    let goal = test_goal();
    goals.create(goal.clone()).await.unwrap();
    // Same date and created_at: the id decides. A later date sorts before an
    // earlier-created undated one. Null target dates sort last, by
    // created_at.
    let m_first = milestone_on(1, Some(date(1, 5)), at(1, 3));
    let m_second = milestone_on(2, Some(date(1, 5)), at(1, 3));
    let m_third = milestone_on(3, Some(date(1, 10)), at(1, 1));
    let m_fourth = milestone_on(4, None, at(1, 1));
    let m_fifth = milestone_on(5, None, at(1, 9));
    for milestone in [&m_first, &m_second, &m_third, &m_fourth, &m_fifth] {
        milestones.create(milestone.clone()).await.unwrap();
        links
            .link(GoalMilestone::new(goal.id, milestone.id))
            .await
            .unwrap();
    }

    let listed = links.milestones_for_goal(goal.id).await.unwrap();

    assert_eq!(
        listed.iter().map(|m| m.id).collect::<Vec<_>>(),
        vec![m_first.id, m_second.id, m_third.id, m_fourth.id, m_fifth.id]
    );

    goals.delete(goal.id).await.unwrap();
    for milestone in [&m_first, &m_second, &m_third, &m_fourth, &m_fifth] {
        milestones.delete(milestone.id).await.unwrap();
    }
}

#[tokio::test]
async fn goals_for_milestone_is_ordered_the_same_way() {
    let Some(pool) = pool() else { return };
    let links = PostgresGoalMilestoneRepository::new(pool.clone());
    let goals = PostgresGoalRepository::new(pool.clone());
    let milestones = PostgresMilestoneRepository::new(pool);

    let milestone = test_milestone();
    milestones.create(milestone.clone()).await.unwrap();
    let g_undated = goal_on(1, None, at(1, 2));
    let g_late = goal_on(2, Some(date(1, 20)), at(1, 5));
    let g_early = goal_on(3, Some(date(1, 1)), at(1, 9));
    for goal in [&g_undated, &g_late, &g_early] {
        goals.create(goal.clone()).await.unwrap();
        links
            .link(GoalMilestone::new(goal.id, milestone.id))
            .await
            .unwrap();
    }

    let listed = links.goals_for_milestone(milestone.id).await.unwrap();

    assert_eq!(
        listed.iter().map(|g| g.id).collect::<Vec<_>>(),
        vec![g_early.id, g_late.id, g_undated.id]
    );

    goals.delete(g_undated.id).await.unwrap();
    goals.delete(g_late.id).await.unwrap();
    goals.delete(g_early.id).await.unwrap();
    milestones.delete(milestone.id).await.unwrap();
}

/// `total` on a goal's milestone page counts only the linked rows, and the
/// pages walk the link order (target date nulls last, created_at, id)
/// exactly once.
#[tokio::test]
async fn milestones_for_goal_page_counts_only_linked_rows_and_walks_in_order() {
    let Some(pool) = pool() else { return };
    let links = PostgresGoalMilestoneRepository::new(pool.clone());
    let goals = PostgresGoalRepository::new(pool.clone());
    let milestones = PostgresMilestoneRepository::new(pool);

    let goal = test_goal();
    goals.create(goal.clone()).await.unwrap();
    // Five linked milestones with identical and null target dates so the
    // walk exercises the full ordering rule, plus one unlinked milestone
    // that must not count. A random id base keeps these rows clear of the
    // fixed ids the other link tests use (they run in parallel).
    let base = Uuid::new_v4().as_u128();
    let m_first = milestone_on(base + 1, Some(date(1, 5)), at(1, 3));
    let m_second = milestone_on(base + 2, Some(date(1, 5)), at(1, 3));
    let m_third = milestone_on(base + 3, Some(date(1, 10)), at(1, 1));
    let m_fourth = milestone_on(base + 4, None, at(1, 1));
    let m_fifth = milestone_on(base + 5, None, at(1, 9));
    let unlinked = milestone_on(base + 6, Some(date(1, 1)), at(1, 2));
    for milestone in [&m_first, &m_second, &m_third, &m_fourth, &m_fifth] {
        milestones.create(milestone.clone()).await.unwrap();
        links
            .link(GoalMilestone::new(goal.id, milestone.id))
            .await
            .unwrap();
    }
    milestones.create(unlinked.clone()).await.unwrap();

    // A deep page of one: the total still counts all five linked rows.
    let deep = links
        .milestones_for_goal_page(goal.id, &PageRequest::new(Some(1), Some(4)).unwrap())
        .await
        .unwrap();
    assert_eq!(deep.total, 5);
    assert_eq!(deep.items.len(), 1);
    assert_eq!(deep.items[0].milestone.id, m_fifth.id);

    let mut seen = Vec::new();
    for offset in [0i64, 2, 4] {
        let page = links
            .milestones_for_goal_page(goal.id, &PageRequest::new(Some(2), Some(offset)).unwrap())
            .await
            .unwrap();
        assert_eq!(page.total, 5);
        seen.extend(page.items.iter().map(|m| m.milestone.id));
    }
    // The unlinked milestone never appears; every linked one exactly once,
    // in the link order (the same-date tie breaks on id).
    assert_eq!(
        seen,
        vec![m_first.id, m_second.id, m_third.id, m_fourth.id, m_fifth.id]
    );

    // An offset past the end is an empty page with the total intact.
    let past_end = links
        .milestones_for_goal_page(goal.id, &PageRequest::new(Some(2), Some(6)).unwrap())
        .await
        .unwrap();
    assert!(past_end.items.is_empty());
    assert_eq!(past_end.total, 5);

    goals.delete(goal.id).await.unwrap();
    for milestone in [
        &m_first, &m_second, &m_third, &m_fourth, &m_fifth, &unlinked,
    ] {
        milestones.delete(milestone.id).await.unwrap();
    }
}

/// The same rules on a milestone's goal page.
#[tokio::test]
async fn goals_for_milestone_page_counts_only_linked_rows_and_walks_in_order() {
    let Some(pool) = pool() else { return };
    let links = PostgresGoalMilestoneRepository::new(pool.clone());
    let goals = PostgresGoalRepository::new(pool.clone());
    let milestones = PostgresMilestoneRepository::new(pool);

    let milestone = test_milestone();
    milestones.create(milestone.clone()).await.unwrap();
    // Four linked goals with identical and null target dates, plus one
    // unlinked goal that must not count. A random id base keeps these rows
    // clear of the fixed ids the other link tests use (they run in parallel).
    let base = Uuid::new_v4().as_u128();
    let g_first = goal_on(base + 1, Some(date(1, 5)), at(1, 3));
    let g_second = goal_on(base + 2, Some(date(1, 5)), at(1, 3));
    let g_third = goal_on(base + 3, None, at(1, 1));
    let g_fourth = goal_on(base + 4, None, at(1, 9));
    let unlinked_goal = goal_on(base + 5, Some(date(1, 20)), at(1, 2));
    for goal in [&g_first, &g_second, &g_third, &g_fourth] {
        goals.create(goal.clone()).await.unwrap();
        links
            .link(GoalMilestone::new(goal.id, milestone.id))
            .await
            .unwrap();
    }
    goals.create(unlinked_goal.clone()).await.unwrap();

    // A deep page of one: the total still counts all four linked rows.
    let deep = links
        .goals_for_milestone_page(milestone.id, &PageRequest::new(Some(1), Some(3)).unwrap())
        .await
        .unwrap();
    assert_eq!(deep.total, 4);
    assert_eq!(deep.items.len(), 1);
    assert_eq!(deep.items[0].goal.id, g_fourth.id);

    let mut seen = Vec::new();
    for offset in [0i64, 2] {
        let page = links
            .goals_for_milestone_page(
                milestone.id,
                &PageRequest::new(Some(2), Some(offset)).unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(page.total, 4);
        seen.extend(page.items.iter().map(|g| g.goal.id));
    }
    // The unlinked goal never appears; every linked one exactly once, in the
    // link order (the same-date tie breaks on id).
    assert_eq!(seen, vec![g_first.id, g_second.id, g_third.id, g_fourth.id]);

    // An offset past the end is an empty page with the total intact.
    let past_end = links
        .goals_for_milestone_page(milestone.id, &PageRequest::new(Some(2), Some(5)).unwrap())
        .await
        .unwrap();
    assert!(past_end.items.is_empty());
    assert_eq!(past_end.total, 4);

    for goal in [&g_first, &g_second, &g_third, &g_fourth, &unlinked_goal] {
        goals.delete(goal.id).await.unwrap();
    }
    milestones.delete(milestone.id).await.unwrap();
}

#[tokio::test]
async fn task_repository_round_trip() {
    let Some(pool) = pool() else { return };
    let repo = PostgresTaskRepository::new(pool.clone());
    let milestones = PostgresMilestoneRepository::new(pool);

    let milestone = test_milestone();
    milestones.create(milestone.clone()).await.unwrap();

    let task = test_task(None);
    repo.create(task.clone()).await.unwrap();

    let found = repo
        .find_by_id(task.id)
        .await
        .unwrap()
        .expect("task to exist");
    assert_eq!(found, task);

    // A batched lookup returns only the ids that exist, in id order.
    let other = test_task(None);
    repo.create(other.clone()).await.unwrap();
    let (first, second) = if task.id.0 <= other.id.0 {
        (task.clone(), other.clone())
    } else {
        (other.clone(), task.clone())
    };
    assert_eq!(
        repo.find_by_ids(&[second.id, first.id, TaskId::new()])
            .await
            .unwrap(),
        vec![first, second]
    );

    // Assign the task to the milestone and move it along the board.
    let mut updated = found;
    updated.milestone_id = Some(milestone.id);
    updated.status = TaskStatus::InProgress;
    repo.update(updated.clone()).await.unwrap();
    assert_eq!(repo.find_by_id(task.id).await.unwrap().unwrap(), updated);

    repo.delete(task.id).await.unwrap();
    assert!(repo.find_by_id(task.id).await.unwrap().is_none());
    repo.delete(other.id).await.unwrap();
    milestones.delete(milestone.id).await.unwrap();
}

#[tokio::test]
async fn task_set_status_changes_only_the_status_column() {
    let Some(pool) = pool() else { return };
    let repo = PostgresTaskRepository::new(pool);

    let mut task = test_task(None);
    task.description = Some("Details".into());
    task.target_date = Some(date(3, 1));
    task.created_at = at(1, 1);
    task.updated_at = at(1, 1);
    repo.create(task.clone()).await.unwrap();

    let updated = repo.set_status(task.id, TaskStatus::Done).await.unwrap();

    assert_eq!(updated.status, TaskStatus::Done);
    // Every other field is byte-for-byte what was written.
    assert_eq!(updated.milestone_id, None);
    assert_eq!(updated.title, "Test task");
    assert_eq!(updated.description, Some("Details".into()));
    assert_eq!(updated.target_date, Some(date(3, 1)));
    assert_eq!(updated.created_at, at(1, 1));
    // The write bumped updated_at...
    assert!(updated.updated_at > at(1, 1));
    // ...and the stored row agrees with what the update returned.
    assert_eq!(repo.find_by_id(task.id).await.unwrap().unwrap(), updated);

    // An unknown id is a typed NotFound.
    assert!(matches!(
        repo.set_status(TaskId::new(), TaskStatus::Done).await,
        Err(RepositoryError::NotFound)
    ));

    repo.delete(task.id).await.unwrap();
}

#[tokio::test]
async fn task_set_status_does_not_clobber_a_concurrent_update() {
    let Some(pool) = pool() else { return };
    let repo = PostgresTaskRepository::new(pool);

    let task = test_task(None);
    repo.create(task.clone()).await.unwrap();

    // A normal update changes the title (as a concurrent editor would)...
    let mut edited = task.clone();
    edited.title = "Edited title".into();
    repo.update(edited).await.unwrap();

    // ...and the column move lands on top of it without losing the edit.
    let moved = repo
        .set_status(task.id, TaskStatus::InProgress)
        .await
        .unwrap();

    assert_eq!(moved.title, "Edited title");
    assert_eq!(moved.status, TaskStatus::InProgress);

    repo.delete(task.id).await.unwrap();
}

/// Roadmap 4.1: the batched blocked lookup reports a task as blocked while
/// any task that blocks it — through a canonical `blocks` row or a legacy
/// `blocked_by` row — is not Done; a Done blocker and `relates_to` never
/// block, and an empty slice yields an empty set.
#[tokio::test]
async fn blocked_task_ids_reports_canonical_and_legacy_blockers() {
    let Some(pool) = pool() else { return };
    let repo = PostgresTaskRepository::new(pool.clone());
    let relations = PostgresTaskRelationRepository::new(pool.clone());

    // Canonical form: the blocker's id is the row's source, the blocked
    // task's its target. A Done blocker leaves `free` unblocked.
    let target = test_task(None);
    let free = test_task(None);
    let mut blocker_todo = test_task(None);
    blocker_todo.status = TaskStatus::ToDo;
    let mut blocker_done = test_task(None);
    blocker_done.status = TaskStatus::Done;
    for task in [&target, &free, &blocker_todo, &blocker_done] {
        repo.create(task.clone()).await.unwrap();
    }
    relations
        .create(TaskRelation::new(
            blocker_todo.id,
            target.id,
            TaskRelationType::Blocks,
            now(),
        ))
        .await
        .unwrap();
    relations
        .create(TaskRelation::new(
            blocker_done.id,
            free.id,
            TaskRelationType::Blocks,
            now(),
        ))
        .await
        .unwrap();

    // Legacy form: a stored `blocked_by` row names the blocked task in its
    // source and the blocker in its target.
    let legacy = test_task(None);
    let mut legacy_blocker = test_task(None);
    legacy_blocker.status = TaskStatus::ToDo;
    repo.create(legacy.clone()).await.unwrap();
    repo.create(legacy_blocker.clone()).await.unwrap();
    relations
        .create(TaskRelation::new(
            legacy.id,
            legacy_blocker.id,
            TaskRelationType::BlockedBy,
            now(),
        ))
        .await
        .unwrap();

    // `relates_to` never blocks, whatever the other task's column.
    let related = test_task(None);
    let mut other = test_task(None);
    other.status = TaskStatus::ToDo;
    repo.create(related.clone()).await.unwrap();
    repo.create(other.clone()).await.unwrap();
    relations
        .create(TaskRelation::new(
            related.id,
            other.id,
            TaskRelationType::RelatesTo,
            now(),
        ))
        .await
        .unwrap();

    let blocked = repo
        .blocked_task_ids(&[target.id, free.id, legacy.id, related.id])
        .await
        .unwrap();
    let expected: HashSet<TaskId> = [target.id, legacy.id].into_iter().collect();
    assert_eq!(blocked, expected);

    // Moving the legacy blocker to Done unblocks its source.
    repo.set_status(legacy_blocker.id, TaskStatus::Done)
        .await
        .unwrap();
    assert!(
        repo.blocked_task_ids(&[legacy.id])
            .await
            .unwrap()
            .is_empty()
    );

    // An empty slice yields an empty set.
    assert!(repo.blocked_task_ids(&[]).await.unwrap().is_empty());

    for task in [
        &target,
        &free,
        &blocker_todo,
        &blocker_done,
        &legacy,
        &legacy_blocker,
        &related,
        &other,
    ] {
        repo.delete(task.id).await.unwrap();
    }
}

/// D17: the assignee column round-trips — create persists it, an ordinary
/// update leaves it alone, set/clear are the only writers, and deleting the
/// user NULLs the reference.
#[tokio::test]
async fn task_assignee_round_trip() {
    let Some(pool) = pool() else { return };
    let repo = PostgresTaskRepository::new(pool.clone());
    let users = PostgresUserRepository::new(pool.clone());

    // Any user may be an assignee; the repository only stores the reference.
    let now = now();
    let user = User {
        id: UserId::new(),
        email: format!("assignee-{}@example.com", Uuid::new_v4()),
        password_hash: None,
        display_name: "Assignee test user".into(),
        role: Role::Staff,
        deactivated_at: None,
        role_managed_by_sso: false,
        sso_role_exempt: false,
        created_at: now,
        updated_at: now,
    };
    users.create(user.clone()).await.unwrap();

    // create persists the field.
    let mut task = test_task(None);
    task.description = Some("Details".into());
    task.target_date = Some(date(3, 1));
    task.assignee_id = Some(user.id);
    task.created_at = at(1, 1);
    task.updated_at = at(1, 1);
    repo.create(task.clone()).await.unwrap();
    assert_eq!(repo.find_by_id(task.id).await.unwrap().unwrap(), task);

    // An ordinary update neither changes nor clears it (D17): the submitted
    // entity carries a different assignee, the stored column keeps its own.
    let mut edited = task.clone();
    edited.title = "Edited title".into();
    edited.assignee_id = None;
    repo.update(edited).await.unwrap();
    let after_update = repo.find_by_id(task.id).await.unwrap().unwrap();
    assert_eq!(after_update.title, "Edited title");
    assert_eq!(after_update.assignee_id, Some(user.id));

    // Clearing writes only the column and updated_at...
    let cleared = repo.set_assignee(task.id, None).await.unwrap();
    assert_eq!(cleared.assignee_id, None);
    assert_eq!(cleared.milestone_id, None);
    assert_eq!(cleared.title, "Edited title");
    assert_eq!(cleared.description, Some("Details".into()));
    assert_eq!(cleared.status, TaskStatus::Backlog);
    assert_eq!(cleared.target_date, Some(date(3, 1)));
    assert_eq!(cleared.created_at, at(1, 1));
    assert!(cleared.updated_at > at(1, 1));
    // ...and the stored row agrees with what the setter returned.
    assert_eq!(repo.find_by_id(task.id).await.unwrap().unwrap(), cleared);

    // An unknown id is a typed NotFound.
    assert!(matches!(
        repo.set_assignee(TaskId::new(), Some(user.id)).await,
        Err(RepositoryError::NotFound)
    ));

    // Setting persists and reloads; deleting the user NULLs the reference
    // (ON DELETE SET NULL, D17).
    repo.set_assignee(task.id, Some(user.id)).await.unwrap();
    assert_eq!(
        repo.find_by_id(task.id).await.unwrap().unwrap().assignee_id,
        Some(user.id)
    );
    {
        let mut conn = pool.get().expect("pool connection");
        diesel::sql_query(format!("DELETE FROM users WHERE id = '{}'", user.id.0))
            .execute(&mut conn)
            .unwrap();
    }
    assert_eq!(
        repo.find_by_id(task.id).await.unwrap().unwrap().assignee_id,
        None
    );

    repo.delete(task.id).await.unwrap();
}

/// The default order (roadmap 3.16): target date ascending with undated tasks
/// last, then created_at, then id.
#[tokio::test]
async fn task_list_page_orders_by_target_date_nulls_last_then_created_at_then_id() {
    let Some(pool) = pool() else { return };
    let repo = PostgresTaskRepository::new(pool);
    // A unique title prefix keeps the test independent of other rows.
    let prefix = format!("order-{}", Uuid::new_v4());
    let base = Uuid::new_v4().as_u128();

    let a = task_on(
        base,
        None,
        TaskStatus::Backlog,
        &format!("{prefix}-a"),
        None,
        at(1, 2),
    );
    let b = task_on(
        base + 1,
        None,
        TaskStatus::Backlog,
        &format!("{prefix}-b"),
        None,
        at(1, 1),
    );
    let c = task_on(
        base + 2,
        None,
        TaskStatus::Backlog,
        &format!("{prefix}-c"),
        Some(date(6, 1)),
        at(1, 3),
    );
    let d = task_on(
        base + 3,
        None,
        TaskStatus::Backlog,
        &format!("{prefix}-d"),
        Some(date(6, 1)),
        at(1, 2),
    );
    let e = task_on(
        base + 4,
        None,
        TaskStatus::Backlog,
        &format!("{prefix}-e"),
        Some(date(7, 1)),
        at(1, 1),
    );
    for task in [&a, &b, &c, &d, &e] {
        repo.create(task.clone()).await.unwrap();
    }

    let filter = TaskListFilter {
        q: Some(prefix),
        ..Default::default()
    };
    let page = repo
        .list_page(&filter, &PageRequest::new(None, None).unwrap())
        .await
        .unwrap();

    // Dated tasks first (the 6/1 tie breaks on created_at), undated last.
    assert_eq!(
        page.items.iter().map(|t| t.id.0).collect::<Vec<_>>(),
        vec![d.id.0, c.id.0, e.id.0, b.id.0, a.id.0]
    );
    assert_eq!(page.total, 5);

    for task in [&a, &b, &c, &d, &e] {
        repo.delete(task.id).await.unwrap();
    }
}

/// Paging through many tasks that share one target date returns every match
/// exactly once: no duplicates, no gaps.
#[tokio::test]
async fn task_list_page_walks_every_match_exactly_once() {
    let Some(pool) = pool() else { return };
    let repo = PostgresTaskRepository::new(pool);
    let prefix = format!("walk-{}", Uuid::new_v4());
    let base = Uuid::new_v4().as_u128();

    // Seven tasks sharing one target date and created_at: id is their only
    // distinguishing column, so any ordering instability shows up here.
    let mut created = Vec::new();
    for i in 0..7u128 {
        let task = task_on(
            base + i,
            None,
            TaskStatus::Backlog,
            &format!("{prefix}-{i}"),
            Some(date(5, 5)),
            at(3, 1),
        );
        repo.create(task.clone()).await.unwrap();
        created.push(task.id);
    }

    let filter = TaskListFilter {
        q: Some(prefix),
        ..Default::default()
    };
    let mut seen = Vec::new();
    for offset in [0i64, 3, 6] {
        let page = repo
            .list_page(&filter, &PageRequest::new(Some(3), Some(offset)).unwrap())
            .await
            .unwrap();
        assert_eq!(page.total, 7);
        seen.extend(page.items.iter().map(|t| t.id));
    }
    // Every created task exactly once (TaskId has no ordering of its own, so
    // compare through the inner uuid).
    let mut expected = created.clone();
    expected.sort_by_key(|id| id.0);
    let mut seen_sorted = seen.clone();
    seen_sorted.sort_by_key(|id| id.0);
    assert_eq!(seen_sorted, expected);

    // An offset past the end is an empty page with the total intact.
    let past_end = repo
        .list_page(&filter, &PageRequest::new(Some(3), Some(9)).unwrap())
        .await
        .unwrap();
    assert!(past_end.items.is_empty());
    assert_eq!(past_end.total, 7);

    for id in created {
        repo.delete(id).await.unwrap();
    }
}

/// `total` honours every filter but ignores limit/offset.
#[tokio::test]
async fn task_list_total_honours_filters_but_ignores_paging() {
    let Some(pool) = pool() else { return };
    let repo = PostgresTaskRepository::new(pool);
    let prefix = format!("total-{}", Uuid::new_v4());
    let base = Uuid::new_v4().as_u128();

    for (i, status) in [
        (0u128, TaskStatus::Done),
        (1, TaskStatus::Done),
        (2, TaskStatus::Backlog),
        (3, TaskStatus::Backlog),
        (4, TaskStatus::Backlog),
    ] {
        repo.create(task_on(
            base + i,
            None,
            status,
            &format!("{prefix}-{i}"),
            None,
            at(2, 1),
        ))
        .await
        .unwrap();
    }

    let filter = TaskListFilter {
        q: Some(prefix.clone()),
        ..Default::default()
    };
    // A deep page of one: the total still counts all five matches.
    let deep = repo
        .list_page(&filter, &PageRequest::new(Some(1), Some(4)).unwrap())
        .await
        .unwrap();
    assert_eq!(deep.total, 5);
    assert_eq!(deep.items.len(), 1);

    // With a status filter the total counts only the two Done tasks.
    let done = TaskListFilter {
        q: Some(prefix),
        statuses: vec![TaskStatus::Done],
        ..Default::default()
    };
    let page = repo
        .list_page(&done, &PageRequest::new(Some(1), None).unwrap())
        .await
        .unwrap();
    assert_eq!(page.total, 2);

    for i in 0..5u128 {
        repo.delete(TaskId(Uuid::from_u128(base + i)))
            .await
            .unwrap();
    }
}

/// Every filter combines with AND; date bounds are inclusive and exclude
/// undated tasks while either bound is set.
#[tokio::test]
async fn task_list_filters_combine_and_date_bounds_are_inclusive() {
    let Some(pool) = pool() else { return };
    let repo = PostgresTaskRepository::new(pool.clone());
    let milestones = PostgresMilestoneRepository::new(pool);
    let prefix = format!("combo-{}", Uuid::new_v4());

    let milestone = test_milestone();
    milestones.create(milestone.clone()).await.unwrap();

    let base = Uuid::new_v4().as_u128();
    let in_range = task_on(
        base,
        Some(milestone.id),
        TaskStatus::Done,
        &format!("{prefix}-one"),
        Some(date(6, 10)),
        at(2, 1),
    );
    let on_boundary = task_on(
        base + 1,
        Some(milestone.id),
        TaskStatus::Done,
        &format!("{prefix}-two"),
        Some(date(6, 1)),
        at(2, 1),
    );
    let too_early = task_on(
        base + 2,
        Some(milestone.id),
        TaskStatus::Done,
        &format!("{prefix}-three"),
        Some(date(5, 31)),
        at(2, 1),
    );
    let wrong_status = task_on(
        base + 3,
        Some(milestone.id),
        TaskStatus::Backlog,
        &format!("{prefix}-four"),
        Some(date(6, 5)),
        at(2, 1),
    );
    let unassigned = task_on(
        base + 4,
        None,
        TaskStatus::Done,
        &format!("{prefix}-five"),
        Some(date(6, 5)),
        at(2, 1),
    );
    let undated = task_on(
        base + 5,
        Some(milestone.id),
        TaskStatus::Done,
        &format!("{prefix}-six"),
        None,
        at(2, 1),
    );
    for task in [
        &in_range,
        &on_boundary,
        &too_early,
        &wrong_status,
        &unassigned,
        &undated,
    ] {
        repo.create(task.clone()).await.unwrap();
    }

    let filter = TaskListFilter {
        q: Some(prefix),
        statuses: vec![TaskStatus::Done],
        milestone_id: Some(milestone.id),
        target_after: Some(date(6, 1)),
        target_before: Some(date(6, 30)),
        ..Default::default()
    };
    let page = repo
        .list_page(&filter, &PageRequest::new(None, None).unwrap())
        .await
        .unwrap();

    // Only the in-range task and the one sitting on the lower boundary.
    assert_eq!(
        page.items.iter().map(|t| t.id.0).collect::<Vec<_>>(),
        vec![on_boundary.id.0, in_range.id.0]
    );
    assert_eq!(page.total, 2);

    for task in [
        &in_range,
        &on_boundary,
        &too_early,
        &wrong_status,
        &unassigned,
        &undated,
    ] {
        repo.delete(task.id).await.unwrap();
    }
    milestones.delete(milestone.id).await.unwrap();
}

/// The `q` search is a literal substring: the LIKE wildcards in the needle
/// match only titles containing that exact text.
#[tokio::test]
async fn task_list_q_matches_wildcard_characters_literally() {
    let Some(pool) = pool() else { return };
    let repo = PostgresTaskRepository::new(pool);
    let prefix = format!("wild-{}", Uuid::new_v4());

    let base = Uuid::new_v4().as_u128();
    let percent = task_on(
        base,
        None,
        TaskStatus::Backlog,
        &format!("{prefix}-100% done"),
        None,
        at(2, 1),
    );
    let underscore = task_on(
        base + 1,
        None,
        TaskStatus::Backlog,
        &format!("{prefix}-a_b"),
        None,
        at(2, 1),
    );
    let sibling = task_on(
        base + 2,
        None,
        TaskStatus::Backlog,
        &format!("{prefix}-axb"),
        None,
        at(2, 1),
    );
    for task in [&percent, &underscore, &sibling] {
        repo.create(task.clone()).await.unwrap();
    }

    // A needle ending in `%` finds the literal percent sign only...
    let by_percent = TaskListFilter {
        q: Some(format!("{prefix}-100%")),
        ..Default::default()
    };
    let page = repo
        .list_page(&by_percent, &PageRequest::new(None, None).unwrap())
        .await
        .unwrap();
    assert_eq!(
        page.items.iter().map(|t| t.id.0).collect::<Vec<_>>(),
        vec![percent.id.0]
    );

    // ...and a `_` in the needle is not a one-character wildcard.
    let by_underscore = TaskListFilter {
        q: Some(format!("{prefix}-a_b")),
        ..Default::default()
    };
    let page = repo
        .list_page(&by_underscore, &PageRequest::new(None, None).unwrap())
        .await
        .unwrap();
    assert_eq!(
        page.items.iter().map(|t| t.id.0).collect::<Vec<_>>(),
        vec![underscore.id.0]
    );

    for task in [&percent, &underscore, &sibling] {
        repo.delete(task.id).await.unwrap();
    }
}

/// D17/3.11: the assignee filter — alone, combined with every other filter,
/// honoured by the total, empty (never an error) for an id no task carries,
/// and the shared default order kept. Served by idx_tasks_assignee_id.
#[tokio::test]
async fn task_list_page_filters_by_assignee() {
    let Some(pool) = pool() else { return };
    let repo = PostgresTaskRepository::new(pool.clone());
    let users = PostgresUserRepository::new(pool.clone());
    let milestones = PostgresMilestoneRepository::new(pool.clone());

    // The FK needs real user rows; two people with distinct assignments.
    let now = now();
    let person_a = User {
        id: UserId::new(),
        email: format!("assignee-filter-a-{}@example.com", Uuid::new_v4()),
        password_hash: None,
        display_name: "Assignee filter A".into(),
        role: Role::Staff,
        deactivated_at: None,
        role_managed_by_sso: false,
        sso_role_exempt: false,
        created_at: now,
        updated_at: now,
    };
    let person_b = User {
        id: UserId::new(),
        email: format!("assignee-filter-b-{}@example.com", Uuid::new_v4()),
        password_hash: None,
        display_name: "Assignee filter B".into(),
        role: Role::Staff,
        deactivated_at: None,
        role_managed_by_sso: false,
        sso_role_exempt: false,
        created_at: now,
        updated_at: now,
    };
    users.create(person_a.clone()).await.unwrap();
    users.create(person_b.clone()).await.unwrap();

    let milestone = Milestone {
        id: MilestoneId::new(),
        title: format!("assignee-filter-{}", Uuid::new_v4()),
        description: None,
        status: Status::OnTrack,
        status_override: None,
        target_date: None,
        owner_id: None,
        completed_at: None,
        created_at: now,
        updated_at: now,
    };
    milestones.create(milestone.clone()).await.unwrap();

    // A unique title prefix keeps the test independent of other rows.
    let prefix = format!("asgn-filter-{}", Uuid::new_v4());
    let base = Uuid::new_v4().as_u128();
    let a1 = task_on(
        base,
        Some(milestone.id),
        TaskStatus::Backlog,
        &format!("{prefix}-a1"),
        Some(date(6, 5)),
        at(1, 1),
    );
    let a2 = task_on(
        base + 1,
        Some(milestone.id),
        TaskStatus::ToDo,
        &format!("{prefix}-a2"),
        Some(date(6, 10)),
        at(1, 2),
    );
    let b3 = task_on(
        base + 2,
        None,
        TaskStatus::InProgress,
        &format!("{prefix}-b3"),
        Some(date(5, 1)),
        at(1, 3),
    );
    let b4 = task_on(
        base + 3,
        Some(milestone.id),
        TaskStatus::Done,
        &format!("{prefix}-b4"),
        Some(date(6, 20)),
        at(1, 4),
    );
    let unassigned = task_on(
        base + 4,
        None,
        TaskStatus::Backlog,
        &format!("{prefix}-un"),
        Some(date(6, 15)),
        at(1, 5),
    );
    for (task, assignee) in [
        (&a1, Some(person_a.id)),
        (&a2, Some(person_a.id)),
        (&b3, Some(person_b.id)),
        (&b4, Some(person_b.id)),
        (&unassigned, None),
    ] {
        let mut task = task.clone();
        task.assignee_id = assignee;
        repo.create(task).await.unwrap();
    }

    // Alone: only A's tasks, in the default order (6/5 before 6/10)...
    let page = repo
        .list_page(
            &TaskListFilter {
                q: Some(prefix.clone()),
                assignee_id: Some(person_a.id),
                ..Default::default()
            },
            &PageRequest::new(None, None).unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(
        page.items.iter().map(|t| t.id.0).collect::<Vec<_>>(),
        vec![a1.id.0, a2.id.0]
    );
    // ...and the total honours the filter (not the whole prefix's five).
    assert_eq!(page.total, 2);

    // Combined with every other filter at once: still A's two tasks...
    let page = repo
        .list_page(
            &TaskListFilter {
                q: Some(prefix.clone()),
                statuses: vec![TaskStatus::Backlog, TaskStatus::ToDo],
                milestone_id: Some(milestone.id),
                target_after: Some(date(6, 1)),
                target_before: Some(date(6, 30)),
                assignee_id: Some(person_a.id),
            },
            &PageRequest::new(None, None).unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(
        page.items.iter().map(|t| t.id.0).collect::<Vec<_>>(),
        vec![a1.id.0, a2.id.0]
    );
    // ...and tightening the date bound narrows it further.
    let page = repo
        .list_page(
            &TaskListFilter {
                q: Some(prefix.clone()),
                target_after: Some(date(6, 10)),
                assignee_id: Some(person_a.id),
                ..Default::default()
            },
            &PageRequest::new(None, None).unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(
        page.items.iter().map(|t| t.id.0).collect::<Vec<_>>(),
        vec![a2.id.0]
    );

    // The filter keeps the shared default order: B's undated-by-comparison
    // 5/1 task comes before the 6/20 one.
    let page = repo
        .list_page(
            &TaskListFilter {
                q: Some(prefix.clone()),
                assignee_id: Some(person_b.id),
                ..Default::default()
            },
            &PageRequest::new(None, None).unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(
        page.items.iter().map(|t| t.id.0).collect::<Vec<_>>(),
        vec![b3.id.0, b4.id.0]
    );

    // An id no task is assigned to is an empty page, not an error (D16).
    let page = repo
        .list_page(
            &TaskListFilter {
                q: Some(prefix.clone()),
                assignee_id: Some(UserId::new()),
                ..Default::default()
            },
            &PageRequest::new(None, None).unwrap(),
        )
        .await
        .unwrap();
    assert!(page.items.is_empty());
    assert_eq!(page.total, 0);

    for task in [&a1, &a2, &b3, &b4, &unassigned] {
        repo.delete(task.id).await.unwrap();
    }
    milestones.delete(milestone.id).await.unwrap();
    // The repository has no user delete; the rows are test-only.
    for person in [&person_a, &person_b] {
        let mut conn = pool.get().expect("pool connection");
        diesel::sql_query(format!("DELETE FROM users WHERE id = '{}'", person.id.0))
            .execute(&mut conn)
            .unwrap();
    }
}

/// The goal list's default order: target date ascending with nulls last, then
/// created_at, then id.
#[tokio::test]
async fn goal_list_page_orders_by_target_date_nulls_last_then_created_at_then_id() {
    let Some(pool) = pool() else { return };
    let repo = PostgresGoalRepository::new(pool);
    // A unique title prefix keeps the test independent of other rows.
    let prefix = format!("goal-order-{}", Uuid::new_v4());
    let base = Uuid::new_v4().as_u128();

    let a = goal_row(
        base,
        &format!("{prefix}-a"),
        Status::OnTrack,
        None,
        None,
        at(1, 2),
    );
    let b = goal_row(
        base + 1,
        &format!("{prefix}-b"),
        Status::OnTrack,
        None,
        None,
        at(1, 1),
    );
    let c = goal_row(
        base + 2,
        &format!("{prefix}-c"),
        Status::OnTrack,
        None,
        Some(date(6, 1)),
        at(1, 3),
    );
    let d = goal_row(
        base + 3,
        &format!("{prefix}-d"),
        Status::OnTrack,
        None,
        Some(date(6, 1)),
        at(1, 2),
    );
    let e = goal_row(
        base + 4,
        &format!("{prefix}-e"),
        Status::OnTrack,
        None,
        Some(date(7, 1)),
        at(1, 1),
    );
    for goal in [&a, &b, &c, &d, &e] {
        repo.create(goal.clone()).await.unwrap();
    }

    let filter = GoalListFilter {
        q: Some(prefix),
        ..Default::default()
    };
    let page = repo
        .list_page(&filter, &PageRequest::new(None, None).unwrap())
        .await
        .unwrap();

    // Dated goals first (the 6/1 tie breaks on created_at), undated last.
    assert_eq!(
        page.items.iter().map(|g| g.id.0).collect::<Vec<_>>(),
        vec![d.id.0, c.id.0, e.id.0, b.id.0, a.id.0]
    );
    assert_eq!(page.total, 5);

    for goal in [&a, &b, &c, &d, &e] {
        repo.delete(goal.id).await.unwrap();
    }
}

/// Paging through many goals that share one target date returns every match
/// exactly once: no duplicates, no gaps.
#[tokio::test]
async fn goal_list_page_walks_every_match_exactly_once() {
    let Some(pool) = pool() else { return };
    let repo = PostgresGoalRepository::new(pool);
    let prefix = format!("goal-walk-{}", Uuid::new_v4());
    let base = Uuid::new_v4().as_u128();

    // Seven goals sharing one target date and created_at: id is their only
    // distinguishing column, so any ordering instability shows up here.
    let mut created = Vec::new();
    for i in 0..7u128 {
        let goal = goal_row(
            base + i,
            &format!("{prefix}-{i}"),
            Status::OnTrack,
            None,
            Some(date(5, 5)),
            at(3, 1),
        );
        repo.create(goal.clone()).await.unwrap();
        created.push(goal.id);
    }

    let filter = GoalListFilter {
        q: Some(prefix),
        ..Default::default()
    };
    let mut seen = Vec::new();
    for offset in [0i64, 3, 6] {
        let page = repo
            .list_page(&filter, &PageRequest::new(Some(3), Some(offset)).unwrap())
            .await
            .unwrap();
        assert_eq!(page.total, 7);
        seen.extend(page.items.iter().map(|g| g.id));
    }
    // Every created goal exactly once (GoalId has no ordering of its own, so
    // compare through the inner uuid).
    let mut expected = created.clone();
    expected.sort_by_key(|id| id.0);
    let mut seen_sorted = seen.clone();
    seen_sorted.sort_by_key(|id| id.0);
    assert_eq!(seen_sorted, expected);

    // An offset past the end is an empty page with the total intact.
    let past_end = repo
        .list_page(&filter, &PageRequest::new(Some(3), Some(9)).unwrap())
        .await
        .unwrap();
    assert!(past_end.items.is_empty());
    assert_eq!(past_end.total, 7);

    for id in created {
        repo.delete(id).await.unwrap();
    }
}

/// `total` honours every goal filter but ignores limit/offset.
#[tokio::test]
async fn goal_list_total_honours_filters_but_ignores_paging() {
    let Some(pool) = pool() else { return };
    let repo = PostgresGoalRepository::new(pool);
    let prefix = format!("goal-total-{}", Uuid::new_v4());
    let base = Uuid::new_v4().as_u128();

    for (i, status) in [
        (0u128, Status::Complete),
        (1, Status::Complete),
        (2, Status::OnTrack),
        (3, Status::OnTrack),
        (4, Status::OnTrack),
    ] {
        repo.create(goal_row(
            base + i,
            &format!("{prefix}-{i}"),
            status,
            None,
            None,
            at(2, 1),
        ))
        .await
        .unwrap();
    }

    let filter = GoalListFilter {
        q: Some(prefix.clone()),
        ..Default::default()
    };
    // A deep page of one: the total still counts all five matches.
    let deep = repo
        .list_page(&filter, &PageRequest::new(Some(1), Some(4)).unwrap())
        .await
        .unwrap();
    assert_eq!(deep.total, 5);
    assert_eq!(deep.items.len(), 1);

    // With a status filter the total counts only the two Complete goals.
    let complete = GoalListFilter {
        q: Some(prefix),
        statuses: vec![Status::Complete],
        ..Default::default()
    };
    let page = repo
        .list_page(&complete, &PageRequest::new(Some(1), None).unwrap())
        .await
        .unwrap();
    assert_eq!(page.total, 2);

    for i in 0..5u128 {
        repo.delete(GoalId(Uuid::from_u128(base + i)))
            .await
            .unwrap();
    }
}

/// Every goal filter combines with AND; date bounds are inclusive and exclude
/// undated goals while either bound is set.
#[tokio::test]
async fn goal_list_filters_combine_and_date_bounds_are_inclusive() {
    let Some(pool) = pool() else { return };
    let repo = PostgresGoalRepository::new(pool);
    let prefix = format!("goal-combo-{}", Uuid::new_v4());

    let base = Uuid::new_v4().as_u128();
    let in_range = goal_row(
        base,
        &format!("{prefix}-one"),
        Status::Complete,
        None,
        Some(date(6, 10)),
        at(2, 1),
    );
    let on_boundary = goal_row(
        base + 1,
        &format!("{prefix}-two"),
        Status::Complete,
        None,
        Some(date(6, 1)),
        at(2, 1),
    );
    let too_early = goal_row(
        base + 2,
        &format!("{prefix}-three"),
        Status::Complete,
        None,
        Some(date(5, 31)),
        at(2, 1),
    );
    let wrong_status = goal_row(
        base + 3,
        &format!("{prefix}-four"),
        Status::OnTrack,
        None,
        Some(date(6, 5)),
        at(2, 1),
    );
    let undated = goal_row(
        base + 4,
        &format!("{prefix}-five"),
        Status::Complete,
        None,
        None,
        at(2, 1),
    );
    for goal in [&in_range, &on_boundary, &too_early, &wrong_status, &undated] {
        repo.create(goal.clone()).await.unwrap();
    }

    let filter = GoalListFilter {
        outcomes: vec![],
        q: Some(prefix),
        statuses: vec![Status::Complete],
        target_after: Some(date(6, 1)),
        target_before: Some(date(6, 30)),
    };
    let page = repo
        .list_page(&filter, &PageRequest::new(None, None).unwrap())
        .await
        .unwrap();

    // Only the in-range goal and the one sitting on the lower boundary.
    assert_eq!(
        page.items.iter().map(|g| g.id.0).collect::<Vec<_>>(),
        vec![on_boundary.id.0, in_range.id.0]
    );
    assert_eq!(page.total, 2);

    for goal in [&in_range, &on_boundary, &too_early, &wrong_status, &undated] {
        repo.delete(goal.id).await.unwrap();
    }
}

/// The `q` search on goals is a literal substring: the LIKE wildcards in the
/// needle match only titles containing that exact text.
#[tokio::test]
async fn goal_list_q_matches_wildcard_characters_literally() {
    let Some(pool) = pool() else { return };
    let repo = PostgresGoalRepository::new(pool);
    let prefix = format!("goal-wild-{}", Uuid::new_v4());

    let base = Uuid::new_v4().as_u128();
    let percent = goal_row(
        base,
        &format!("{prefix}-100% done"),
        Status::OnTrack,
        None,
        None,
        at(2, 1),
    );
    let underscore = goal_row(
        base + 1,
        &format!("{prefix}-a_b"),
        Status::OnTrack,
        None,
        None,
        at(2, 1),
    );
    let sibling = goal_row(
        base + 2,
        &format!("{prefix}-axb"),
        Status::OnTrack,
        None,
        None,
        at(2, 1),
    );
    for goal in [&percent, &underscore, &sibling] {
        repo.create(goal.clone()).await.unwrap();
    }

    // A needle ending in `%` finds the literal percent sign only...
    let by_percent = GoalListFilter {
        q: Some(format!("{prefix}-100%")),
        ..Default::default()
    };
    let page = repo
        .list_page(&by_percent, &PageRequest::new(None, None).unwrap())
        .await
        .unwrap();
    assert_eq!(
        page.items.iter().map(|g| g.id.0).collect::<Vec<_>>(),
        vec![percent.id.0]
    );

    // ...and a `_` in the needle is not a one-character wildcard.
    let by_underscore = GoalListFilter {
        q: Some(format!("{prefix}-a_b")),
        ..Default::default()
    };
    let page = repo
        .list_page(&by_underscore, &PageRequest::new(None, None).unwrap())
        .await
        .unwrap();
    assert_eq!(
        page.items.iter().map(|g| g.id.0).collect::<Vec<_>>(),
        vec![underscore.id.0]
    );

    for goal in [&percent, &underscore, &sibling] {
        repo.delete(goal.id).await.unwrap();
    }
}

/// The goal status filter matches the effective status: a manual override
/// wins over the automatic value, so an overridden goal appears under the
/// override's status and not under its own.
#[tokio::test]
async fn goal_list_status_filter_matches_the_effective_status() {
    let Some(pool) = pool() else { return };
    let repo = PostgresGoalRepository::new(pool);
    let prefix = format!("goal-eff-{}", Uuid::new_v4());
    let base = Uuid::new_v4().as_u128();

    // Automatic OnTrack, automatic AtRisk, and an OnTrack goal whose manual
    // override says AtRisk.
    let auto_on_track = goal_row(
        base,
        &format!("{prefix}-one"),
        Status::OnTrack,
        None,
        None,
        at(2, 1),
    );
    let auto_at_risk = goal_row(
        base + 1,
        &format!("{prefix}-two"),
        Status::AtRisk,
        None,
        None,
        at(2, 1),
    );
    let overridden = goal_row(
        base + 2,
        &format!("{prefix}-three"),
        Status::OnTrack,
        Some(Status::AtRisk),
        None,
        at(2, 1),
    );
    for goal in [&auto_on_track, &auto_at_risk, &overridden] {
        repo.create(goal.clone()).await.unwrap();
    }

    let filter = GoalListFilter {
        q: Some(prefix.clone()),
        statuses: vec![Status::AtRisk],
        ..Default::default()
    };
    let page = repo
        .list_page(&filter, &PageRequest::new(None, None).unwrap())
        .await
        .unwrap();
    // The automatic AtRisk goal and the overridden one — not the plain
    // OnTrack goal.
    let mut at_risk: Vec<Uuid> = page.items.iter().map(|g| g.id.0).collect();
    at_risk.sort();
    let mut expected = vec![auto_at_risk.id.0, overridden.id.0];
    expected.sort();
    assert_eq!(at_risk, expected);

    // And the OnTrack filter must not return the overridden goal: for now it
    // is AtRisk, whatever its automatic value says.
    let on_track = GoalListFilter {
        q: Some(prefix),
        statuses: vec![Status::OnTrack],
        ..Default::default()
    };
    let page = repo
        .list_page(&on_track, &PageRequest::new(None, None).unwrap())
        .await
        .unwrap();
    assert_eq!(
        page.items.iter().map(|g| g.id.0).collect::<Vec<_>>(),
        vec![auto_on_track.id.0]
    );

    for goal in [&auto_on_track, &auto_at_risk, &overridden] {
        repo.delete(goal.id).await.unwrap();
    }
}

/// The milestone list's default order: target date ascending with nulls last,
/// then created_at, then id.
#[tokio::test]
async fn milestone_list_page_orders_by_target_date_nulls_last_then_created_at_then_id() {
    let Some(pool) = pool() else { return };
    let repo = PostgresMilestoneRepository::new(pool);
    // A unique title prefix keeps the test independent of other rows.
    let prefix = format!("milestone-order-{}", Uuid::new_v4());
    let base = Uuid::new_v4().as_u128();

    let a = milestone_row(
        base,
        &format!("{prefix}-a"),
        Status::OnTrack,
        None,
        None,
        at(1, 2),
    );
    let b = milestone_row(
        base + 1,
        &format!("{prefix}-b"),
        Status::OnTrack,
        None,
        None,
        at(1, 1),
    );
    let c = milestone_row(
        base + 2,
        &format!("{prefix}-c"),
        Status::OnTrack,
        None,
        Some(date(6, 1)),
        at(1, 3),
    );
    let d = milestone_row(
        base + 3,
        &format!("{prefix}-d"),
        Status::OnTrack,
        None,
        Some(date(6, 1)),
        at(1, 2),
    );
    let e = milestone_row(
        base + 4,
        &format!("{prefix}-e"),
        Status::OnTrack,
        None,
        Some(date(7, 1)),
        at(1, 1),
    );
    for milestone in [&a, &b, &c, &d, &e] {
        repo.create(milestone.clone()).await.unwrap();
    }

    let filter = MilestoneListFilter {
        q: Some(prefix),
        ..Default::default()
    };
    let page = repo
        .list_page(&filter, &PageRequest::new(None, None).unwrap())
        .await
        .unwrap();

    // Dated milestones first (the 6/1 tie breaks on created_at), undated last.
    assert_eq!(
        page.items.iter().map(|m| m.id.0).collect::<Vec<_>>(),
        vec![d.id.0, c.id.0, e.id.0, b.id.0, a.id.0]
    );
    assert_eq!(page.total, 5);

    for milestone in [&a, &b, &c, &d, &e] {
        repo.delete(milestone.id).await.unwrap();
    }
}

/// Paging through many milestones that share one target date returns every
/// match exactly once: no duplicates, no gaps.
#[tokio::test]
async fn milestone_list_page_walks_every_match_exactly_once() {
    let Some(pool) = pool() else { return };
    let repo = PostgresMilestoneRepository::new(pool);
    let prefix = format!("milestone-walk-{}", Uuid::new_v4());
    let base = Uuid::new_v4().as_u128();

    // Seven milestones sharing one target date and created_at: id is their
    // only distinguishing column, so any ordering instability shows up here.
    let mut created = Vec::new();
    for i in 0..7u128 {
        let milestone = milestone_row(
            base + i,
            &format!("{prefix}-{i}"),
            Status::OnTrack,
            None,
            Some(date(5, 5)),
            at(3, 1),
        );
        repo.create(milestone.clone()).await.unwrap();
        created.push(milestone.id);
    }

    let filter = MilestoneListFilter {
        q: Some(prefix),
        ..Default::default()
    };
    let mut seen = Vec::new();
    for offset in [0i64, 3, 6] {
        let page = repo
            .list_page(&filter, &PageRequest::new(Some(3), Some(offset)).unwrap())
            .await
            .unwrap();
        assert_eq!(page.total, 7);
        seen.extend(page.items.iter().map(|m| m.id));
    }
    // Every created milestone exactly once (MilestoneId has no ordering of
    // its own, so compare through the inner uuid).
    let mut expected = created.clone();
    expected.sort_by_key(|id| id.0);
    let mut seen_sorted = seen.clone();
    seen_sorted.sort_by_key(|id| id.0);
    assert_eq!(seen_sorted, expected);

    // An offset past the end is an empty page with the total intact.
    let past_end = repo
        .list_page(&filter, &PageRequest::new(Some(3), Some(9)).unwrap())
        .await
        .unwrap();
    assert!(past_end.items.is_empty());
    assert_eq!(past_end.total, 7);

    for id in created {
        repo.delete(id).await.unwrap();
    }
}

/// `total` honours every milestone filter but ignores limit/offset.
#[tokio::test]
async fn milestone_list_total_honours_filters_but_ignores_paging() {
    let Some(pool) = pool() else { return };
    let repo = PostgresMilestoneRepository::new(pool);
    let prefix = format!("milestone-total-{}", Uuid::new_v4());
    let base = Uuid::new_v4().as_u128();

    for (i, status) in [
        (0u128, Status::Complete),
        (1, Status::Complete),
        (2, Status::OnTrack),
        (3, Status::OnTrack),
        (4, Status::OnTrack),
    ] {
        repo.create(milestone_row(
            base + i,
            &format!("{prefix}-{i}"),
            status,
            None,
            None,
            at(2, 1),
        ))
        .await
        .unwrap();
    }

    let filter = MilestoneListFilter {
        q: Some(prefix.clone()),
        ..Default::default()
    };
    // A deep page of one: the total still counts all five matches.
    let deep = repo
        .list_page(&filter, &PageRequest::new(Some(1), Some(4)).unwrap())
        .await
        .unwrap();
    assert_eq!(deep.total, 5);
    assert_eq!(deep.items.len(), 1);

    // With a status filter the total counts only the two Complete milestones.
    let complete = MilestoneListFilter {
        q: Some(prefix),
        statuses: vec![Status::Complete],
        ..Default::default()
    };
    let page = repo
        .list_page(&complete, &PageRequest::new(Some(1), None).unwrap())
        .await
        .unwrap();
    assert_eq!(page.total, 2);

    for i in 0..5u128 {
        repo.delete(MilestoneId(Uuid::from_u128(base + i)))
            .await
            .unwrap();
    }
}

/// Every milestone filter combines with AND; date bounds are inclusive and
/// exclude undated milestones while either bound is set.
#[tokio::test]
async fn milestone_list_filters_combine_and_date_bounds_are_inclusive() {
    let Some(pool) = pool() else { return };
    let repo = PostgresMilestoneRepository::new(pool);
    let prefix = format!("milestone-combo-{}", Uuid::new_v4());

    let base = Uuid::new_v4().as_u128();
    let in_range = milestone_row(
        base,
        &format!("{prefix}-one"),
        Status::Complete,
        None,
        Some(date(6, 10)),
        at(2, 1),
    );
    let on_boundary = milestone_row(
        base + 1,
        &format!("{prefix}-two"),
        Status::Complete,
        None,
        Some(date(6, 1)),
        at(2, 1),
    );
    let too_early = milestone_row(
        base + 2,
        &format!("{prefix}-three"),
        Status::Complete,
        None,
        Some(date(5, 31)),
        at(2, 1),
    );
    let wrong_status = milestone_row(
        base + 3,
        &format!("{prefix}-four"),
        Status::OnTrack,
        None,
        Some(date(6, 5)),
        at(2, 1),
    );
    let undated = milestone_row(
        base + 4,
        &format!("{prefix}-five"),
        Status::Complete,
        None,
        None,
        at(2, 1),
    );
    for milestone in [&in_range, &on_boundary, &too_early, &wrong_status, &undated] {
        repo.create(milestone.clone()).await.unwrap();
    }

    let filter = MilestoneListFilter {
        q: Some(prefix),
        statuses: vec![Status::Complete],
        target_after: Some(date(6, 1)),
        target_before: Some(date(6, 30)),
    };
    let page = repo
        .list_page(&filter, &PageRequest::new(None, None).unwrap())
        .await
        .unwrap();

    // Only the in-range milestone and the one sitting on the lower boundary.
    assert_eq!(
        page.items.iter().map(|m| m.id.0).collect::<Vec<_>>(),
        vec![on_boundary.id.0, in_range.id.0]
    );
    assert_eq!(page.total, 2);

    for milestone in [&in_range, &on_boundary, &too_early, &wrong_status, &undated] {
        repo.delete(milestone.id).await.unwrap();
    }
}

/// The `q` search on milestones is a literal substring: the LIKE wildcards in
/// the needle match only titles containing that exact text.
#[tokio::test]
async fn milestone_list_q_matches_wildcard_characters_literally() {
    let Some(pool) = pool() else { return };
    let repo = PostgresMilestoneRepository::new(pool);
    let prefix = format!("milestone-wild-{}", Uuid::new_v4());

    let base = Uuid::new_v4().as_u128();
    let percent = milestone_row(
        base,
        &format!("{prefix}-100% done"),
        Status::OnTrack,
        None,
        None,
        at(2, 1),
    );
    let underscore = milestone_row(
        base + 1,
        &format!("{prefix}-a_b"),
        Status::OnTrack,
        None,
        None,
        at(2, 1),
    );
    let sibling = milestone_row(
        base + 2,
        &format!("{prefix}-axb"),
        Status::OnTrack,
        None,
        None,
        at(2, 1),
    );
    for milestone in [&percent, &underscore, &sibling] {
        repo.create(milestone.clone()).await.unwrap();
    }

    // A needle ending in `%` finds the literal percent sign only...
    let by_percent = MilestoneListFilter {
        q: Some(format!("{prefix}-100%")),
        ..Default::default()
    };
    let page = repo
        .list_page(&by_percent, &PageRequest::new(None, None).unwrap())
        .await
        .unwrap();
    assert_eq!(
        page.items.iter().map(|m| m.id.0).collect::<Vec<_>>(),
        vec![percent.id.0]
    );

    // ...and a `_` in the needle is not a one-character wildcard.
    let by_underscore = MilestoneListFilter {
        q: Some(format!("{prefix}-a_b")),
        ..Default::default()
    };
    let page = repo
        .list_page(&by_underscore, &PageRequest::new(None, None).unwrap())
        .await
        .unwrap();
    assert_eq!(
        page.items.iter().map(|m| m.id.0).collect::<Vec<_>>(),
        vec![underscore.id.0]
    );

    for milestone in [&percent, &underscore, &sibling] {
        repo.delete(milestone.id).await.unwrap();
    }
}

/// The milestone status filter matches the effective status: a manual
/// override wins over the automatic value, so an overridden milestone appears
/// under the override's status and not under its own.
#[tokio::test]
async fn milestone_list_status_filter_matches_the_effective_status() {
    let Some(pool) = pool() else { return };
    let repo = PostgresMilestoneRepository::new(pool);
    let prefix = format!("milestone-eff-{}", Uuid::new_v4());
    let base = Uuid::new_v4().as_u128();

    // Automatic OnTrack, automatic AtRisk, and an OnTrack milestone whose
    // manual override says AtRisk.
    let auto_on_track = milestone_row(
        base,
        &format!("{prefix}-one"),
        Status::OnTrack,
        None,
        None,
        at(2, 1),
    );
    let auto_at_risk = milestone_row(
        base + 1,
        &format!("{prefix}-two"),
        Status::AtRisk,
        None,
        None,
        at(2, 1),
    );
    let overridden = milestone_row(
        base + 2,
        &format!("{prefix}-three"),
        Status::OnTrack,
        Some(Status::AtRisk),
        None,
        at(2, 1),
    );
    for milestone in [&auto_on_track, &auto_at_risk, &overridden] {
        repo.create(milestone.clone()).await.unwrap();
    }

    let filter = MilestoneListFilter {
        q: Some(prefix.clone()),
        statuses: vec![Status::AtRisk],
        ..Default::default()
    };
    let page = repo
        .list_page(&filter, &PageRequest::new(None, None).unwrap())
        .await
        .unwrap();
    // The automatic AtRisk milestone and the overridden one — not the plain
    // OnTrack milestone.
    let mut at_risk: Vec<Uuid> = page.items.iter().map(|m| m.id.0).collect();
    at_risk.sort();
    let mut expected = vec![auto_at_risk.id.0, overridden.id.0];
    expected.sort();
    assert_eq!(at_risk, expected);

    // And the OnTrack filter must not return the overridden milestone: for
    // now it is AtRisk, whatever its automatic value says.
    let on_track = MilestoneListFilter {
        q: Some(prefix),
        statuses: vec![Status::OnTrack],
        ..Default::default()
    };
    let page = repo
        .list_page(&on_track, &PageRequest::new(None, None).unwrap())
        .await
        .unwrap();
    assert_eq!(
        page.items.iter().map(|m| m.id.0).collect::<Vec<_>>(),
        vec![auto_on_track.id.0]
    );

    for milestone in [&auto_on_track, &auto_at_risk, &overridden] {
        repo.delete(milestone.id).await.unwrap();
    }
}

#[tokio::test]
async fn task_relation_repository_round_trip() {
    let Some(pool) = pool() else { return };
    let repo = PostgresTaskRelationRepository::new(pool.clone());
    let tasks = PostgresTaskRepository::new(pool);

    let source = test_task(None);
    let target = test_task(None);
    tasks.create(source.clone()).await.unwrap();
    tasks.create(target.clone()).await.unwrap();

    let relation = TaskRelation::new(source.id, target.id, TaskRelationType::Blocks, now());
    assert_eq!(repo.create(relation.clone()).await.unwrap(), relation);

    // find_by_id returns the stored row, and None for an unknown id.
    assert_eq!(
        repo.find_by_id(relation.id).await.unwrap(),
        Some(relation.clone())
    );
    assert!(
        repo.find_by_id(TaskRelationId::new())
            .await
            .unwrap()
            .is_none()
    );

    // The task appears in the listing whether it is the source or the
    // target of the relation.
    assert_eq!(
        repo.list_for_task(source.id).await.unwrap(),
        vec![relation.clone()]
    );
    assert_eq!(
        repo.list_for_task(target.id).await.unwrap(),
        vec![relation.clone()]
    );

    // delete reports whether a row was removed.
    assert!(repo.delete(relation.id).await.unwrap());
    assert!(!repo.delete(relation.id).await.unwrap());
    assert!(repo.list_for_task(source.id).await.unwrap().is_empty());
    assert!(repo.list_for_task(target.id).await.unwrap().is_empty());

    tasks.delete(source.id).await.unwrap();
    tasks.delete(target.id).await.unwrap();
}

#[tokio::test]
async fn duplicate_blocks_relation_is_rejected() {
    let Some(pool) = pool() else { return };
    let repo = PostgresTaskRelationRepository::new(pool.clone());
    let tasks = PostgresTaskRepository::new(pool);

    let a = test_task(None);
    let b = test_task(None);
    tasks.create(a.clone()).await.unwrap();
    tasks.create(b.clone()).await.unwrap();

    let first = TaskRelation::new(a.id, b.id, TaskRelationType::Blocks, now());
    repo.create(first.clone()).await.unwrap();
    assert!(matches!(
        repo.create(TaskRelation::new(
            a.id,
            b.id,
            TaskRelationType::Blocks,
            now()
        ))
        .await,
        Err(TaskRelationCreateError::Duplicate)
    ));
    assert_eq!(repo.list_for_task(a.id).await.unwrap(), vec![first]);

    tasks.delete(a.id).await.unwrap();
    tasks.delete(b.id).await.unwrap();
}

#[tokio::test]
async fn reversed_blocks_relation_is_rejected() {
    let Some(pool) = pool() else { return };
    let repo = PostgresTaskRelationRepository::new(pool.clone());
    let tasks = PostgresTaskRepository::new(pool);

    let a = test_task(None);
    let b = test_task(None);
    tasks.create(a.clone()).await.unwrap();
    tasks.create(b.clone()).await.unwrap();

    repo.create(TaskRelation::new(
        a.id,
        b.id,
        TaskRelationType::Blocks,
        now(),
    ))
    .await
    .unwrap();
    assert!(matches!(
        repo.create(TaskRelation::new(
            b.id,
            a.id,
            TaskRelationType::Blocks,
            now()
        ))
        .await,
        Err(TaskRelationCreateError::ReverseExists)
    ));

    tasks.delete(a.id).await.unwrap();
    tasks.delete(b.id).await.unwrap();
}

#[tokio::test]
async fn normalised_blocked_by_colliding_with_an_existing_blocks_row_is_rejected() {
    let Some(pool) = pool() else { return };
    let repo = PostgresTaskRelationRepository::new(pool.clone());
    let tasks = PostgresTaskRepository::new(pool);

    let a = test_task(None);
    let b = test_task(None);
    tasks.create(a.clone()).await.unwrap();
    tasks.create(b.clone()).await.unwrap();

    repo.create(TaskRelation::new(
        a.id,
        b.id,
        TaskRelationType::Blocks,
        now(),
    ))
    .await
    .unwrap();
    // "b is blocked by a" normalises to the same canonical row: blocks(a -> b).
    let (source, target, kind) =
        TaskRelation::canonical_form(b.id, a.id, TaskRelationType::BlockedBy);
    assert_eq!(
        (source, target, kind),
        (a.id, b.id, TaskRelationType::Blocks)
    );
    assert!(matches!(
        repo.create(TaskRelation::new(source, target, kind, now()))
            .await,
        Err(TaskRelationCreateError::Duplicate)
    ));

    tasks.delete(a.id).await.unwrap();
    tasks.delete(b.id).await.unwrap();
}

#[tokio::test]
async fn relates_to_in_either_order_yields_one_row_and_the_second_is_a_duplicate() {
    let Some(pool) = pool() else { return };
    let repo = PostgresTaskRelationRepository::new(pool.clone());
    let tasks = PostgresTaskRepository::new(pool);

    let a = test_task(None);
    let b = test_task(None);
    tasks.create(a.clone()).await.unwrap();
    tasks.create(b.clone()).await.unwrap();

    // Both submission orders normalise to the same canonical row...
    let (s1, t1, k1) = TaskRelation::canonical_form(a.id, b.id, TaskRelationType::RelatesTo);
    let (s2, t2, k2) = TaskRelation::canonical_form(b.id, a.id, TaskRelationType::RelatesTo);
    assert_eq!((s1, t1, k1), (s2, t2, k2));
    // ...so the second create is a duplicate.
    repo.create(TaskRelation::new(s1, t1, k1, now()))
        .await
        .unwrap();
    assert!(matches!(
        repo.create(TaskRelation::new(s2, t2, k2, now())).await,
        Err(TaskRelationCreateError::Duplicate)
    ));
    assert_eq!(repo.list_for_task(a.id).await.unwrap().len(), 1);

    tasks.delete(a.id).await.unwrap();
    tasks.delete(b.id).await.unwrap();
}

#[tokio::test]
async fn blocks_and_relates_to_between_the_same_tasks_coexist() {
    let Some(pool) = pool() else { return };
    let repo = PostgresTaskRelationRepository::new(pool.clone());
    let tasks = PostgresTaskRepository::new(pool);

    let a = test_task(None);
    let b = test_task(None);
    tasks.create(a.clone()).await.unwrap();
    tasks.create(b.clone()).await.unwrap();

    repo.create(TaskRelation::new(
        a.id,
        b.id,
        TaskRelationType::Blocks,
        now(),
    ))
    .await
    .unwrap();
    let (source, target, kind) =
        TaskRelation::canonical_form(a.id, b.id, TaskRelationType::RelatesTo);
    repo.create(TaskRelation::new(source, target, kind, now()))
        .await
        .unwrap();

    // One row per type: both endpoints list two relations.
    assert_eq!(repo.list_for_task(a.id).await.unwrap().len(), 2);
    assert_eq!(repo.list_for_task(b.id).await.unwrap().len(), 2);

    tasks.delete(a.id).await.unwrap();
    tasks.delete(b.id).await.unwrap();
}

#[tokio::test]
async fn self_relation_is_rejected() {
    let Some(pool) = pool() else { return };
    let repo = PostgresTaskRelationRepository::new(pool.clone());
    let tasks = PostgresTaskRepository::new(pool);

    let a = test_task(None);
    tasks.create(a.clone()).await.unwrap();

    assert!(matches!(
        repo.create(TaskRelation::new(
            a.id,
            a.id,
            TaskRelationType::Blocks,
            now()
        ))
        .await,
        Err(TaskRelationCreateError::SelfRelation)
    ));
    assert!(repo.list_for_task(a.id).await.unwrap().is_empty());

    tasks.delete(a.id).await.unwrap();
}

#[tokio::test]
async fn concurrent_opposite_blocks_creates_leave_exactly_one_row() {
    let Some(pool) = pool() else { return };
    // A second single-connection pool so both inserts are genuinely in flight
    // at once; the shared `pool()` allows only one connection.
    let url = std::env::var("DATABASE_URL").expect("checked by pool()");
    let other = diesel::r2d2::Pool::builder()
        .max_size(1)
        .build(diesel::r2d2::ConnectionManager::<diesel::PgConnection>::new(&url))
        .expect("could not create second test pool");

    let repo_a = PostgresTaskRelationRepository::new(pool.clone());
    let repo_b = PostgresTaskRelationRepository::new(other);
    let tasks = PostgresTaskRepository::new(pool);

    let a = test_task(None);
    let b = test_task(None);
    tasks.create(a.clone()).await.unwrap();
    tasks.create(b.clone()).await.unwrap();

    let (first, second) = tokio::join!(
        repo_a.create(TaskRelation::new(
            a.id,
            b.id,
            TaskRelationType::Blocks,
            now()
        )),
        repo_b.create(TaskRelation::new(
            b.id,
            a.id,
            TaskRelationType::Blocks,
            now()
        )),
    );
    // Exactly one racer won; the loser read the committed row and was told it
    // reversed an existing blocks relation.
    let outcomes = [first, second];
    assert_eq!(outcomes.iter().filter(|outcome| outcome.is_ok()).count(), 1);
    for outcome in &outcomes {
        if let Err(error) = outcome {
            assert!(matches!(error, TaskRelationCreateError::ReverseExists));
        }
    }
    assert_eq!(repo_a.list_for_task(a.id).await.unwrap().len(), 1);

    tasks.delete(a.id).await.unwrap();
    tasks.delete(b.id).await.unwrap();
}

#[tokio::test]
async fn deleting_either_task_cascades_its_relations() {
    let Some(pool) = pool() else { return };
    let repo = PostgresTaskRelationRepository::new(pool.clone());
    let tasks = PostgresTaskRepository::new(pool);

    // Without ON DELETE CASCADE the delete itself would fail; a surviving
    // relation row would still join to the task in the listing below.
    let a = test_task(None);
    let b = test_task(None);
    tasks.create(a.clone()).await.unwrap();
    tasks.create(b.clone()).await.unwrap();
    let relation = TaskRelation::new(a.id, b.id, TaskRelationType::Blocks, now());
    repo.create(relation.clone()).await.unwrap();

    tasks.delete(a.id).await.unwrap();
    assert!(repo.find_by_id(relation.id).await.unwrap().is_none());
    assert!(repo.list_for_task(b.id).await.unwrap().is_empty());
    tasks.delete(b.id).await.unwrap();

    // And the other direction.
    let a = test_task(None);
    let b = test_task(None);
    tasks.create(a.clone()).await.unwrap();
    tasks.create(b.clone()).await.unwrap();
    let relation = TaskRelation::new(a.id, b.id, TaskRelationType::Blocks, now());
    repo.create(relation.clone()).await.unwrap();

    tasks.delete(b.id).await.unwrap();
    assert!(repo.find_by_id(relation.id).await.unwrap().is_none());
    assert!(repo.list_for_task(a.id).await.unwrap().is_empty());
    tasks.delete(a.id).await.unwrap();
}

/// A relation with a fixed id and created_at for ordering tests.
fn relation_on(
    id: u128,
    source: TaskId,
    target: TaskId,
    kind: TaskRelationType,
    created_at: DateTime<Utc>,
) -> TaskRelation {
    let mut relation = TaskRelation::new(source, target, kind, created_at);
    relation.id = TaskRelationId(Uuid::from_u128(id));
    relation
}

/// The single boolean column of an `EXISTS (…)` probe.
#[derive(diesel::QueryableByName)]
struct Exists {
    #[diesel(sql_type = diesel::sql_types::Bool)]
    exists: bool,
}

/// One backfilled legacy snapshot row, read back by raw SQL.
#[derive(diesel::QueryableByName, PartialEq, Debug)]
struct SnapshotBackfillRow {
    #[diesel(sql_type = diesel::sql_types::Text)]
    reason: String,
    #[diesel(sql_type = diesel::sql_types::Text)]
    status_source: String,
    #[diesel(sql_type = diesel::sql_types::Date)]
    snapshot_date: NaiveDate,
    #[diesel(sql_type = diesel::sql_types::Int2)]
    percent_complete: i16,
}

/// A legacy snapshot row read back after the revert: the columns the down
/// migration keeps or recreates, proving the rows survive it. The dropped
/// `note` cannot come back — a destructive revert drops its data.
#[derive(diesel::QueryableByName, PartialEq, Debug)]
struct SnapshotRevertedRow {
    #[diesel(sql_type = diesel::sql_types::Timestamptz)]
    recorded_at: DateTime<Utc>,
    #[diesel(sql_type = diesel::sql_types::Text)]
    status: String,
    #[diesel(sql_type = diesel::sql_types::Int2)]
    percent_complete: i16,
}

fn constraint_exists(conn: &mut diesel::PgConnection, name: &str) -> bool {
    let Exists { exists } = diesel::sql_query(format!(
        "SELECT EXISTS (SELECT 1 FROM pg_constraint WHERE conname = '{name}') AS exists"
    ))
    .get_result(conn)
    .expect("could not probe pg_constraint");
    exists
}

fn index_exists(conn: &mut diesel::PgConnection, name: &str) -> bool {
    let Exists { exists } = diesel::sql_query(format!(
        "SELECT EXISTS (SELECT 1 FROM pg_indexes WHERE indexname = '{name}') AS exists"
    ))
    .get_result(conn)
    .expect("could not probe pg_indexes");
    exists
}

fn column_exists(conn: &mut diesel::PgConnection, table: &str, column: &str) -> bool {
    let Exists { exists } = diesel::sql_query(format!(
        "SELECT EXISTS (SELECT 1 FROM information_schema.columns \
         WHERE table_name = '{table}' AND column_name = '{column}') AS exists"
    ))
    .get_result(conn)
    .expect("could not probe information_schema.columns");
    exists
}

/// Read one relation row back by id, or `None` when it is gone.
fn stored_relation(conn: &mut diesel::PgConnection, id: TaskRelationId) -> Option<TaskRelation> {
    let row: Option<TaskRelationRow> = task_relations::table
        .find(id.0)
        .first(conn)
        .optional()
        .expect("could not read back a seeded row");
    row.map(task_relation_from_row)
        .transpose()
        .expect("row maps to a domain relation")
}

#[tokio::test]
async fn task_relation_migration_cleans_offending_rows_and_reverts() {
    let Some(url) = std::env::var("DATABASE_URL").ok() else {
        // In CI these tests must run: a green build that skipped them proves nothing.
        if std::env::var_os("CI").is_some() {
            panic!("DATABASE_URL is not set; refusing to skip Postgres tests in CI");
        }
        return;
    };

    // This test drops and re-adds the 3.6 constraints, so it runs on a scratch
    // database instead of sharing the schema with the other (parallel) tests.
    // A scratch database left behind by a crashed run is dropped again here.
    let db_name = "minerva_task_relation_migration_test";
    let admin_pool = diesel::r2d2::Pool::builder()
        .max_size(1)
        .build(diesel::r2d2::ConnectionManager::<diesel::PgConnection>::new(&url))
        .expect("could not create admin test pool");
    {
        let mut conn = admin_pool.get().expect("admin pool connects");
        conn.batch_execute(format!("DROP DATABASE IF EXISTS {db_name}").as_str())
            .expect("could not drop a stale scratch database");
        conn.batch_execute(format!("CREATE DATABASE {db_name}").as_str())
            .expect("could not create the scratch database");
    }

    let slash = url.rfind('/').expect("DATABASE_URL names a database");
    let scratch_pool = diesel::r2d2::Pool::builder()
        .max_size(1)
        .build(
            diesel::r2d2::ConnectionManager::<diesel::PgConnection>::new(
                url[..slash + 1].to_owned() + db_name,
            ),
        )
        .expect("could not create scratch test pool");

    // Fresh database: the embedded migrations apply cleanly, including the
    // 3.6 one.
    infrastructure::migrations::run_migrations(&scratch_pool)
        .expect("migrations failed on a fresh database");

    {
        let mut conn = scratch_pool.get().expect("scratch pool connects");
        // Back to the schema this migration started from...
        conn.batch_execute(
            "DROP INDEX IF EXISTS task_relations_unique_relates_to_pair;
             DROP INDEX IF EXISTS task_relations_unique_blocks_pair;
             ALTER TABLE task_relations DROP CONSTRAINT IF EXISTS task_relations_no_self_relation;",
        )
        .expect("could not reset to the pre-migration schema");

        // ...with rows that violate it: a self-relation; reversed `blocks`
        // rows for one pair (the older must survive); duplicate `relates_to`
        // rows for another.
        let a = test_task(None);
        let b = test_task(None);
        let c = test_task(None);
        for task in [&a, &b, &c] {
            diesel::insert_into(tasks::table)
                .values((
                    tasks::id.eq(task.id.0),
                    tasks::title.eq("Migration test task"),
                    tasks::status.eq("backlog"),
                    tasks::created_at.eq(&task.created_at),
                    tasks::updated_at.eq(&task.updated_at),
                ))
                .execute(&mut conn)
                .expect("could not seed a task");
        }
        let self_relation = relation_on(10, a.id, a.id, TaskRelationType::Blocks, at(1, 1));
        let old_blocks = relation_on(11, a.id, b.id, TaskRelationType::Blocks, at(1, 2));
        let new_blocks = relation_on(12, b.id, a.id, TaskRelationType::Blocks, at(1, 3));
        let first_relates = relation_on(13, a.id, c.id, TaskRelationType::RelatesTo, at(1, 4));
        let second_relates = relation_on(14, c.id, a.id, TaskRelationType::RelatesTo, at(1, 5));
        for (relation, kind) in [
            (&self_relation, "blocks"),
            (&old_blocks, "blocks"),
            (&new_blocks, "blocks"),
            (&first_relates, "relates_to"),
            (&second_relates, "relates_to"),
        ] {
            diesel::insert_into(task_relations::table)
                .values((
                    task_relations::id.eq(relation.id.0),
                    task_relations::source_task_id.eq(relation.source_task_id.0),
                    task_relations::target_task_id.eq(relation.target_task_id.0),
                    task_relations::relation_type.eq(kind),
                    task_relations::created_at.eq(&relation.created_at),
                ))
                .execute(&mut conn)
                .expect("could not seed an offending row");
        }

        // The migration applies over the mess and leaves only canonical rows.
        conn.batch_execute(include_str!(
            "../../migrations/20261007000001_constrain_task_relations/up.sql"
        ))
        .expect("up migration failed on a database with offending rows");

        // The self-relation is gone and each pair keeps exactly its oldest row.
        assert!(stored_relation(&mut conn, self_relation.id).is_none());
        assert_eq!(
            stored_relation(&mut conn, old_blocks.id),
            Some(old_blocks.clone())
        );
        assert!(stored_relation(&mut conn, new_blocks.id).is_none());
        assert_eq!(
            stored_relation(&mut conn, first_relates.id),
            Some(first_relates.clone())
        );
        assert!(stored_relation(&mut conn, second_relates.id).is_none());

        // The new constraints are in place.
        assert!(constraint_exists(
            &mut conn,
            "task_relations_no_self_relation"
        ));
        assert!(index_exists(&mut conn, "task_relations_unique_blocks_pair"));
        assert!(index_exists(
            &mut conn,
            "task_relations_unique_relates_to_pair"
        ));

        // And the migration reverts cleanly.
        conn.batch_execute(include_str!(
            "../../migrations/20261007000001_constrain_task_relations/down.sql"
        ))
        .expect("down migration failed");
        assert!(!constraint_exists(
            &mut conn,
            "task_relations_no_self_relation"
        ));
        assert!(!index_exists(
            &mut conn,
            "task_relations_unique_blocks_pair"
        ));
        assert!(!index_exists(
            &mut conn,
            "task_relations_unique_relates_to_pair"
        ));
        // The surviving rows are untouched by the revert.
        assert_eq!(stored_relation(&mut conn, old_blocks.id), Some(old_blocks));
    }

    drop(scratch_pool);
    let mut conn = admin_pool.get().expect("admin pool connects");
    conn.batch_execute(format!("DROP DATABASE {db_name}").as_str())
        .expect("could not drop the scratch database");
}

#[tokio::test]
async fn list_for_task_is_ordered_by_created_at_then_id() {
    let Some(pool) = pool() else { return };
    let repo = PostgresTaskRelationRepository::new(pool.clone());
    let tasks = PostgresTaskRepository::new(pool);

    let task = test_task(None);
    tasks.create(task.clone()).await.unwrap();
    let others: Vec<Task> = (0..3).map(|_| test_task(None)).collect();
    for other in &others {
        tasks.create(other.clone()).await.unwrap();
    }

    // created_at decides first; a tie on created_at is broken by id. The task
    // is the source of two rows and the target of one.
    let earliest = relation_on(1, task.id, others[0].id, TaskRelationType::Blocks, at(1, 1));
    let tied_lower_id = relation_on(
        2,
        task.id,
        others[1].id,
        TaskRelationType::RelatesTo,
        at(1, 2),
    );
    let tied_higher_id = relation_on(4, others[2].id, task.id, TaskRelationType::Blocks, at(1, 2));
    for relation in [&earliest, &tied_lower_id, &tied_higher_id] {
        repo.create(relation.clone()).await.unwrap();
    }

    assert_eq!(
        repo.list_for_task(task.id).await.unwrap(),
        vec![earliest, tied_lower_id, tied_higher_id]
    );

    tasks.delete(task.id).await.unwrap();
    for other in &others {
        tasks.delete(other.id).await.unwrap();
    }
}

#[tokio::test]
async fn progress_snapshot_repository_round_trip() {
    let Some(pool) = pool() else { return };
    let repo = PostgresProgressSnapshotRepository::new(pool.clone());
    let goals = PostgresGoalRepository::new(pool.clone());
    let milestones = PostgresMilestoneRepository::new(pool);

    let goal = test_goal();
    let milestone = test_milestone();
    goals.create(goal.clone()).await.unwrap();
    milestones.create(milestone.clone()).await.unwrap();

    // Two of the goal's snapshots share a taken_at, so the listing order is
    // taken_at first and id second: the pinned ids put 1 before 3.
    let mut first = NewSnapshot::new(
        ProgressTarget::Goal(goal.id),
        Status::OnTrack,
        StatusSource::Computed,
        at(1, 15),
        SnapshotReason::ManualChange,
        None,
    )
    .unwrap();
    first.id = ProgressSnapshotId(Uuid::from_u128(1));
    let mut second = NewSnapshot::new(
        ProgressTarget::Goal(goal.id),
        Status::AtRisk,
        StatusSource::Computed,
        at(1, 16),
        SnapshotReason::Daily,
        None,
    )
    .unwrap();
    second.id = ProgressSnapshotId(Uuid::from_u128(2));
    let mut third = NewSnapshot::new(
        ProgressTarget::Goal(goal.id),
        Status::OffTrack,
        StatusSource::ManualOverride,
        at(1, 15),
        SnapshotReason::Daily,
        None,
    )
    .unwrap();
    third.id = ProgressSnapshotId(Uuid::from_u128(3));

    let stored_first = repo.record(first).await.unwrap();
    let stored_second = repo.record(second).await.unwrap();
    let stored_third = repo.record(third).await.unwrap();
    assert_eq!(
        repo.list_for_goal(goal.id).await.unwrap(),
        vec![stored_first, stored_third, stored_second]
    );

    // A milestone snapshot carries the 0-100 percentage the API reports; a
    // goal's is None. One target's snapshots never leak into the other's.
    let for_milestone = NewSnapshot::new(
        ProgressTarget::Milestone(milestone.id),
        Status::Complete,
        StatusSource::Computed,
        at(1, 17),
        SnapshotReason::ManualChange,
        Some(100),
    )
    .unwrap();
    let stored_milestone = repo.record(for_milestone).await.unwrap();
    assert_eq!(stored_milestone.percent_complete(), Some(100));
    assert_eq!(repo.list_for_goal(goal.id).await.unwrap().len(), 3);
    assert_eq!(
        repo.list_for_milestone(milestone.id).await.unwrap(),
        vec![stored_milestone]
    );

    // Deleting the entities cascades their snapshot history.
    goals.delete(goal.id).await.unwrap();
    milestones.delete(milestone.id).await.unwrap();
    assert!(repo.list_for_goal(goal.id).await.unwrap().is_empty());
    assert!(
        repo.list_for_milestone(milestone.id)
            .await
            .unwrap()
            .is_empty()
    );
}

#[tokio::test]
async fn record_daily_batch_inserts_once_per_entity_per_day() {
    let Some(pool) = pool() else { return };
    let repo = PostgresProgressSnapshotRepository::new(pool.clone());
    let goals = PostgresGoalRepository::new(pool.clone());
    let milestones = PostgresMilestoneRepository::new(pool);

    let goal = test_goal();
    let milestone = test_milestone();
    goals.create(goal.clone()).await.unwrap();
    milestones.create(milestone.clone()).await.unwrap();

    fn daily(target: ProgressTarget, taken_at: DateTime<Utc>) -> NewSnapshot {
        NewSnapshot::new(
            target,
            Status::OnTrack,
            StatusSource::Computed,
            taken_at,
            SnapshotReason::Daily,
            None,
        )
        .unwrap()
    }

    let goal_row = daily(ProgressTarget::Goal(goal.id), at(3, 10));
    let milestone_row = daily(ProgressTarget::Milestone(milestone.id), at(3, 10));

    // One statement for a mixed batch: one row per entity kind.
    assert_eq!(
        repo.record_daily_batch(&[goal_row.clone(), milestone_row.clone()])
            .await
            .unwrap(),
        2
    );
    // The daily unique index: the same entities on the same day insert
    // nothing, even re-sent as a whole batch...
    assert_eq!(
        repo.record_daily_batch(&[goal_row.clone(), milestone_row.clone()])
            .await
            .unwrap(),
        0
    );
    // ...while a new day for one of them still inserts, in a mixed batch.
    let next_day = daily(ProgressTarget::Goal(goal.id), at(3, 11));
    assert_eq!(
        repo.record_daily_batch(&[next_day, goal_row])
            .await
            .unwrap(),
        1
    );
    // An empty batch makes no database call and reports zero.
    assert_eq!(repo.record_daily_batch(&[]).await.unwrap(), 0);

    goals.delete(goal.id).await.unwrap();
    milestones.delete(milestone.id).await.unwrap();
}

#[tokio::test]
async fn manual_change_snapshots_never_block_the_daily_row() {
    let Some(pool) = pool() else { return };
    let repo = PostgresProgressSnapshotRepository::new(pool.clone());
    let goals = PostgresGoalRepository::new(pool);

    let goal = test_goal();
    goals.create(goal.clone()).await.unwrap();

    fn snapshot(
        target: ProgressTarget,
        taken_at: DateTime<Utc>,
        reason: SnapshotReason,
    ) -> NewSnapshot {
        NewSnapshot::new(
            target,
            Status::OnTrack,
            StatusSource::Computed,
            taken_at,
            reason,
            None,
        )
        .unwrap()
    }

    let target = ProgressTarget::Goal(goal.id);
    // Two manual-change snapshots for the same day are both kept — they are
    // never unique-constrained...
    repo.record(snapshot(target, at(4, 1), SnapshotReason::ManualChange))
        .await
        .unwrap();
    repo.record(snapshot(target, at(4, 2), SnapshotReason::ManualChange))
        .await
        .unwrap();
    // ...so the day's daily row still lands alongside them...
    assert_eq!(
        repo.record_daily_batch(&[snapshot(target, at(4, 3), SnapshotReason::Daily)])
            .await
            .unwrap(),
        1
    );
    // ...and a manual change after the daily one is kept too.
    repo.record(snapshot(target, at(4, 4), SnapshotReason::ManualChange))
        .await
        .unwrap();

    let listed = repo.list_for_goal(goal.id).await.unwrap();
    assert_eq!(
        listed.iter().map(|s| s.taken_at).collect::<Vec<_>>(),
        vec![at(4, 1), at(4, 2), at(4, 3), at(4, 4)]
    );

    goals.delete(goal.id).await.unwrap();
}

#[tokio::test]
async fn entity_ids_missing_daily_lists_only_entities_without_a_daily_row() {
    let Some(pool) = pool() else { return };
    let repo = PostgresProgressSnapshotRepository::new(pool.clone());
    let goals = PostgresGoalRepository::new(pool.clone());
    let milestones = PostgresMilestoneRepository::new(pool);

    // A random base keeps the fixed ids clear of the other tests' rows.
    let base = Uuid::new_v4().as_u128();
    let g1 = goal_on(base + 1, None, at(5, 1));
    let g2 = goal_on(base + 2, None, at(5, 1));
    let g3 = goal_on(base + 3, None, at(5, 1));
    let g4 = goal_on(base + 4, None, at(5, 1));
    for goal in [&g1, &g2, &g3, &g4] {
        goals.create(goal.clone()).await.unwrap();
    }
    let m1 = milestone_on(base + 10, None, at(5, 1));
    let m2 = milestone_on(base + 11, None, at(5, 1));
    for milestone in [&m1, &m2] {
        milestones.create(milestone.clone()).await.unwrap();
    }

    fn snapshot(
        target: ProgressTarget,
        taken_at: DateTime<Utc>,
        reason: SnapshotReason,
    ) -> NewSnapshot {
        NewSnapshot::new(
            target,
            Status::OnTrack,
            StatusSource::Computed,
            taken_at,
            reason,
            None,
        )
        .unwrap()
    }

    // g1 has its daily row for the day; g2 only a manual one; g3 nothing;
    // g4 a daily row for another day. m1 daily, m2 manual-only.
    repo.record(snapshot(
        ProgressTarget::Goal(g1.id),
        at(5, 2),
        SnapshotReason::Daily,
    ))
    .await
    .unwrap();
    repo.record(snapshot(
        ProgressTarget::Goal(g2.id),
        at(5, 2),
        SnapshotReason::ManualChange,
    ))
    .await
    .unwrap();
    repo.record(snapshot(
        ProgressTarget::Goal(g4.id),
        at(5, 1),
        SnapshotReason::Daily,
    ))
    .await
    .unwrap();
    repo.record(snapshot(
        ProgressTarget::Milestone(m1.id),
        at(5, 2),
        SnapshotReason::Daily,
    ))
    .await
    .unwrap();
    repo.record(snapshot(
        ProgressTarget::Milestone(m2.id),
        at(5, 2),
        SnapshotReason::ManualChange,
    ))
    .await
    .unwrap();

    let (missing_goals, missing_milestones) =
        repo.entity_ids_missing_daily(date(5, 2)).await.unwrap();

    // The work list covers every entity in the database, so rows from other
    // tests may appear alongside; assert this test's own entities instead. A
    // daily row for the day excludes (g1, m1); a manual-only one does not
    // (g2, m2); neither does a daily row for another day (g4); nothing at all
    // includes (g3).
    assert!(!missing_goals.contains(&g1.id));
    assert!(missing_goals.contains(&g2.id));
    assert!(missing_goals.contains(&g3.id));
    assert!(missing_goals.contains(&g4.id));
    assert!(!missing_milestones.contains(&m1.id));
    assert!(missing_milestones.contains(&m2.id));

    // Each list is in id order, as the sweep expects.
    let mut ordered = missing_goals.clone();
    ordered.sort_by_key(|id| id.0);
    assert_eq!(missing_goals, ordered);
    let mut ordered = missing_milestones.clone();
    ordered.sort_by_key(|id| id.0);
    assert_eq!(missing_milestones, ordered);

    for goal in [&g1, &g2, &g3, &g4] {
        goals.delete(goal.id).await.unwrap();
    }
    milestones.delete(m1.id).await.unwrap();
    milestones.delete(m2.id).await.unwrap();
}

/// D5: the status and reason rules hold at the database level too — unknown
/// values are rejected by the CHECK constraints even when inserted directly,
/// and a goal snapshot's NULL percent complete is accepted now.
#[tokio::test]
async fn progress_snapshot_checks_reject_unknown_status_and_reason() {
    let Some(pool) = pool() else { return };
    let goals = PostgresGoalRepository::new(pool.clone());
    let goal = test_goal();
    goals.create(goal.clone()).await.unwrap();

    let mut conn = pool.get().expect("pool connection");
    let id = Uuid::new_v4();
    let goal_id = goal.id.0;
    let mut insert = |status: &str, reason: &str| {
        diesel::sql_query(format!(
            "INSERT INTO progress_snapshots \
             (id, goal_id, taken_at, snapshot_date, status, status_source, reason, percent_complete) \
             VALUES ('{id}', '{goal_id}', now(), (now() AT TIME ZONE 'UTC')::date, {status}, 'computed', {reason}, NULL)"
        ))
        .execute(&mut conn)
    };
    // An unknown status...
    let err = insert("'bogus'", "'daily'").unwrap_err();
    assert!(matches!(
        err,
        diesel::result::Error::DatabaseError(DatabaseErrorKind::CheckViolation, _)
    ));
    // ...and an unknown reason are rejected.
    let err = insert("'on_track'", "'weekly'").unwrap_err();
    assert!(matches!(
        err,
        diesel::result::Error::DatabaseError(DatabaseErrorKind::CheckViolation, _)
    ));
    // A goal row with a NULL percent complete is accepted.
    insert("'on_track'", "'manual_change'")
        .expect("a goal snapshot may leave percent_complete NULL");

    drop(conn);
    goals.delete(goal.id).await.unwrap();
}

#[tokio::test]
async fn user_identity_repository_round_trip() {
    let Some(pool) = pool() else { return };
    let identities = PostgresUserIdentityRepository::new(pool.clone());
    let users = PostgresUserRepository::new(pool.clone());

    // A passwordless user: its identity link is the only way in.
    let now = now();
    let user = User {
        id: UserId::new(),
        email: format!("identity-{}@example.com", Uuid::new_v4()),
        password_hash: None,
        display_name: "Identity test user".into(),
        role: Role::ReadOnly,
        deactivated_at: None,
        role_managed_by_sso: false,
        sso_role_exempt: false,
        created_at: now,
        updated_at: now,
    };
    users.create(user.clone()).await.unwrap();

    let identity = UserIdentity::new(
        user.id,
        "https://idp.example".into(),
        format!("sub-{}", Uuid::new_v4()),
        Some(user.email.clone()),
        now,
    );
    identities.create(identity.clone()).await.unwrap();

    let found = identities
        .find_by_issuer_and_subject("https://idp.example".into(), identity.subject.clone())
        .await
        .unwrap()
        .expect("identity to exist");
    assert_eq!(found, identity);
    assert_eq!(
        identities.list_for_user(user.id).await.unwrap(),
        vec![identity.clone()]
    );

    // The (issuer, subject) pair is unique: linking it a second time is a conflict.
    let duplicate = UserIdentity::new(
        user.id,
        "https://idp.example".into(),
        identity.subject.clone(),
        None,
        now,
    );
    assert!(matches!(
        identities.create(duplicate).await,
        Err(RepositoryError::Conflict(_))
    ));

    // UserRepository has no delete yet; dropping the user row directly also
    // cascade-deletes its identity links.
    let mut conn = pool.get().unwrap();
    diesel::delete(infrastructure::schema::users::table.find(user.id.0))
        .execute(&mut conn)
        .unwrap();
}

#[tokio::test]
async fn user_repository_round_trip() {
    let Some(pool) = pool() else { return };
    let users = PostgresUserRepository::new(pool.clone());
    let now = now();
    let email = format!("user-{}@example.com", Uuid::new_v4());
    // Staff on purpose: a non-default role proves the column round-trips its
    // own value rather than a database default.
    let user = User {
        id: UserId::new(),
        email: email.clone(),
        password_hash: Some("not-a-real-hash".into()),
        display_name: "Round trip user".into(),
        role: Role::Staff,
        deactivated_at: None,
        role_managed_by_sso: false,
        sso_role_exempt: false,
        created_at: now,
        updated_at: now,
    };

    let created = users.create(user).await.expect("create");
    assert_eq!(created.email, email);

    let by_id = users
        .find_by_id(created.id)
        .await
        .expect("find by id")
        .expect("user exists");
    assert_eq!(by_id, created);

    // Lookups are case-insensitive: the port lowercases before querying.
    let by_email = users
        .find_by_email(email.to_uppercase())
        .await
        .expect("find by email")
        .expect("user found by mixed-case email");
    assert_eq!(by_email, created);

    // A duplicate (normalized) email violates the unique constraint.
    let duplicate = User {
        id: UserId::new(),
        email: email.clone(),
        password_hash: None,
        display_name: "Duplicate".into(),
        role: Role::ReadOnly,
        deactivated_at: None,
        role_managed_by_sso: false,
        sso_role_exempt: false,
        created_at: now,
        updated_at: now,
    };
    assert!(matches!(
        users.create(duplicate).await,
        Err(RepositoryError::Conflict(_))
    ));

    // Update the row (including its role) and read it back.
    let mut updated = created.clone();
    updated.display_name = "Updated name".into();
    updated.role = Role::Admin;
    let updated = users.update(updated).await.expect("update");
    let reloaded = users
        .find_by_id(created.id)
        .await
        .expect("reload")
        .expect("user exists");
    assert_eq!(reloaded, updated);

    // A passwordless account (SSO-only) round-trips as `None`, not an empty
    // string.
    let passwordless = User {
        id: UserId::new(),
        email: format!("passwordless-{}@example.com", Uuid::new_v4()),
        password_hash: None,
        display_name: "Passwordless".into(),
        role: Role::ReadOnly,
        deactivated_at: None,
        role_managed_by_sso: false,
        sso_role_exempt: false,
        created_at: now,
        updated_at: now,
    };
    let created_pw = users
        .create(passwordless)
        .await
        .expect("create passwordless");
    let reloaded_pw = users
        .find_by_id(created_pw.id)
        .await
        .expect("reload passwordless")
        .expect("passwordless user exists");
    assert_eq!(reloaded_pw.password_hash, None);

    // Characterization: `find_by_email` lowercases only the *query*. A row
    // stored with mixed case (bypassing the auth layer's normalization) is
    // never found. Every current write path normalizes, so this stays latent —
    // pinned here so a future change to the lookup (e.g. `LOWER(email) =
    // LOWER(?)`) surfaces as a test failure instead of a silent behaviour
    // change.
    let mixed_case_email = format!("Mixed-Case-{}@example.com", Uuid::new_v4());
    let mixed_case = User {
        id: UserId::new(),
        email: mixed_case_email.clone(),
        password_hash: None,
        display_name: "Mixed case".into(),
        role: Role::ReadOnly,
        deactivated_at: None,
        role_managed_by_sso: false,
        sso_role_exempt: false,
        created_at: now,
        updated_at: now,
    };
    let mixed = users
        .create(mixed_case)
        .await
        .expect("create mixed-case user");
    assert!(
        users
            .find_by_email(mixed_case_email.to_lowercase())
            .await
            .expect("find mixed-case")
            .is_none()
    );

    // UserRepository has no delete yet; drop the rows directly (sessions and
    // identities would cascade).
    let mut conn = pool.get().unwrap();
    for id in [created.id, created_pw.id, mixed.id] {
        diesel::delete(infrastructure::schema::users::table.find(id.0))
            .execute(&mut conn)
            .unwrap();
    }
}

#[tokio::test]
async fn create_if_no_users_refuses_when_any_user_exists() {
    let Some(pool) = pool() else { return };
    let users = PostgresUserRepository::new(pool.clone());
    let now = now();
    // The tests share one database, so the users table is never empty here:
    // only the "users already exist" branch can be exercised. The empty-table
    // branch (the actual insert) is covered by the fake-based unit tests in
    // application/src/bootstrap.rs.
    let first = User {
        id: UserId::new(),
        email: format!("bootstrap-{}@example.com", Uuid::new_v4()),
        password_hash: Some("not-a-real-hash".into()),
        display_name: "Bootstrap blocker".into(),
        role: Role::ReadOnly,
        deactivated_at: None,
        role_managed_by_sso: false,
        sso_role_exempt: false,
        created_at: now,
        updated_at: now,
    };
    users.create(first.clone()).await.expect("create");

    let second = User {
        id: UserId::new(),
        email: format!("bootstrap-second-{}@example.com", Uuid::new_v4()),
        password_hash: Some("not-a-real-hash".into()),
        display_name: "Second admin".into(),
        role: Role::Admin,
        deactivated_at: None,
        role_managed_by_sso: false,
        sso_role_exempt: false,
        created_at: now,
        updated_at: now,
    };
    let inserted = users
        .create_if_no_users(second.clone())
        .await
        .expect("create_if_no_users");
    assert!(inserted.is_none(), "no insert while a user exists");
    assert!(users.find_by_id(second.id).await.unwrap().is_none());

    // UserRepository has no delete yet; drop the row directly.
    let mut conn = pool.get().unwrap();
    diesel::delete(infrastructure::schema::users::table.find(first.id.0))
        .execute(&mut conn)
        .unwrap();
}

#[tokio::test]
async fn role_managed_by_sso_change_writes_role_and_flag_under_the_lock() {
    let Some(pool) = pool() else { return };
    let users = PostgresUserRepository::new(pool.clone());
    let now = now();
    let make_user = |name: &str| User {
        id: UserId::new(),
        email: format!("{name}-{}@example.com", Uuid::new_v4()),
        password_hash: None,
        display_name: name.into(),
        role: Role::Admin,
        deactivated_at: None,
        role_managed_by_sso: false,
        sso_role_exempt: false,
        created_at: now,
        updated_at: now,
    };

    // Two active admins so the last-admin guard stays out of the way.
    let a = users.create(make_user("first")).await.expect("create A");
    let b = users.create(make_user("second")).await.expect("create B");

    // The role and the flag land in one write...
    let changed = users
        .apply_access_change(a.id, AccessChange::RoleManagedBySso(Role::Staff))
        .await
        .expect("demote A while B is still an admin");
    assert_eq!(changed.role, Role::Staff);
    assert!(changed.role_managed_by_sso);

    // ...and re-applying the same role with the flag set is a no-op.
    let again = users
        .apply_access_change(a.id, AccessChange::RoleManagedBySso(Role::Staff))
        .await
        .expect("re-apply");
    assert_eq!(again.role, Role::Staff);
    assert!(again.role_managed_by_sso);

    // The same role without the flag still writes: the flag is part of the
    // state being applied. (The last-admin guard this variant also enforces
    // counts every active admin in the shared test database, so it cannot be
    // asserted here; the fake-based service tests cover it.)
    let flagged = users
        .apply_access_change(b.id, AccessChange::RoleManagedBySso(Role::Admin))
        .await
        .expect("flag B without a role change");
    assert_eq!(flagged.role, Role::Admin);
    assert!(flagged.role_managed_by_sso);

    // UserRepository has no delete yet; drop the rows directly.
    let mut conn = pool.get().unwrap();
    for id in [a.id, b.id] {
        diesel::delete(infrastructure::schema::users::table.find(id.0))
            .execute(&mut conn)
            .unwrap();
    }
}

/// A task comment with a fresh id and fixed timestamps (exact to the second,
/// so Postgres round-trips them).
fn test_comment(task_id: TaskId, body: &str) -> TaskComment {
    let now = at(1, 1);
    TaskComment {
        id: TaskCommentId(Uuid::new_v4()),
        task_id,
        author_id: None,
        body: body.to_owned(),
        created_at: now,
        updated_at: now,
    }
}

/// D20: comments round-trip — create then find; `set_body` changes only the
/// body and `updated_at` (a repeated body writes nothing); delete is a hard
/// delete; deleting the task cascades the comments; deleting the author via
/// direct SQL NULLs the reference and keeps the comment.
#[tokio::test]
async fn task_comment_round_trip() {
    let Some(pool) = pool() else { return };
    let repo = PostgresTaskCommentRepository::new(pool.clone());
    let tasks = PostgresTaskRepository::new(pool.clone());
    let users = PostgresUserRepository::new(pool.clone());

    // Any user may be an author; the repository only stores the reference.
    let now = now();
    let user = User {
        id: UserId::new(),
        email: format!("comment-author-{}@example.com", Uuid::new_v4()),
        password_hash: None,
        display_name: "Comment author test user".into(),
        role: Role::Staff,
        deactivated_at: None,
        role_managed_by_sso: false,
        sso_role_exempt: false,
        created_at: now,
        updated_at: now,
    };
    users.create(user.clone()).await.unwrap();

    let task = test_task(None);
    tasks.create(task.clone()).await.unwrap();

    // create then find round-trips every field.
    let mut comment = test_comment(task.id, "First pass notes.");
    comment.author_id = Some(user.id);
    repo.create(comment.clone()).await.unwrap();
    assert_eq!(
        repo.find_by_id(comment.id).await.unwrap(),
        Some(comment.clone())
    );

    // set_body changes only the body and updated_at...
    let edited = repo
        .set_body(comment.id, "Edited notes.".to_owned())
        .await
        .unwrap();
    assert_eq!(edited.body, "Edited notes.");
    assert_eq!(edited.task_id, task.id);
    assert_eq!(edited.author_id, Some(user.id));
    assert_eq!(edited.created_at, at(1, 1));
    assert!(edited.updated_at > at(1, 1));
    // ...and the stored row agrees with what the setter returned.
    assert_eq!(
        repo.find_by_id(comment.id).await.unwrap(),
        Some(edited.clone())
    );

    // A repeated body writes nothing: the stored row is identical,
    // updated_at included (D20).
    let same = repo
        .set_body(comment.id, "Edited notes.".to_owned())
        .await
        .unwrap();
    assert_eq!(same, edited);

    // Unknown ids are a typed NotFound for set_body and delete.
    assert!(matches!(
        repo.set_body(TaskCommentId::new(), "x".to_owned()).await,
        Err(RepositoryError::NotFound)
    ));
    assert!(matches!(
        repo.delete(TaskCommentId::new()).await,
        Err(RepositoryError::NotFound)
    ));

    // Delete is a hard delete.
    repo.delete(comment.id).await.unwrap();
    assert_eq!(repo.find_by_id(comment.id).await.unwrap(), None);

    // Deleting the author via direct SQL NULLs the reference and keeps the
    // comment (ON DELETE SET NULL, D20).
    let mut second = test_comment(task.id, "Survives the author.");
    second.author_id = Some(user.id);
    repo.create(second.clone()).await.unwrap();
    {
        let mut conn = pool.get().expect("pool connection");
        diesel::sql_query(format!("DELETE FROM users WHERE id = '{}'", user.id.0))
            .execute(&mut conn)
            .unwrap();
    }
    second.author_id = None;
    assert_eq!(
        repo.find_by_id(second.id).await.unwrap().as_ref(),
        Some(&second)
    );

    // Deleting the task cascades its comments (ON DELETE CASCADE).
    tasks.delete(task.id).await.unwrap();
    assert_eq!(repo.find_by_id(second.id).await.unwrap(), None);
}

/// D20: a task's thread reads oldest first (created_at, then id), and the
/// page total counts only that task's comments.
#[tokio::test]
async fn task_comment_list_page_orders_oldest_first_with_an_id_tie_break() {
    let Some(pool) = pool() else { return };
    let repo = PostgresTaskCommentRepository::new(pool.clone());
    let tasks = PostgresTaskRepository::new(pool.clone());

    let task_a = test_task(None);
    let task_b = test_task(None);
    tasks.create(task_a.clone()).await.unwrap();
    tasks.create(task_b.clone()).await.unwrap();

    // Six comments on task A, all with the same created_at and inserted in a
    // shuffled order, so only the (created_at, id) order can explain the
    // answer; one comment on task B at the same instant.
    let base = Uuid::new_v4().as_u128();
    for offset in [5u128, 3, 1, 4, 0, 2] {
        let mut comment = test_comment(task_a.id, &format!("comment {offset}"));
        comment.id = TaskCommentId(Uuid::from_u128(base + offset));
        repo.create(comment).await.unwrap();
    }
    repo.create(test_comment(task_b.id, "other task"))
        .await
        .unwrap();

    // A paging walk over the identical timestamps yields every row exactly
    // once, in id order...
    let mut seen = Vec::new();
    for offset in [0i64, 3, 6] {
        let page = repo
            .list_page_for_task(task_a.id, &PageRequest::new(Some(3), Some(offset)).unwrap())
            .await
            .unwrap();
        // ...and the total counts only task A's comments, ignoring paging.
        assert_eq!(page.total, 6);
        seen.extend(page.items.iter().map(|comment| comment.id.0.as_u128()));
    }
    assert_eq!(seen, (0..6).map(|i| base + i).collect::<Vec<_>>());

    // An offset past the end is an empty page with the total intact...
    let page = repo
        .list_page_for_task(task_a.id, &PageRequest::new(None, Some(100)).unwrap())
        .await
        .unwrap();
    assert!(page.items.is_empty());
    assert_eq!(page.total, 6);

    // ...another task's thread is independent, and an unknown task is an
    // empty page, not an error (D16).
    let page = repo
        .list_page_for_task(task_b.id, &PageRequest::new(None, None).unwrap())
        .await
        .unwrap();
    assert_eq!(page.total, 1);
    let page = repo
        .list_page_for_task(TaskId::new(), &PageRequest::new(None, None).unwrap())
        .await
        .unwrap();
    assert!(page.items.is_empty());
    assert_eq!(page.total, 0);

    // Deleting the tasks cascades their comments.
    tasks.delete(task_a.id).await.unwrap();
    tasks.delete(task_b.id).await.unwrap();
}

/// D20: the body rule holds at the database level too — a blank body (any
/// whitespace, including newlines) and a 4001-character body are rejected by
/// the CHECK constraint even when inserted directly, while exactly 4000
/// characters is accepted.
#[tokio::test]
async fn task_comment_body_check_rejects_blank_and_overlong_bodies() {
    let Some(pool) = pool() else { return };
    let mut conn = pool.get().expect("pool connection");

    let task_id = Uuid::new_v4();
    diesel::sql_query(format!(
        "INSERT INTO tasks (id, title, status, created_at, updated_at) \
         VALUES ('{task_id}', 't', 'backlog', now(), now())"
    ))
    .execute(&mut conn)
    .unwrap();

    let mut insert = |id: Uuid, body_sql: &str| {
        diesel::sql_query(format!(
            "INSERT INTO task_comments (id, task_id, body, created_at, updated_at) \
             VALUES ('{id}', '{task_id}', {body_sql}, now(), now())"
        ))
        .execute(&mut conn)
    };

    // Blank after trimming whitespace, including newlines and tabs.
    let err = insert(Uuid::new_v4(), "E'   \\n\\t  '").unwrap_err();
    assert!(matches!(
        err,
        diesel::result::Error::DatabaseError(DatabaseErrorKind::CheckViolation, _)
    ));
    // One character over the limit.
    let err = insert(Uuid::new_v4(), &format!("'{}'", "a".repeat(4001))).unwrap_err();
    assert!(matches!(
        err,
        diesel::result::Error::DatabaseError(DatabaseErrorKind::CheckViolation, _)
    ));
    // Exactly 4000 characters, with padding that trims away, is accepted.
    insert(Uuid::new_v4(), &format!("' {} \n'", "a".repeat(4000)))
        .expect("a 4000-character body satisfies the CHECK");

    // Cleanup: deleting the task cascades the one stored comment.
    diesel::sql_query(format!("DELETE FROM tasks WHERE id = '{task_id}'"))
        .execute(&mut conn)
        .unwrap();
}

#[tokio::test]
async fn progress_snapshot_migration_backfills_legacy_rows_and_reverts() {
    let Some(url) = std::env::var("DATABASE_URL").ok() else {
        // In CI these tests must run: a green build that skipped them proves nothing.
        if std::env::var_os("CI").is_some() {
            panic!("DATABASE_URL is not set; refusing to skip Postgres tests in CI");
        }
        return;
    };

    // This test drops and re-adds the 3.14 columns, so it runs on a scratch
    // database instead of sharing the schema with the other (parallel) tests.
    // A scratch database left behind by a crashed run is dropped again here.
    let db_name = "minerva_progress_snapshot_migration_test";
    let admin_pool = diesel::r2d2::Pool::builder()
        .max_size(1)
        .build(diesel::r2d2::ConnectionManager::<diesel::PgConnection>::new(&url))
        .expect("could not create admin test pool");
    {
        let mut conn = admin_pool.get().expect("admin pool connects");
        conn.batch_execute(format!("DROP DATABASE IF EXISTS {db_name}").as_str())
            .expect("could not drop a stale scratch database");
        conn.batch_execute(format!("CREATE DATABASE {db_name}").as_str())
            .expect("could not create the scratch database");
    }

    let slash = url.rfind('/').expect("DATABASE_URL names a database");
    let scratch_pool = diesel::r2d2::Pool::builder()
        .max_size(1)
        .build(
            diesel::r2d2::ConnectionManager::<diesel::PgConnection>::new(
                url[..slash + 1].to_owned() + db_name,
            ),
        )
        .expect("could not create scratch test pool");

    // Fresh database: the embedded migrations apply cleanly, including the
    // 3.14 one.
    infrastructure::migrations::run_migrations(&scratch_pool)
        .expect("migrations failed on a fresh database");

    {
        let mut conn = scratch_pool.get().expect("scratch pool connects");
        // Back to the schema this migration started from...
        conn.batch_execute(include_str!(
            "../../migrations/20261119000001_reshape_progress_snapshots/down.sql"
        ))
        .expect("could not reset to the pre-migration schema");

        // ...with legacy rows: one per entity kind, in the old shape.
        let goal_id = Uuid::new_v4();
        let milestone_id = Uuid::new_v4();
        diesel::insert_into(goals::table)
            .values((
                goals::id.eq(goal_id),
                goals::title.eq("Migration test goal"),
                goals::status.eq("on_track"),
                goals::status_source.eq("computed"),
                goals::created_at.eq(&at(1, 1)),
                goals::updated_at.eq(&at(1, 1)),
                // Only the snapshot columns are reverted here; the goals
                // table keeps its current shape, including D24's required
                // measure and start_date.
                goals::start_date.eq(date(1, 1)),
                goals::measure_kind.eq("yes_no"),
            ))
            .execute(&mut conn)
            .expect("could not seed a goal");
        diesel::insert_into(milestones::table)
            .values((
                milestones::id.eq(milestone_id),
                milestones::title.eq("Migration test milestone"),
                milestones::status.eq("on_track"),
                milestones::status_source.eq("computed"),
                milestones::created_at.eq(&at(1, 1)),
                milestones::updated_at.eq(&at(1, 1)),
            ))
            .execute(&mut conn)
            .expect("could not seed a milestone");

        let legacy_goal = Uuid::new_v4();
        conn.batch_execute(
            format!(
                "INSERT INTO progress_snapshots \
                 (id, goal_id, recorded_at, status, percent_complete, note) \
                 VALUES ('{legacy_goal}', '{goal_id}', '2026-01-15T23:30:00Z', 'on_track', 42, 'legacy note')"
            )
            .as_str(),
        )
        .expect("could not seed a legacy goal snapshot");
        let legacy_milestone = Uuid::new_v4();
        conn.batch_execute(
            format!(
                "INSERT INTO progress_snapshots \
                 (id, milestone_id, recorded_at, status, percent_complete, note) \
                 VALUES ('{legacy_milestone}', '{milestone_id}', '2026-01-16T00:30:00Z', 'complete', 100, NULL)"
            )
            .as_str(),
        )
        .expect("could not seed a legacy milestone snapshot");

        // The migration applies over the legacy data and backfills it...
        conn.batch_execute(include_str!(
            "../../migrations/20261119000001_reshape_progress_snapshots/up.sql"
        ))
        .expect("up migration failed on a database with legacy rows");

        // ...as manual-change rows of system-computed status, dated by the
        // UTC calendar day of taken_at (23:30Z stays on the 15th).
        let row: SnapshotBackfillRow = diesel::sql_query(format!(
            "SELECT reason, status_source, snapshot_date, percent_complete \
             FROM progress_snapshots WHERE id = '{legacy_goal}'"
        ))
        .get_result(&mut conn)
        .expect("could not read the backfilled goal row");
        assert_eq!(
            row,
            SnapshotBackfillRow {
                reason: "manual_change".into(),
                status_source: "computed".into(),
                snapshot_date: date(1, 15),
                percent_complete: 42,
            }
        );
        let row: SnapshotBackfillRow = diesel::sql_query(format!(
            "SELECT reason, status_source, snapshot_date, percent_complete \
             FROM progress_snapshots WHERE id = '{legacy_milestone}'"
        ))
        .get_result(&mut conn)
        .expect("could not read the backfilled milestone row");
        assert_eq!(
            row,
            SnapshotBackfillRow {
                reason: "manual_change".into(),
                status_source: "computed".into(),
                snapshot_date: date(1, 16),
                percent_complete: 100,
            }
        );

        // The new indexes are in place and the old single-column ones gone.
        assert!(index_exists(&mut conn, "idx_progress_snapshots_daily_goal"));
        assert!(index_exists(
            &mut conn,
            "idx_progress_snapshots_daily_milestone"
        ));
        assert!(index_exists(
            &mut conn,
            "idx_progress_snapshots_goal_taken_at"
        ));
        assert!(index_exists(
            &mut conn,
            "idx_progress_snapshots_milestone_taken_at"
        ));
        assert!(index_exists(
            &mut conn,
            "idx_progress_snapshots_snapshot_date"
        ));
        assert!(!index_exists(&mut conn, "idx_progress_snapshots_goal_id"));
        assert!(!index_exists(
            &mut conn,
            "idx_progress_snapshots_milestone_id"
        ));

        // And the migration reverts cleanly over the backfilled rows.
        conn.batch_execute(include_str!(
            "../../migrations/20261119000001_reshape_progress_snapshots/down.sql"
        ))
        .expect("down migration failed");
        assert!(column_exists(
            &mut conn,
            "progress_snapshots",
            "recorded_at"
        ));
        assert!(column_exists(&mut conn, "progress_snapshots", "note"));
        assert!(!column_exists(&mut conn, "progress_snapshots", "taken_at"));
        assert!(!column_exists(
            &mut conn,
            "progress_snapshots",
            "snapshot_date"
        ));
        assert!(!column_exists(&mut conn, "progress_snapshots", "reason"));
        assert!(!column_exists(
            &mut conn,
            "progress_snapshots",
            "status_source"
        ));
        assert!(index_exists(&mut conn, "idx_progress_snapshots_goal_id"));
        assert!(index_exists(
            &mut conn,
            "idx_progress_snapshots_milestone_id"
        ));
        // The rows survive the revert with their surviving data intact.
        let row: SnapshotRevertedRow = diesel::sql_query(format!(
            "SELECT recorded_at, status, percent_complete \
             FROM progress_snapshots WHERE id = '{legacy_goal}'"
        ))
        .get_result(&mut conn)
        .expect("could not read the reverted row");
        assert_eq!(
            row,
            SnapshotRevertedRow {
                recorded_at: Utc.with_ymd_and_hms(2026, 1, 15, 23, 30, 0).unwrap(),
                status: "on_track".into(),
                percent_complete: 42,
            }
        );
    }

    drop(scratch_pool);
    let mut conn = admin_pool.get().expect("admin pool connects");
    conn.batch_execute(format!("DROP DATABASE {db_name}").as_str())
        .expect("could not drop the scratch database");
}

/// Dashboard read model (roadmap 3.15, D22): on a fresh database the rollups
/// are all zeros and the manually-set list empty; with seeded rows the counts
/// follow the effective status (the override when set), flag only overridden
/// rows as manual, keep goals and milestones separate, and list the manually
/// set items goals first in the shared default order. A scratch database, like
/// the migration test above: the assertions are exact, so the tables must not
/// be shared with the parallel tests.
#[tokio::test]
async fn dashboard_rollup_counts_effective_status_and_lists_manually_set_items() {
    let Some(url) = std::env::var("DATABASE_URL").ok() else {
        // In CI these tests must run: a green build that skipped them proves nothing.
        if std::env::var_os("CI").is_some() {
            panic!("DATABASE_URL is not set; refusing to skip Postgres tests in CI");
        }
        return;
    };

    let db_name = "minerva_dashboard_test";
    let admin_pool = diesel::r2d2::Pool::builder()
        .max_size(1)
        .build(diesel::r2d2::ConnectionManager::<diesel::PgConnection>::new(&url))
        .expect("could not create admin test pool");
    {
        let mut conn = admin_pool.get().expect("admin pool connects");
        conn.batch_execute(format!("DROP DATABASE IF EXISTS {db_name}").as_str())
            .expect("could not drop a stale scratch database");
        conn.batch_execute(format!("CREATE DATABASE {db_name}").as_str())
            .expect("could not create the scratch database");
    }

    let slash = url.rfind('/').expect("DATABASE_URL names a database");
    let scratch_pool = diesel::r2d2::Pool::builder()
        .max_size(1)
        .build(
            diesel::r2d2::ConnectionManager::<diesel::PgConnection>::new(
                url[..slash + 1].to_owned() + db_name,
            ),
        )
        .expect("could not create scratch test pool");
    infrastructure::migrations::run_migrations(&scratch_pool)
        .expect("migrations failed on a fresh database");

    let dashboard = PostgresDashboardRepository::new(scratch_pool.clone());

    // An empty database: all four statuses present, zero when none.
    let goals = dashboard
        .status_rollup(DashboardKind::Goal)
        .await
        .expect("goal rollup");
    assert_eq!(goals, StatusRollup::default());
    assert_eq!(goals.total(), 0);
    assert_eq!(goals.manual(), 0);
    let milestones = dashboard
        .status_rollup(DashboardKind::Milestone)
        .await
        .expect("milestone rollup");
    assert_eq!(milestones, StatusRollup::default());
    assert!(
        dashboard
            .manually_set_items()
            .await
            .expect("items")
            .is_empty()
    );

    // Seed rows with known statuses and overrides.
    let base = Uuid::new_v4().as_u128();
    let goals_repo = PostgresGoalRepository::new(scratch_pool.clone());
    let g1 = goal_row(base + 1, "dash-g1", Status::OnTrack, None, None, at(1, 1));
    // The override moves this row from at_risk to complete.
    let g2 = goal_row(
        base + 2,
        "dash-g2",
        Status::AtRisk,
        Some(Status::Complete),
        None,
        at(1, 2),
    );
    let g3 = goal_row(
        base + 3,
        "dash-g3",
        Status::OffTrack,
        None,
        Some(date(5, 5)),
        at(1, 3),
    );
    let g4 = goal_row(
        base + 4,
        "dash-g4",
        Status::Complete,
        None,
        Some(date(1, 1)),
        at(1, 4),
    );
    // An override equal to the automatic value is still manual.
    let g5 = goal_row(
        base + 5,
        "dash-g5",
        Status::OnTrack,
        Some(Status::OnTrack),
        Some(date(3, 1)),
        at(1, 5),
    );
    for goal in [&g1, &g2, &g3, &g4, &g5] {
        goals_repo.create(goal.clone()).await.expect("create goal");
    }
    let milestones_repo = PostgresMilestoneRepository::new(scratch_pool.clone());
    // The override moves this row from on_track to off_track.
    let m1 = milestone_row(
        base + 10,
        "dash-m1",
        Status::OnTrack,
        Some(Status::OffTrack),
        None,
        at(1, 6),
    );
    let m2 = milestone_row(
        base + 11,
        "dash-m2",
        Status::AtRisk,
        None,
        Some(date(2, 2)),
        at(1, 7),
    );
    for milestone in [&m1, &m2] {
        milestones_repo
            .create(milestone.clone())
            .await
            .expect("create milestone");
    }

    // The counts follow the effective status; only overridden rows are manual.
    let goals = dashboard
        .status_rollup(DashboardKind::Goal)
        .await
        .expect("goal rollup");
    assert_eq!(
        goals.on_track,
        StatusCount {
            count: 2,
            manual: 1
        }
    );
    assert_eq!(goals.at_risk, StatusCount::default());
    assert_eq!(
        goals.off_track,
        StatusCount {
            count: 1,
            manual: 0
        }
    );
    assert_eq!(
        goals.complete,
        StatusCount {
            count: 2,
            manual: 1
        }
    );
    assert_eq!(goals.total(), 5);
    assert_eq!(goals.manual(), 2);
    // The milestones are counted separately.
    let milestones = dashboard
        .status_rollup(DashboardKind::Milestone)
        .await
        .expect("milestone rollup");
    assert_eq!(milestones.on_track, StatusCount::default());
    assert_eq!(
        milestones.at_risk,
        StatusCount {
            count: 1,
            manual: 0
        }
    );
    assert_eq!(
        milestones.off_track,
        StatusCount {
            count: 1,
            manual: 1
        }
    );
    assert_eq!(milestones.complete, StatusCount::default());
    assert_eq!(milestones.total(), 2);
    assert_eq!(milestones.manual(), 1);

    // The manually set items: goals before milestones, each in the shared
    // default order — target date ascending NULLS LAST, then created_at, id.
    let items = dashboard.manually_set_items().await.expect("items");
    let expected = [
        (
            DashboardEntityId::Goal(g5.id),
            Status::OnTrack,
            Status::OnTrack,
            Some(date(3, 1)),
        ),
        (
            DashboardEntityId::Goal(g2.id),
            Status::Complete,
            Status::AtRisk,
            None,
        ),
        (
            DashboardEntityId::Milestone(m1.id),
            Status::OffTrack,
            Status::OnTrack,
            None,
        ),
    ];
    assert_eq!(items.len(), expected.len());
    for (item, (entity, status, automatic_status, target_date)) in items.iter().zip(expected) {
        assert_eq!(item.entity, entity);
        assert_eq!(item.status, status);
        assert_eq!(item.automatic_status, automatic_status);
        assert_eq!(item.target_date, target_date);
    }

    // The repositories hold their own handles on the pool; drop them first,
    // or a connection to the scratch database stays open and Postgres refuses
    // to drop it.
    drop(dashboard);
    drop(goals_repo);
    drop(milestones_repo);
    drop(scratch_pool);
    let mut conn = admin_pool.get().expect("admin pool connects");
    conn.batch_execute(format!("DROP DATABASE {db_name}").as_str())
        .expect("could not drop the scratch database");
}

/// One instant in 2026 at a given hour, for same-day taken_at ordering.
fn at_hour(month: u32, day: u32, hour: u32) -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, month, day, hour, 0, 0).unwrap()
}

#[tokio::test]
async fn dashboard_status_trend_reads_the_latest_snapshot_per_entity_per_day() {
    let Some(url) = std::env::var("DATABASE_URL").ok() else {
        // In CI these tests must run: a green build that skipped them proves nothing.
        if std::env::var_os("CI").is_some() {
            panic!("DATABASE_URL is not set; refusing to skip Postgres tests in CI");
        }
        return;
    };

    let db_name = "minerva_dashboard_trend_test";
    let admin_pool = diesel::r2d2::Pool::builder()
        .max_size(1)
        .build(diesel::r2d2::ConnectionManager::<diesel::PgConnection>::new(&url))
        .expect("could not create admin test pool");
    {
        let mut conn = admin_pool.get().expect("admin pool connects");
        conn.batch_execute(format!("DROP DATABASE IF EXISTS {db_name}").as_str())
            .expect("could not drop a stale scratch database");
        conn.batch_execute(format!("CREATE DATABASE {db_name}").as_str())
            .expect("could not create the scratch database");
    }

    let slash = url.rfind('/').expect("DATABASE_URL names a database");
    let scratch_pool = diesel::r2d2::Pool::builder()
        .max_size(1)
        .build(
            diesel::r2d2::ConnectionManager::<diesel::PgConnection>::new(
                url[..slash + 1].to_owned() + db_name,
            ),
        )
        .expect("could not create scratch test pool");
    infrastructure::migrations::run_migrations(&scratch_pool)
        .expect("migrations failed on a fresh database");

    let dashboard = PostgresDashboardRepository::new(scratch_pool.clone());
    let snapshots = PostgresProgressSnapshotRepository::new(scratch_pool.clone());
    let goals_repo = PostgresGoalRepository::new(scratch_pool.clone());
    let milestones_repo = PostgresMilestoneRepository::new(scratch_pool.clone());

    let base = Uuid::new_v4().as_u128();
    let g_a = goal_row(base + 1, "trend-ga", Status::OnTrack, None, None, at(3, 1));
    let g_b = goal_row(base + 2, "trend-gb", Status::OnTrack, None, None, at(3, 1));
    let m_a = milestone_row(base + 11, "trend-ma", Status::OnTrack, None, None, at(3, 1));
    let m_b = milestone_row(base + 12, "trend-mb", Status::OnTrack, None, None, at(3, 1));
    for goal in [&g_a, &g_b] {
        goals_repo.create(goal.clone()).await.expect("create goal");
    }
    for milestone in [&m_a, &m_b] {
        milestones_repo
            .create(milestone.clone())
            .await
            .expect("create milestone");
    }

    async fn record(
        snapshots: &PostgresProgressSnapshotRepository,
        target: ProgressTarget,
        status: Status,
        source: StatusSource,
        taken_at: DateTime<Utc>,
        reason: SnapshotReason,
        percent: Option<u8>,
    ) {
        let snapshot = NewSnapshot::new(target, status, source, taken_at, reason, percent)
            .expect("a valid snapshot");
        snapshots.record(snapshot).await.expect("record");
    }

    // gA on March 1: a daily row in the morning and a manual change later in
    // the day — only the latest counts for that day.
    record(
        &snapshots,
        ProgressTarget::Goal(g_a.id),
        Status::OnTrack,
        StatusSource::Computed,
        at_hour(3, 1, 8),
        SnapshotReason::Daily,
        None,
    )
    .await;
    record(
        &snapshots,
        ProgressTarget::Goal(g_a.id),
        Status::Complete,
        StatusSource::ManualOverride,
        at_hour(3, 1, 14),
        SnapshotReason::ManualChange,
        None,
    )
    .await;
    // gA on March 2.
    record(
        &snapshots,
        ProgressTarget::Goal(g_a.id),
        Status::AtRisk,
        StatusSource::Computed,
        at_hour(3, 2, 9),
        SnapshotReason::Daily,
        None,
    )
    .await;
    // gA on March 4: two rows share a taken_at — the later id wins.
    let mut tie_first = NewSnapshot::new(
        ProgressTarget::Goal(g_a.id),
        Status::OnTrack,
        StatusSource::Computed,
        at_hour(3, 4, 9),
        SnapshotReason::ManualChange,
        None,
    )
    .unwrap();
    tie_first.id = ProgressSnapshotId(Uuid::from_u128(base + 100));
    let mut tie_second = NewSnapshot::new(
        ProgressTarget::Goal(g_a.id),
        Status::OffTrack,
        StatusSource::Computed,
        at_hour(3, 4, 9),
        SnapshotReason::ManualChange,
        None,
    )
    .unwrap();
    tie_second.id = ProgressSnapshotId(Uuid::from_u128(base + 101));
    snapshots.record(tie_first).await.expect("record");
    snapshots.record(tie_second).await.expect("record");
    // gB: one row on March 2 (a second entity, same day) plus rows outside
    // the window on both sides.
    record(
        &snapshots,
        ProgressTarget::Goal(g_b.id),
        Status::OnTrack,
        StatusSource::Computed,
        at_hour(3, 2, 10),
        SnapshotReason::Daily,
        None,
    )
    .await;
    record(
        &snapshots,
        ProgressTarget::Goal(g_b.id),
        Status::Complete,
        StatusSource::Computed,
        at_hour(2, 28, 9),
        SnapshotReason::Daily,
        None,
    )
    .await;
    record(
        &snapshots,
        ProgressTarget::Goal(g_b.id),
        Status::OnTrack,
        StatusSource::Computed,
        at_hour(3, 5, 9),
        SnapshotReason::Daily,
        None,
    )
    .await;
    // mA carries a percent on both days; mB's March 2 row has none.
    record(
        &snapshots,
        ProgressTarget::Milestone(m_a.id),
        Status::OnTrack,
        StatusSource::Computed,
        at_hour(3, 1, 9),
        SnapshotReason::Daily,
        Some(50),
    )
    .await;
    record(
        &snapshots,
        ProgressTarget::Milestone(m_a.id),
        Status::OffTrack,
        StatusSource::Computed,
        at_hour(3, 2, 9),
        SnapshotReason::Daily,
        Some(100),
    )
    .await;
    record(
        &snapshots,
        ProgressTarget::Milestone(m_b.id),
        Status::OnTrack,
        StatusSource::Computed,
        at_hour(3, 2, 11),
        SnapshotReason::Daily,
        None,
    )
    .await;

    // Goals: exactly the three days that have snapshots — March 3 has none,
    // so it never appears (no carry-forward). Dates ascending.
    let goals = dashboard
        .status_trend(DashboardKind::Goal, date(3, 1), date(3, 4))
        .await
        .expect("goal trend");
    assert_eq!(goals.len(), 3);
    assert_eq!(
        goals[0],
        TrendRow {
            date: date(3, 1),
            on_track: 0,
            at_risk: 0,
            off_track: 0,
            complete: 1,
            manual: 1,
            percent_sum: 0,
            percent_count: 0,
        }
    );
    // March 2 counts the two entities independently under their own statuses.
    assert_eq!(
        goals[1],
        TrendRow {
            date: date(3, 2),
            on_track: 1,
            at_risk: 1,
            off_track: 0,
            complete: 0,
            manual: 0,
            percent_sum: 0,
            percent_count: 0,
        }
    );
    // March 4: the later id won the taken_at tie.
    assert_eq!(
        goals[2],
        TrendRow {
            date: date(3, 4),
            on_track: 0,
            at_risk: 0,
            off_track: 1,
            complete: 0,
            manual: 0,
            percent_sum: 0,
            percent_count: 0,
        }
    );

    // The window is inclusive on both ends and excludes rows outside it: the
    // February 28 and March 5 rows never appear.
    let narrow = dashboard
        .status_trend(DashboardKind::Goal, date(3, 2), date(3, 3))
        .await
        .expect("goal trend");
    assert_eq!(narrow.len(), 1);
    assert_eq!(narrow[0].date, date(3, 2));

    // Milestones: a separate series that never mixes in the goal rows. The
    // percent sum and count cover only the rows that carry a percent.
    let milestones = dashboard
        .status_trend(DashboardKind::Milestone, date(3, 1), date(3, 4))
        .await
        .expect("milestone trend");
    assert_eq!(milestones.len(), 2);
    assert_eq!(
        milestones[0],
        TrendRow {
            date: date(3, 1),
            on_track: 1,
            at_risk: 0,
            off_track: 0,
            complete: 0,
            manual: 0,
            percent_sum: 50,
            percent_count: 1,
        }
    );
    assert_eq!(
        milestones[1],
        TrendRow {
            date: date(3, 2),
            on_track: 1,
            at_risk: 0,
            off_track: 1,
            complete: 0,
            manual: 0,
            percent_sum: 100,
            percent_count: 1,
        }
    );

    // Deleting an entity takes its history with it: gA was the only goal row
    // on March 1 and March 4, so those days disappear.
    goals_repo.delete(g_a.id).await.expect("delete goal");
    let after = dashboard
        .status_trend(DashboardKind::Goal, date(3, 1), date(3, 4))
        .await
        .expect("goal trend");
    assert_eq!(after.len(), 1);
    assert_eq!(after[0].date, date(3, 2));

    // The repositories hold their own handles on the pool; drop them first,
    // or a connection to the scratch database stays open and Postgres refuses
    // to drop it.
    drop(dashboard);
    drop(snapshots);
    drop(goals_repo);
    drop(milestones_repo);
    drop(scratch_pool);
    let mut conn = admin_pool.get().expect("admin pool connects");
    conn.batch_execute(format!("DROP DATABASE {db_name}").as_str())
        .expect("could not drop the scratch database");
}

#[tokio::test]
async fn dashboard_timeline_orders_filters_and_lists_links() {
    let Some(url) = std::env::var("DATABASE_URL").ok() else {
        // In CI these tests must run: a green build that skipped them proves nothing.
        if std::env::var_os("CI").is_some() {
            panic!("DATABASE_URL is not set; refusing to skip Postgres tests in CI");
        }
        return;
    };

    let db_name = "minerva_dashboard_timeline_test";
    let admin_pool = diesel::r2d2::Pool::builder()
        .max_size(1)
        .build(diesel::r2d2::ConnectionManager::<diesel::PgConnection>::new(&url))
        .expect("could not create admin test pool");
    {
        let mut conn = admin_pool.get().expect("admin pool connects");
        conn.batch_execute(format!("DROP DATABASE IF EXISTS {db_name}").as_str())
            .expect("could not drop a stale scratch database");
        conn.batch_execute(format!("CREATE DATABASE {db_name}").as_str())
            .expect("could not create the scratch database");
    }

    let slash = url.rfind('/').expect("DATABASE_URL names a database");
    let scratch_pool = diesel::r2d2::Pool::builder()
        .max_size(1)
        .build(
            diesel::r2d2::ConnectionManager::<diesel::PgConnection>::new(
                url[..slash + 1].to_owned() + db_name,
            ),
        )
        .expect("could not create scratch test pool");
    infrastructure::migrations::run_migrations(&scratch_pool)
        .expect("migrations failed on a fresh database");

    let dashboard = PostgresDashboardRepository::new(scratch_pool.clone());
    let goals_repo = PostgresGoalRepository::new(scratch_pool.clone());
    let milestones_repo = PostgresMilestoneRepository::new(scratch_pool.clone());
    let links = PostgresGoalMilestoneRepository::new(scratch_pool.clone());

    // An empty database: both arrays and the links are empty.
    let empty = dashboard
        .timeline(TimelineFilter::default())
        .await
        .expect("timeline");
    assert!(empty.goals.is_empty());
    assert!(empty.milestones.is_empty());
    assert!(empty.links.is_empty());

    let base = Uuid::new_v4().as_u128();
    // Two goals share a target date: created_at breaks the tie. g2 is undated
    // and sorts last; g1 carries an override so the row reports both values.
    let g1 = goal_row(
        base + 1,
        "tl-g1",
        Status::OnTrack,
        Some(Status::Complete),
        Some(date(5, 5)),
        at(1, 1),
    );
    let g2 = goal_row(base + 2, "tl-g2", Status::AtRisk, None, None, at(1, 2));
    let g3 = goal_row(
        base + 3,
        "tl-g3",
        Status::OffTrack,
        None,
        Some(date(5, 5)),
        at(1, 3),
    );
    let g4 = goal_row(
        base + 4,
        "tl-g4",
        Status::Complete,
        None,
        Some(date(2, 2)),
        at(1, 4),
    );
    for goal in [&g1, &g2, &g3, &g4] {
        goals_repo.create(goal.clone()).await.expect("create goal");
    }
    let m1 = milestone_row(
        base + 10,
        "tl-m1",
        Status::OnTrack,
        None,
        Some(date(5, 5)),
        at(1, 5),
    );
    let m2 = milestone_row(base + 11, "tl-m2", Status::AtRisk, None, None, at(1, 6));
    let m3 = milestone_row(
        base + 12,
        "tl-m3",
        Status::OffTrack,
        None,
        Some(date(2, 2)),
        at(1, 7),
    );
    let m4 = milestone_row(
        base + 13,
        "tl-m4",
        Status::Complete,
        None,
        Some(date(6, 6)),
        at(1, 8),
    );
    for milestone in [&m1, &m2, &m3, &m4] {
        milestones_repo
            .create(milestone.clone())
            .await
            .expect("create milestone");
    }
    // g1 links to three milestones, g4 to two; m2 is shared by both goals.
    for (goal, milestone) in [(&g1, &m1), (&g1, &m3), (&g1, &m2), (&g4, &m4), (&g4, &m2)] {
        links
            .link(GoalMilestone::new(goal.id, milestone.id))
            .await
            .expect("link");
    }

    // No bound: every row, in the shared default order — target date
    // ascending NULLS LAST, then created_at, then id.
    let all = dashboard
        .timeline(TimelineFilter::default())
        .await
        .expect("timeline");
    assert_eq!(
        all.goals.iter().map(|row| row.id).collect::<Vec<_>>(),
        vec![g4.id, g1.id, g3.id, g2.id]
    );
    assert_eq!(
        all.milestones.iter().map(|row| row.id).collect::<Vec<_>>(),
        vec![m3.id, m1.id, m4.id, m2.id]
    );
    // The stored pair passes through untouched; the service derives the
    // effective status from it.
    let g1_row = &all.goals[1];
    assert_eq!(g1_row.automatic_status, Status::OnTrack);
    assert_eq!(g1_row.status_override, Some(Status::Complete));

    // Every link of the returned goals, grouped per goal (goal id ascending),
    // each group in the linked milestone's default order — so a goal's ids
    // are stable and a shared milestone appears under both goals.
    assert_eq!(
        all.links,
        vec![
            (g1.id, m3.id),
            (g1.id, m1.id),
            (g1.id, m2.id),
            (g4.id, m4.id),
            (g4.id, m2.id),
        ]
    );

    // An inclusive lower bound: rows on the bound stay, undated rows never
    // match, and a goal still lists links to milestones outside the window.
    let after = dashboard
        .timeline(TimelineFilter {
            target_after: Some(date(5, 5)),
            target_before: None,
        })
        .await
        .expect("timeline");
    assert_eq!(
        after.goals.iter().map(|row| row.id).collect::<Vec<_>>(),
        vec![g1.id, g3.id]
    );
    assert_eq!(
        after
            .milestones
            .iter()
            .map(|row| row.id)
            .collect::<Vec<_>>(),
        vec![m1.id, m4.id]
    );
    // Only the returned goals' links — including the out-of-window ones.
    assert_eq!(
        after.links,
        vec![(g1.id, m3.id), (g1.id, m1.id), (g1.id, m2.id)]
    );

    // An inclusive upper bound: the same rows on the bound, from below.
    let before = dashboard
        .timeline(TimelineFilter {
            target_after: None,
            target_before: Some(date(5, 5)),
        })
        .await
        .expect("timeline");
    assert_eq!(
        before.goals.iter().map(|row| row.id).collect::<Vec<_>>(),
        vec![g4.id, g1.id, g3.id]
    );
    assert_eq!(
        before
            .milestones
            .iter()
            .map(|row| row.id)
            .collect::<Vec<_>>(),
        vec![m3.id, m1.id]
    );

    // An inverted range matches nothing and is not an error.
    let inverted = dashboard
        .timeline(TimelineFilter {
            target_after: Some(date(6, 6)),
            target_before: Some(date(2, 2)),
        })
        .await
        .expect("timeline");
    assert!(inverted.goals.is_empty());
    assert!(inverted.milestones.is_empty());
    assert!(inverted.links.is_empty());

    // The repositories hold their own handles on the pool; drop them first,
    // or a connection to the scratch database stays open and Postgres refuses
    // to drop it.
    drop(dashboard);
    drop(links);
    drop(goals_repo);
    drop(milestones_repo);
    drop(scratch_pool);
    let mut conn = admin_pool.get().expect("admin pool connects");
    conn.batch_execute(format!("DROP DATABASE {db_name}").as_str())
        .expect("could not drop the scratch database");
}

// ---- Roadmap 3.18 (D24): measured goals and dated check-ins ----

/// D24: every goal has a measure; create persists both shapes; an ordinary
/// update never touches the measure columns; `set_measure_settings` is the
/// only writer and moves only its own columns plus `updated_at`.
#[tokio::test]
async fn goal_measure_settings_round_trip() {
    let Some(pool) = pool() else { return };
    let repo = PostgresGoalRepository::new(pool);

    // create persists a numeric measure ...
    let mut numeric = test_goal();
    numeric.title = "Numeric measure goal".into();
    numeric.measure = GoalMeasure::numeric("kg", 10.0, 25.0).unwrap();
    numeric.start_date = date(1, 10);
    numeric.checkin_cadence = CheckinCadence::Weekly;
    numeric.created_at = at(1, 1);
    numeric.updated_at = at(1, 1);
    repo.create(numeric.clone()).await.unwrap();
    assert_eq!(repo.find_by_id(numeric.id).await.unwrap().unwrap(), numeric);

    // ... and a yes/no measure.
    let mut yes_no = test_goal();
    yes_no.title = "Yes/no measure goal".into();
    yes_no.measure = GoalMeasure::YesNo;
    yes_no.created_at = at(1, 1);
    yes_no.updated_at = at(1, 1);
    repo.create(yes_no.clone()).await.unwrap();
    assert_eq!(repo.find_by_id(yes_no.id).await.unwrap().unwrap(), yes_no);

    // An ordinary update neither changes nor clears them (the protected-
    // column rule, same as owner and override): the stale submission is
    // stored minus the measure columns.
    let mut stale = numeric.clone();
    stale.title = "Edited measure goal".into();
    stale.measure = GoalMeasure::YesNo;
    stale.start_date = date(6, 6);
    stale.checkin_cadence = CheckinCadence::Monthly;
    repo.update(stale).await.unwrap();
    let after = repo.find_by_id(numeric.id).await.unwrap().unwrap();
    assert_eq!(after.title, "Edited measure goal");
    assert_eq!(after.measure, numeric.measure);
    assert_eq!(after.start_date, date(1, 10));
    assert_eq!(after.checkin_cadence, CheckinCadence::Weekly);

    // The dedicated writer moves only its own columns and bumps updated_at.
    let measure = GoalMeasure::numeric("reads", 0.0, 100.0).unwrap();
    let set = repo
        .set_measure_settings(
            yes_no.id,
            MeasureSettings {
                measure: measure.clone(),
                start_date: date(2, 1),
                checkin_cadence: CheckinCadence::Termly,
            },
        )
        .await
        .unwrap();
    assert_eq!(set.measure, measure);
    assert_eq!(set.start_date, date(2, 1));
    assert_eq!(set.checkin_cadence, CheckinCadence::Termly);
    assert_eq!(set.title, yes_no.title);
    assert_eq!(set.status, Status::OnTrack);
    assert_eq!(set.created_at, at(1, 1));
    assert!(set.updated_at > at(1, 1));
    assert_eq!(repo.find_by_id(yes_no.id).await.unwrap().unwrap(), set);

    // An unknown goal is a typed NotFound.
    assert!(matches!(
        repo.set_measure_settings(
            GoalId::new(),
            MeasureSettings {
                measure: GoalMeasure::YesNo,
                start_date: date(1, 1),
                checkin_cadence: CheckinCadence::None,
            },
        )
        .await,
        Err(RepositoryError::NotFound)
    ));

    repo.delete(numeric.id).await.unwrap();
    repo.delete(yes_no.id).await.unwrap();
}

/// Every goal has a measure (D24): a missing `measure_kind` is rejected by
/// NOT NULL, and the `goals_measure_shape` CHECK mirrors the domain — a
/// yes/no measure carries no unit or values; a numeric one carries all
/// three, with a non-blank trimmed unit of at most 40 characters and
/// differing start and target.
#[tokio::test]
async fn goals_measure_shape_check_mirrors_the_domain() {
    let Some(pool) = pool() else { return };
    let mut conn = pool.get().expect("pool connection");

    let insert_goal = |conn: &mut diesel::PgConnection,
                       id: Uuid,
                       kind: Option<&str>,
                       unit: Option<&str>,
                       start: Option<f64>,
                       target: Option<f64>|
     -> Result<(), diesel::result::Error> {
        let text = |value: Option<&str>| match value {
            Some(v) => format!("'{v}'"),
            None => "NULL".to_owned(),
        };
        let number = |value: Option<f64>| match value {
            Some(v) => v.to_string(),
            None => "NULL".to_owned(),
        };
        diesel::sql_query(format!(
            "INSERT INTO goals (id, title, status, status_source, created_at, updated_at, \
             start_date, measure_kind, measure_unit, measure_start_value, measure_target_value) \
             VALUES ('{id}', 'Measure shape goal', 'on_track', 'computed', \
             '2026-01-01T00:00:00Z', '2026-01-01T00:00:00Z', '2026-01-10', \
             {}, {}, {}, {})",
            text(kind),
            text(unit),
            number(start),
            number(target),
        ))
        .execute(conn)
        .map(|_| ())
    };
    let assert_check_violation = |result: Result<(), diesel::result::Error>, case: &str| {
        assert!(
            matches!(
                result,
                Err(diesel::result::Error::DatabaseError(
                    DatabaseErrorKind::CheckViolation,
                    _
                ))
            ),
            "{case} should be rejected by the measure shape CHECK"
        );
    };

    // A goal without a measure kind is rejected outright: every goal has
    // one (D24).
    let missing_kind = insert_goal(&mut conn, Uuid::new_v4(), None, None, None, None);
    assert!(
        matches!(
            missing_kind,
            Err(diesel::result::Error::DatabaseError(
                DatabaseErrorKind::NotNullViolation,
                _
            ))
        ),
        "a missing measure_kind should be rejected by NOT NULL"
    );

    // The accepted shapes: yes/no and numeric (a padded unit counts
    // trimmed).
    for (kind, unit, start, target) in [
        ("yes_no", None, None, None),
        ("numeric", Some(" kg "), Some(10.0), Some(25.0)),
    ] {
        let id = Uuid::new_v4();
        insert_goal(&mut conn, id, Some(kind), unit, start, target)
            .unwrap_or_else(|e| panic!("valid {kind:?} shape rejected: {e}"));
        diesel::sql_query(format!("DELETE FROM goals WHERE id = '{id}'"))
            .execute(&mut conn)
            .unwrap();
    }

    // A numeric measure missing any of its three parts ...
    assert_check_violation(
        insert_goal(
            &mut conn,
            Uuid::new_v4(),
            Some("numeric"),
            None,
            Some(1.0),
            Some(2.0),
        ),
        "numeric without a unit",
    );
    assert_check_violation(
        insert_goal(
            &mut conn,
            Uuid::new_v4(),
            Some("numeric"),
            Some("kg"),
            None,
            Some(2.0),
        ),
        "numeric without a start value",
    );
    assert_check_violation(
        insert_goal(
            &mut conn,
            Uuid::new_v4(),
            Some("numeric"),
            Some("kg"),
            Some(1.0),
            None,
        ),
        "numeric without a target value",
    );
    // ... with a unit that is blank or too long after trimming ...
    assert_check_violation(
        insert_goal(
            &mut conn,
            Uuid::new_v4(),
            Some("numeric"),
            Some("   "),
            Some(1.0),
            Some(2.0),
        ),
        "blank unit",
    );
    assert_check_violation(
        insert_goal(
            &mut conn,
            Uuid::new_v4(),
            Some("numeric"),
            Some(&"u".repeat(41)),
            Some(1.0),
            Some(2.0),
        ),
        "41-character unit",
    );
    // ... or with start and target equal (a goal that needs no change is not
    // a goal).
    assert_check_violation(
        insert_goal(
            &mut conn,
            Uuid::new_v4(),
            Some("numeric"),
            Some("kg"),
            Some(5.0),
            Some(5.0),
        ),
        "equal start and target",
    );
    // A yes/no measure carrying numeric parts is rejected too.
    assert_check_violation(
        insert_goal(
            &mut conn,
            Uuid::new_v4(),
            Some("yes_no"),
            None,
            Some(1.0),
            None,
        ),
        "yes/no with a start value",
    );
    assert_check_violation(
        insert_goal(
            &mut conn,
            Uuid::new_v4(),
            Some("yes_no"),
            Some("kg"),
            None,
            None,
        ),
        "yes/no with a unit",
    );
}

/// The note CHECK mirrors `normalize_checkin_note` (D24): blank after
/// trimming (whitespace of any kind, at any position) is rejected, the
/// trimmed length is capped at 1000, and interior newlines survive.
#[tokio::test]
async fn goal_checkin_note_check_bounds_whitespace_and_length() {
    let Some(pool) = pool() else { return };
    let mut conn = pool.get().expect("pool connection");

    let goal_id = Uuid::new_v4();
    diesel::sql_query(format!(
        "INSERT INTO goals (id, title, status, status_source, created_at, updated_at, start_date, \
         measure_kind) \
         VALUES ('{goal_id}', 'Checkin note goal', 'on_track', 'computed', \
         '2026-01-01T00:00:00Z', '2026-01-01T00:00:00Z', '2026-01-10', 'yes_no')"
    ))
    .execute(&mut conn)
    .unwrap();

    let insert_note =
        |conn: &mut diesel::PgConnection, note: &str| -> Result<(), diesel::result::Error> {
            diesel::sql_query(format!(
                "INSERT INTO goal_checkins \
             (id, goal_id, value, measured_on, note, created_at, updated_at) \
             VALUES ('{}', '{goal_id}', 1, '2026-01-10', '{note}', \
             '2026-01-10T00:00:00Z', '2026-01-10T00:00:00Z')",
                Uuid::new_v4()
            ))
            .execute(conn)
            .map(|_| ())
        };

    // Blank after trimming — spaces, tabs and newlines alike.
    for blank in [" ", "\t", "\n", " \n\t "] {
        assert!(
            matches!(
                insert_note(&mut conn, blank),
                Err(diesel::result::Error::DatabaseError(
                    DatabaseErrorKind::CheckViolation,
                    _
                ))
            ),
            "note {blank:?} should be rejected"
        );
    }
    // One character over the trimmed limit.
    assert!(
        matches!(
            insert_note(&mut conn, &"a".repeat(1001)),
            Err(diesel::result::Error::DatabaseError(
                DatabaseErrorKind::CheckViolation,
                _
            ))
        ),
        "a 1001-character note should be rejected"
    );
    // Exactly 1000 with surrounding whitespace the check trims away, and
    // interior newlines, are both accepted.
    insert_note(&mut conn, &format!(" \n{} \n", "a".repeat(1000)))
        .expect("a trimmed 1000-character note satisfies the CHECK");
    insert_note(&mut conn, "line one\nline two").expect("interior newlines are kept");

    diesel::sql_query(format!("DELETE FROM goals WHERE id = '{goal_id}'"))
        .execute(&mut conn)
        .unwrap();
}

/// A check-in round-trips through storage; the update writes only on real
/// change; deleting the entrant leaves it unattributed; deleting the goal
/// cascades it (D24).
#[tokio::test]
async fn goal_checkin_repository_round_trip() {
    let Some(pool) = pool() else { return };
    let goals_repo = PostgresGoalRepository::new(pool.clone());
    let repo = PostgresGoalCheckinRepository::new(pool.clone());
    let users = PostgresUserRepository::new(pool.clone());

    let mut goal = test_goal();
    goal.created_at = at(1, 1);
    goal.updated_at = at(1, 1);
    goals_repo.create(goal.clone()).await.unwrap();

    let now = now();
    let user = User {
        id: UserId::new(),
        email: format!("entrant-{}@example.com", Uuid::new_v4()),
        password_hash: None,
        display_name: "Checkin test user".into(),
        role: Role::Staff,
        deactivated_at: None,
        role_managed_by_sso: false,
        sso_role_exempt: false,
        created_at: now,
        updated_at: now,
    };
    users.create(user.clone()).await.unwrap();

    let checkin = GoalCheckin::new(
        goal.id,
        12.5,
        date(2, 1),
        Some("half term".into()),
        Some(user.id),
        now,
        now,
    )
    .unwrap();
    let created = repo.create(checkin.clone()).await.unwrap();
    assert_eq!(created, checkin);
    assert_eq!(repo.find_by_id(checkin.id).await.unwrap().unwrap(), checkin);

    // Re-submitting the stored value, date and note writes nothing and
    // leaves updated_at alone (the set_body precedent).
    let same = repo
        .update(checkin.id, 12.5, date(2, 1), Some("half term".into()))
        .await
        .unwrap();
    assert_eq!(same, checkin);

    // A real change replaces all three and bumps only updated_at.
    let edited = repo
        .update(checkin.id, 14.0, date(2, 8), None)
        .await
        .unwrap();
    assert_eq!(edited.value, 14.0);
    assert_eq!(edited.measured_on, date(2, 8));
    assert_eq!(edited.note, None);
    assert_eq!(edited.entered_by, Some(user.id));
    assert_eq!(edited.created_at, now);
    assert!(edited.updated_at > now);
    assert_eq!(repo.find_by_id(checkin.id).await.unwrap().unwrap(), edited);

    // Deleting the entrant leaves the measurement in place, unattributed
    // (ON DELETE SET NULL, like D17).
    {
        let mut conn = pool.get().expect("pool connection");
        diesel::sql_query(format!("DELETE FROM users WHERE id = '{}'", user.id.0))
            .execute(&mut conn)
            .unwrap();
    }
    assert_eq!(
        repo.find_by_id(checkin.id)
            .await
            .unwrap()
            .unwrap()
            .entered_by,
        None
    );

    // Unknown ids are a typed NotFound for update and delete; find answers
    // None; delete is hard.
    assert!(matches!(
        repo.update(GoalCheckinId::new(), 1.0, date(1, 1), None)
            .await,
        Err(RepositoryError::NotFound)
    ));
    assert!(matches!(
        repo.delete(GoalCheckinId::new()).await,
        Err(RepositoryError::NotFound)
    ));
    repo.delete(checkin.id).await.unwrap();
    assert_eq!(repo.find_by_id(checkin.id).await.unwrap(), None);

    // Deleting the goal cascades its check-ins: the goal's history is its
    // check-ins (D24).
    let doomed = GoalCheckin::new(goal.id, 1.0, date(3, 1), None, None, now, now).unwrap();
    repo.create(doomed.clone()).await.unwrap();
    goals_repo.delete(goal.id).await.unwrap();
    assert_eq!(repo.find_by_id(doomed.id).await.unwrap(), None);
}

/// The page walks identical measured_on and created_at values safely: the id
/// tie-break makes the stored order total, so every row appears exactly once
/// with the total intact on every page and an empty page past the end (D16).
#[tokio::test]
async fn checkin_paging_walks_identical_dates_exactly_once() {
    let Some(pool) = pool() else { return };
    let goals_repo = PostgresGoalRepository::new(pool.clone());
    let repo = PostgresGoalCheckinRepository::new(pool.clone());

    let mut goal = test_goal();
    goal.created_at = at(1, 1);
    goal.updated_at = at(1, 1);
    goals_repo.create(goal.clone()).await.unwrap();

    // Five check-ins sharing measured_on AND created_at: only ids differ.
    let ts = at(1, 2);
    let mut ids = Vec::new();
    for value in 1..=5u32 {
        let checkin =
            GoalCheckin::new(goal.id, value as f64, date(2, 1), None, None, ts, ts).unwrap();
        ids.push(checkin.id);
        repo.create(checkin).await.unwrap();
    }

    let mut collected = Vec::new();
    let mut offset = 0;
    loop {
        let page = repo
            .list_page_for_goal(goal.id, &PageRequest::new(Some(2), Some(offset)).unwrap())
            .await
            .unwrap();
        assert_eq!(page.total, 5, "the total ignores paging (D16)");
        if page.items.is_empty() {
            break;
        }
        assert!(page.items.len() <= 2);
        collected.extend(page.items.into_iter().map(|checkin| checkin.id));
        offset += 2;
    }
    // Exactly once each, in the stored order (measured_on, created_at, id —
    // here: id descending).
    ids.sort_by_key(|id| std::cmp::Reverse(id.0));
    assert_eq!(collected, ids);

    goals_repo.delete(goal.id).await.unwrap();
}

/// `latest_for_goals` answers the newest check-in per goal in one call:
/// measured_on, then created_at, then id; goals without check-ins are simply
/// absent; an empty input answers empty.
#[tokio::test]
async fn latest_checkin_per_goal_in_one_call() {
    let Some(pool) = pool() else { return };
    let goals_repo = PostgresGoalRepository::new(pool.clone());
    let repo = PostgresGoalCheckinRepository::new(pool.clone());

    let make_goal = || {
        let mut goal = test_goal();
        goal.created_at = at(1, 1);
        goal.updated_at = at(1, 1);
        goal
    };
    let goal_a = make_goal();
    let goal_b = make_goal();
    let goal_c = make_goal();
    for goal in [&goal_a, &goal_b, &goal_c] {
        goals_repo.create(goal.clone()).await.unwrap();
    }

    // Goal A: an older, then two newer — the latest wins by created_at.
    let older =
        GoalCheckin::new(goal_a.id, 1.0, date(1, 5), None, None, at(1, 1), at(1, 1)).unwrap();
    let earlier_tie =
        GoalCheckin::new(goal_a.id, 2.0, date(1, 9), None, None, at(1, 1), at(1, 1)).unwrap();
    let winner =
        GoalCheckin::new(goal_a.id, 3.0, date(1, 9), None, None, at(1, 2), at(1, 2)).unwrap();
    // Goal B: a single check-in. Goal C: none.
    let lone =
        GoalCheckin::new(goal_b.id, 4.0, date(1, 7), None, None, at(1, 1), at(1, 1)).unwrap();
    for checkin in [&older, &earlier_tie, &winner, &lone] {
        repo.create(checkin.clone()).await.unwrap();
    }

    let latest = repo
        .latest_for_goals(&[goal_a.id, goal_b.id, goal_c.id, GoalId::new()])
        .await
        .unwrap();
    assert_eq!(latest.get(&goal_a.id).map(|c| c.id), Some(winner.id));
    assert_eq!(latest.get(&goal_b.id).map(|c| c.id), Some(lone.id));
    assert!(!latest.contains_key(&goal_c.id));
    assert_eq!(latest.len(), 2);

    // An empty input answers empty without touching the database.
    assert!(repo.latest_for_goals(&[]).await.unwrap().is_empty());

    for goal in [&goal_a, &goal_b, &goal_c] {
        goals_repo.delete(goal.id).await.unwrap();
    }
}

/// Roadmap 3.18 (D24): the single automatic-status writer is the only place
/// `completed_at` moves — stamped the passed instant when the stored status
/// enters Complete, cleared when it leaves, untouched otherwise.
#[tokio::test]
async fn milestone_set_automatic_status_tracks_completed_at() {
    let Some(pool) = pool() else { return };
    let repo = PostgresMilestoneRepository::new(pool.clone());
    let mut milestone = test_milestone();
    milestone.created_at = at(1, 1);
    milestone.updated_at = at(1, 1);
    repo.create(milestone.clone()).await.unwrap();

    let completed_at = || -> Option<DateTime<Utc>> {
        let mut conn = pool.get().expect("pool connection");
        milestones::table
            .find(milestone.id.0)
            .select(milestones::completed_at)
            .first(&mut *conn)
            .expect("milestone to exist")
    };

    // A non-Complete status never stamps.
    repo.set_automatic_status(milestone.id, Status::OnTrack, at(2, 1))
        .await
        .unwrap();
    assert_eq!(completed_at(), None);

    // Entering Complete stamps the passed instant in the same statement.
    repo.set_automatic_status(milestone.id, Status::Complete, at(2, 2))
        .await
        .unwrap();
    assert_eq!(completed_at(), Some(at(2, 2)));

    // Repeating Complete is a no-op: the original stamp survives.
    repo.set_automatic_status(milestone.id, Status::Complete, at(2, 3))
        .await
        .unwrap();
    assert_eq!(completed_at(), Some(at(2, 2)));

    // Leaving Complete clears the stamp.
    repo.set_automatic_status(milestone.id, Status::AtRisk, at(2, 4))
        .await
        .unwrap();
    assert_eq!(completed_at(), None);

    // Other transitions keep it clear, and none of this bumps updated_at.
    repo.set_automatic_status(milestone.id, Status::OffTrack, at(2, 5))
        .await
        .unwrap();
    assert_eq!(completed_at(), None);
    {
        let mut conn = pool.get().expect("pool connection");
        let updated_at: DateTime<Utc> = milestones::table
            .find(milestone.id.0)
            .select(milestones::updated_at)
            .first(&mut *conn)
            .expect("milestone to exist");
        assert_eq!(updated_at, at(1, 1));
    }

    let unknown = MilestoneId::new();
    assert!(matches!(
        repo.set_automatic_status(unknown, Status::Complete, at(2, 6))
            .await,
        Err(RepositoryError::NotFound)
    ));

    repo.delete(milestone.id).await.unwrap();
}

/// Roadmap 3.18 (D24): the reminder flag lives on the link row. The
/// single-column writer changes nothing else; an unlinked pair is NotFound;
/// relinking preserves the flag, unlinking drops it; both paged reads carry
/// it beside the entity.
#[tokio::test]
async fn goal_milestone_checkin_prompt_lives_on_the_link_row() {
    let Some(pool) = pool() else { return };
    let links = PostgresGoalMilestoneRepository::new(pool.clone());
    let goals = PostgresGoalRepository::new(pool.clone());
    let milestones = PostgresMilestoneRepository::new(pool.clone());

    let mut goal = test_goal();
    goal.created_at = at(1, 1);
    goal.updated_at = at(1, 1);
    let mut milestone = test_milestone();
    milestone.created_at = at(1, 1);
    milestone.updated_at = at(1, 1);
    goals.create(goal.clone()).await.unwrap();
    milestones.create(milestone.clone()).await.unwrap();

    // A fresh link starts with the prompt off.
    links
        .link(GoalMilestone::new(goal.id, milestone.id))
        .await
        .unwrap();
    assert_eq!(
        links
            .find_prompts_checkin(goal.id, milestone.id)
            .await
            .unwrap(),
        Some(false)
    );

    // Flipping it touches no other column: both entities keep their
    // stored updated_at.
    links
        .set_prompts_checkin(goal.id, milestone.id, true)
        .await
        .unwrap();
    assert_eq!(
        links
            .find_prompts_checkin(goal.id, milestone.id)
            .await
            .unwrap(),
        Some(true)
    );
    {
        let mut conn = pool.get().expect("pool connection");
        let goal_updated_at: DateTime<Utc> = goals::table
            .find(goal.id.0)
            .select(goals::updated_at)
            .first(&mut *conn)
            .expect("goal to exist");
        let milestone_updated_at: DateTime<Utc> = milestones::table
            .find(milestone.id.0)
            .select(milestones::updated_at)
            .first(&mut *conn)
            .expect("milestone to exist");
        assert_eq!(goal_updated_at, at(1, 1));
        assert_eq!(milestone_updated_at, at(1, 1));
    }

    // Both paged reads carry the flag beside the entity.
    let page = links
        .milestones_for_goal_page(goal.id, &PageRequest::new(None, None).unwrap())
        .await
        .unwrap();
    assert_eq!(page.items.len(), 1);
    assert_eq!(page.items[0].milestone.id, milestone.id);
    assert!(page.items[0].prompts_checkin);
    let back = links
        .goals_for_milestone_page(milestone.id, &PageRequest::new(None, None).unwrap())
        .await
        .unwrap();
    assert_eq!(back.items.len(), 1);
    assert_eq!(back.items[0].goal.id, goal.id);
    assert!(back.items[0].prompts_checkin);

    // Relinking an existing pair leaves the flag alone.
    assert!(
        !links
            .link(GoalMilestone::new(goal.id, milestone.id))
            .await
            .unwrap()
    );
    assert_eq!(
        links
            .find_prompts_checkin(goal.id, milestone.id)
            .await
            .unwrap(),
        Some(true)
    );

    // Unlinking drops it; a fresh link starts false again.
    links.unlink(goal.id, milestone.id).await.unwrap();
    assert_eq!(
        links
            .find_prompts_checkin(goal.id, milestone.id)
            .await
            .unwrap(),
        None
    );
    assert!(matches!(
        links.set_prompts_checkin(goal.id, milestone.id, true).await,
        Err(RepositoryError::NotFound)
    ));
    links
        .link(GoalMilestone::new(goal.id, milestone.id))
        .await
        .unwrap();
    assert_eq!(
        links
            .find_prompts_checkin(goal.id, milestone.id)
            .await
            .unwrap(),
        Some(false)
    );

    links.unlink(goal.id, milestone.id).await.unwrap();
    goals.delete(goal.id).await.unwrap();
    milestones.delete(milestone.id).await.unwrap();
}

// ---------------------------------------------------------------------------
// Roadmap 3.19 (D24): goal close-out.
// ---------------------------------------------------------------------------

/// A closure with a numeric measure frozen at `closed_at`, deterministic id.
fn closure_frozen(goal_id: GoalId, id: u128, closed_at: DateTime<Utc>) -> GoalClosure {
    GoalClosure {
        id: GoalClosureId(Uuid::from_u128(id)),
        goal_id,
        outcome: GoalOutcome::NotAchieved,
        note: Some("recounted at term end".to_owned()),
        closed_by: None,
        closed_at,
        final_value: Some(812.5),
        measure: GoalMeasure::numeric("books", 0.0, 1000.0).unwrap(),
        start_date: date(1, 1),
        target_date: Some(date(6, 30)),
        delivery: DeliverySnapshot::new(3, 2, 10, 7).unwrap(),
        reopen: None,
    }
}

async fn create_test_user(pool: &PgPool, name: &str) -> UserId {
    let users = PostgresUserRepository::new(pool.clone());
    let user = User {
        id: UserId::new(),
        email: format!("{name}-{}@example.com", Uuid::new_v4()),
        password_hash: Some("not-a-real-hash".into()),
        display_name: name.into(),
        role: Role::Staff,
        deactivated_at: None,
        role_managed_by_sso: false,
        sso_role_exempt: false,
        created_at: now(),
        updated_at: now(),
    };
    let id = user.id;
    users.create(user).await.expect("create user");
    id
}

fn delete_test_user(pool: &PgPool, id: UserId) {
    let mut conn = pool.get().expect("pool connection");
    diesel::delete(infrastructure::schema::users::table.find(id.0))
        .execute(&mut *conn)
        .expect("delete user");
}

#[tokio::test]
async fn goal_closure_round_trips_its_frozen_fields_and_reopen_stamp() {
    let Some(pool) = pool() else { return };
    let goals = PostgresGoalRepository::new(pool.clone());
    let closures = PostgresGoalClosureRepository::new(pool.clone());

    let goal = test_goal();
    goals.create(goal.clone()).await.unwrap();
    let closer = create_test_user(&pool, "closer").await;
    let reopener = create_test_user(&pool, "reopener").await;

    // Numeric closure: every frozen field round-trips, final value included.
    let closure = GoalClosure {
        closed_by: Some(closer),
        ..closure_frozen(goal.id, 101, at(2, 1))
    };
    let created = closures.create(closure.clone()).await.unwrap();
    assert_eq!(created, closure);
    let listed = closures.list_for_goal(goal.id).await.unwrap();
    assert_eq!(listed, vec![closure.clone()]);

    // Yes/no closure: no final value to freeze.
    let other = test_goal();
    goals.create(other.clone()).await.unwrap();
    let yes_no = GoalClosure {
        id: GoalClosureId(Uuid::from_u128(102)),
        goal_id: other.id,
        outcome: GoalOutcome::Achieved,
        note: None,
        closed_by: None,
        closed_at: at(2, 1),
        final_value: None,
        measure: GoalMeasure::YesNo,
        start_date: date(1, 1),
        target_date: None,
        delivery: DeliverySnapshot::new(0, 0, 0, 0).unwrap(),
        reopen: None,
    };
    closures.create(yes_no.clone()).await.unwrap();
    assert_eq!(
        closures.list_for_goal(other.id).await.unwrap(),
        vec![yes_no]
    );

    // The reopen stamps only the reopen fields; everything frozen stays.
    let reopened = closures
        .mark_reopened(goal.id, at(3, 1), Some(reopener), "data error".to_owned())
        .await
        .unwrap();
    assert_eq!(reopened.closed_at, closure.closed_at);
    assert_eq!(reopened.note, closure.note);
    assert_eq!(reopened.final_value, closure.final_value);
    assert_eq!(reopened.measure, closure.measure);
    assert_eq!(reopened.delivery, closure.delivery);
    let reopen = reopened.reopen.clone().expect("reopen is stamped");
    assert_eq!(reopen.reopened_at, at(3, 1));
    assert_eq!(reopen.reopened_by, Some(reopener));
    assert_eq!(reopen.reason, "data error");

    for g in [goal.id, other.id] {
        goals.delete(g).await.unwrap();
    }
    delete_test_user(&pool, closer);
    delete_test_user(&pool, reopener);
}

#[tokio::test]
async fn a_second_current_closure_is_already_closed_until_reopened() {
    let Some(pool) = pool() else { return };
    let goals = PostgresGoalRepository::new(pool.clone());
    let closures = PostgresGoalClosureRepository::new(pool.clone());
    let goal = test_goal();
    goals.create(goal.clone()).await.unwrap();

    closures
        .create(closure_frozen(goal.id, 201, at(1, 1)))
        .await
        .unwrap();
    assert!(matches!(
        closures
            .create(closure_frozen(goal.id, 202, at(2, 1)))
            .await,
        Err(GoalClosureCreateError::AlreadyClosed)
    ));

    // Reopening frees the slot; history then holds both, newest first.
    closures
        .mark_reopened(goal.id, at(2, 2), None, "why".to_owned())
        .await
        .unwrap();
    closures
        .create(closure_frozen(goal.id, 202, at(2, 1)))
        .await
        .unwrap();
    let history = closures.list_for_goal(goal.id).await.unwrap();
    assert_eq!(history.len(), 2);
    assert_eq!(history[0].id.0.as_u128(), 202);
    assert_eq!(history[1].id.0.as_u128(), 201);

    goals.delete(goal.id).await.unwrap();
}

#[tokio::test]
async fn mark_reopened_needs_a_current_closure() {
    let Some(pool) = pool() else { return };
    let goals = PostgresGoalRepository::new(pool.clone());
    let closures = PostgresGoalClosureRepository::new(pool.clone());
    let goal = test_goal();
    goals.create(goal.clone()).await.unwrap();

    // Never closed.
    assert!(matches!(
        closures
            .mark_reopened(goal.id, at(1, 1), None, "why".to_owned())
            .await,
        Err(GoalReopenError::NotClosed)
    ));

    // Closed, reopened once — a second reopen has no current row to stamp.
    closures
        .create(closure_frozen(goal.id, 301, at(1, 1)))
        .await
        .unwrap();
    closures
        .mark_reopened(goal.id, at(2, 1), None, "why".to_owned())
        .await
        .unwrap();
    assert!(matches!(
        closures
            .mark_reopened(goal.id, at(3, 1), None, "why".to_owned())
            .await,
        Err(GoalReopenError::NotClosed)
    ));

    goals.delete(goal.id).await.unwrap();
}

#[tokio::test]
async fn goal_closures_checks_mirror_the_domain() {
    let Some(pool) = pool() else { return };
    let mut conn = pool.get().expect("pool connection");

    // A plain goal row for the foreign key (raw SQL, as in the other CHECK
    // tests; its own measure columns keep the goals CHECK satisfied).
    let goal_id = Uuid::new_v4();
    diesel::sql_query(format!(
        "INSERT INTO goals (id, title, status, status_source, created_at, updated_at, \
         start_date, measure_kind) \
         VALUES ('{goal_id}', 'Closure CHECK goal', 'on_track', 'computed', \
         '2026-01-01T00:00:00Z', '2026-01-01T00:00:00Z', '2026-01-01', 'yes_no')"
    ))
    .execute(&mut *conn)
    .unwrap();

    let insert_closure = |conn: &mut diesel::PgConnection,
                          id: Uuid,
                          note: Option<&str>,
                          kind: &str,
                          unit: Option<&str>,
                          start: Option<f64>,
                          target: Option<f64>,
                          ms_total: i64,
                          ms_done: i64,
                          reopened_at: Option<&str>,
                          reopen_reason: Option<&str>|
     -> Result<(), diesel::result::Error> {
        let text = |value: Option<&str>| match value {
            Some(v) => format!("'{v}'"),
            None => "NULL".to_owned(),
        };
        let number = |value: Option<f64>| match value {
            Some(v) => v.to_string(),
            None => "NULL".to_owned(),
        };
        diesel::sql_query(format!(
            "INSERT INTO goal_closures (id, goal_id, outcome, note, closed_at, measure_kind, \
             measure_unit, measure_start_value, measure_target_value, start_date, \
             milestones_total, milestones_done, tasks_total, tasks_done, reopened_at, \
             reopen_reason) \
             VALUES ('{id}', '{goal_id}', 'achieved', {}, '2026-01-01T00:00:00Z', '{}', \
             {}, {}, {}, '2026-01-01', {ms_total}, {ms_done}, 0, 0, {}, {})",
            text(note),
            kind,
            text(unit),
            number(start),
            number(target),
            text(reopened_at),
            text(reopen_reason),
        ))
        .execute(conn)
        .map(|_| ())
    };
    let assert_check_violation = |result: Result<(), diesel::result::Error>, case: &str| {
        assert!(
            matches!(
                result,
                Err(diesel::result::Error::DatabaseError(
                    DatabaseErrorKind::CheckViolation,
                    _
                ))
            ),
            "{case} should be rejected by a goal_closures CHECK"
        );
    };

    assert_check_violation(
        insert_closure(
            &mut conn,
            Uuid::new_v4(),
            Some(&"a".repeat(2001)),
            "yes_no",
            None,
            None,
            None,
            0,
            0,
            None,
            None,
        ),
        "a 2001-character note",
    );
    assert_check_violation(
        insert_closure(
            &mut conn,
            Uuid::new_v4(),
            Some("   "),
            "yes_no",
            None,
            None,
            None,
            0,
            0,
            None,
            None,
        ),
        "a blank-after-trim note",
    );
    assert_check_violation(
        insert_closure(
            &mut conn,
            Uuid::new_v4(),
            None,
            "numeric",
            Some("books"),
            Some(5.0),
            Some(5.0),
            0,
            0,
            None,
            None,
        ),
        "a numeric snapshot with start equal to target",
    );
    assert_check_violation(
        insert_closure(
            &mut conn,
            Uuid::new_v4(),
            None,
            "yes_no",
            Some("books"),
            None,
            None,
            0,
            0,
            None,
            None,
        ),
        "a yes_no snapshot carrying values",
    );
    assert_check_violation(
        insert_closure(
            &mut conn,
            Uuid::new_v4(),
            None,
            "yes_no",
            None,
            None,
            None,
            2,
            3,
            None,
            None,
        ),
        "milestones done above total",
    );
    assert_check_violation(
        insert_closure(
            &mut conn,
            Uuid::new_v4(),
            None,
            "yes_no",
            None,
            None,
            None,
            0,
            0,
            None,
            Some("why"),
        ),
        "a reason without a reopened_at",
    );
    assert_check_violation(
        insert_closure(
            &mut conn,
            Uuid::new_v4(),
            None,
            "yes_no",
            None,
            None,
            None,
            0,
            0,
            Some("2026-02-01T00:00:00Z"),
            None,
        ),
        "a reopened_at without a reason",
    );

    // Accepted: the note at exactly the limit, padded whitespace trimmed.
    let ok = Uuid::new_v4();
    insert_closure(
        &mut conn,
        ok,
        Some(&format!(" {} ", "a".repeat(2000))),
        "yes_no",
        None,
        None,
        None,
        3,
        2,
        None,
        None,
    )
    .expect("a padded 2000-character note must be accepted");
    diesel::sql_query(format!("DELETE FROM goal_closures WHERE id = '{ok}'"))
        .execute(&mut *conn)
        .unwrap();
    diesel::sql_query(format!("DELETE FROM goals WHERE id = '{goal_id}'"))
        .execute(&mut *conn)
        .unwrap();
}

#[tokio::test]
async fn deleting_the_goal_cascades_closures_and_deleting_a_user_unattributes_them() {
    let Some(pool) = pool() else { return };
    let goals = PostgresGoalRepository::new(pool.clone());
    let closures = PostgresGoalClosureRepository::new(pool.clone());

    let user = create_test_user(&pool, "both-roles").await;

    // Cascades: deleting the goal via SQL takes its closures with it.
    let goal = test_goal();
    goals.create(goal.clone()).await.unwrap();
    closures
        .create(closure_frozen(goal.id, 401, at(1, 1)))
        .await
        .unwrap();
    {
        let mut conn = pool.get().expect("pool connection");
        diesel::sql_query(format!("DELETE FROM goals WHERE id = '{}'", goal.id.0))
            .execute(&mut *conn)
            .unwrap();
        // Counted per goal: other tests run in parallel on the same table.
        let left: i64 = goal_closures::table
            .filter(goal_closures::goal_id.eq(goal.id.0))
            .count()
            .get_result(&mut *conn)
            .expect("count");
        assert_eq!(left, 0);
    }

    // SET NULL: deleting the user leaves the closure, unattributed.
    let goal = test_goal();
    goals.create(goal.clone()).await.unwrap();
    let closure = GoalClosure {
        closed_by: Some(user),
        ..closure_frozen(goal.id, 403, at(1, 1))
    };
    closures.create(closure).await.unwrap();
    closures
        .mark_reopened(goal.id, at(2, 1), Some(user), "why".to_owned())
        .await
        .unwrap();
    delete_test_user(&pool, user);
    let stored = closures
        .list_for_goal(goal.id)
        .await
        .unwrap()
        .into_iter()
        .next()
        .expect("closure survives");
    assert_eq!(stored.closed_by, None);
    assert_eq!(stored.reopen.expect("reopen survives").reopened_by, None);

    goals.delete(goal.id).await.unwrap();
}

#[tokio::test]
async fn the_batch_reads_report_current_closures_in_one_call() {
    let Some(pool) = pool() else { return };
    let goals = PostgresGoalRepository::new(pool.clone());
    let closures = PostgresGoalClosureRepository::new(pool.clone());

    let closed = test_goal();
    let reopened = test_goal();
    let never = test_goal();
    for goal in [&closed, &reopened, &never] {
        goals.create(goal.clone()).await.unwrap();
    }
    closures
        .create(closure_frozen(closed.id, 501, at(1, 1)))
        .await
        .unwrap();
    closures
        .create(closure_frozen(reopened.id, 502, at(1, 1)))
        .await
        .unwrap();
    closures
        .mark_reopened(reopened.id, at(2, 1), None, "why".to_owned())
        .await
        .unwrap();

    let current = closures
        .current_for_goals(&[closed.id, reopened.id, never.id, GoalId::new()])
        .await
        .unwrap();
    assert_eq!(
        current.keys().copied().collect::<HashSet<_>>(),
        HashSet::from([closed.id])
    );
    assert_eq!(
        closures
            .closed_goal_ids(&[closed.id, reopened.id, never.id, GoalId::new()])
            .await
            .unwrap(),
        HashSet::from([closed.id])
    );
    assert!(closures.is_closed(closed.id).await.unwrap());
    assert!(!closures.is_closed(reopened.id).await.unwrap());

    // Empty inputs answer empty.
    assert!(closures.current_for_goals(&[]).await.unwrap().is_empty());
    assert!(closures.closed_goal_ids(&[]).await.unwrap().is_empty());

    for goal in [closed.id, reopened.id, never.id] {
        goals.delete(goal).await.unwrap();
    }
}

#[tokio::test]
async fn the_closure_history_is_newest_first_with_an_id_tie_break() {
    let Some(pool) = pool() else { return };
    let goals = PostgresGoalRepository::new(pool.clone());
    let closures = PostgresGoalClosureRepository::new(pool.clone());

    let goal = test_goal();
    goals.create(goal.clone()).await.unwrap();
    closures
        .create(closure_frozen(goal.id, 601, at(1, 1)))
        .await
        .unwrap();
    closures
        .mark_reopened(goal.id, at(2, 1), None, "why".to_owned())
        .await
        .unwrap();
    // Two closures sharing closed_at tie-break on id DESC.
    closures
        .create(closure_frozen(goal.id, 607, at(3, 1)))
        .await
        .unwrap();
    closures
        .mark_reopened(goal.id, at(4, 1), None, "why".to_owned())
        .await
        .unwrap();
    closures
        .create(closure_frozen(goal.id, 609, at(3, 1)))
        .await
        .unwrap();

    let history = closures.list_for_goal(goal.id).await.unwrap();
    let order: Vec<u128> = history.iter().map(|c| c.id.0.as_u128()).collect();
    assert_eq!(order, vec![609, 607, 601]);

    // An unknown goal has no history, and that is not an error.
    assert!(
        closures
            .list_for_goal(GoalId::new())
            .await
            .unwrap()
            .is_empty()
    );

    goals.delete(goal.id).await.unwrap();
}
