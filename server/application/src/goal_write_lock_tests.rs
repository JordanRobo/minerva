//! One table-driven pin for the closed-goal lock (roadmap 3.19 step 2,
//! D24): EVERY goal write surface answers `GoalClosed` for a closed goal —
//! before any other validation or idempotent no-op — writes nothing, takes
//! no snapshot and triggers no recompute. Reads are never in this table.
//!
//! Several rows carry a deliberately invalid secondary input (an unknown
//! milestone, a future date, a start after the target) so the row also pins
//! that the lock wins over that surface's own rules.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use chrono::{DateTime, NaiveDate, Utc};
use domain::{
    CheckinCadence, Goal, GoalCheckinId, GoalClosure, GoalId, GoalMeasure, GoalOutcome, Milestone,
    MilestoneId, Role, Status, User, UserId,
};

use crate::assignment::{AssignmentError, AssignmentService};
use crate::auth::fakes::InMemoryUserRepository;
use crate::goal_checkins::{GoalCheckinError, GoalCheckinService};
use crate::goal_lock::GoalLock;
use crate::goal_measure::{GoalMeasureError, GoalMeasureService};
use crate::goal_milestone_links::{GoalMilestoneLinkError, GoalMilestoneLinkService};
use crate::goal_service::{GoalService, GoalWriteError};
use crate::pagination::{Page, PageRequest};
use crate::ports::goal_checkin_repository::fakes::InMemoryGoalCheckinRepository;
use crate::ports::goal_closure_repository::fakes::InMemoryGoalClosureRepository;
use crate::ports::goal_milestone_repository::{LinkedGoal, LinkedMilestone};
use crate::ports::goal_repository::fakes::InMemoryGoalRepository;
use crate::ports::milestone_repository::fakes::InMemoryMilestoneRepository;
use crate::ports::task_repository::fakes::InMemoryTaskRepository;
use crate::ports::{
    Clock, GoalCheckinRepository, GoalClosureRepository, GoalMilestoneRepository, GoalRepository,
    MeasureSettings, RepositoryError, StatusChangeTarget, StatusSnapshotError,
    StatusSnapshotTrigger,
};
use crate::status_computation::fakes::RecordingRecomputation;
use crate::status_override::{StatusOverrideError, StatusOverrideService};

/// Day N counting from 1 March 2026, spilling into April past the 31st —
/// the table needs a start date beyond the 31st target.
fn day(day: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(2026, 3, 1)
        .expect("valid date")
        .checked_add_days(chrono::Days::new(day as u64 - 1))
        .expect("valid date")
}

struct FixedClock;

impl Clock for FixedClock {
    fn now(&self) -> DateTime<Utc> {
        day(15).and_hms_opt(9, 0, 0).expect("valid time").and_utc()
    }
}

fn actor() -> User {
    let now = Utc::now();
    User {
        id: UserId::new(),
        email: "test@example.com".into(),
        password_hash: None,
        display_name: "Test".into(),
        role: Role::Staff,
        deactivated_at: None,
        role_managed_by_sso: false,
        sso_role_exempt: false,
        created_at: now,
        updated_at: now,
    }
}

/// Link store with every method a tripwire: the lock must answer before the
/// link service touches any of them.
#[derive(Default)]
struct UntouchedLinks;

#[async_trait::async_trait]
impl GoalMilestoneRepository for UntouchedLinks {
    async fn link(&self, _link: domain::GoalMilestone) -> Result<bool, RepositoryError> {
        unimplemented!("the lock must fire before the link store")
    }

    async fn unlink(
        &self,
        _goal_id: GoalId,
        _milestone_id: MilestoneId,
    ) -> Result<bool, RepositoryError> {
        unimplemented!("the lock must fire before the link store")
    }

    async fn milestones_for_goal(
        &self,
        _goal_id: GoalId,
    ) -> Result<Vec<Milestone>, RepositoryError> {
        unimplemented!("the lock must fire before the link store")
    }

    async fn goals_for_milestone(
        &self,
        _milestone_id: MilestoneId,
    ) -> Result<Vec<Goal>, RepositoryError> {
        unimplemented!("the lock must fire before the link store")
    }

    async fn milestones_for_goal_page(
        &self,
        _goal_id: GoalId,
        _page: &PageRequest,
    ) -> Result<Page<LinkedMilestone>, RepositoryError> {
        unimplemented!("the lock must fire before the link store")
    }

    async fn goals_for_milestone_page(
        &self,
        _milestone_id: MilestoneId,
        _page: &PageRequest,
    ) -> Result<Page<LinkedGoal>, RepositoryError> {
        unimplemented!("the lock must fire before the link store")
    }

    async fn find_prompts_checkin(
        &self,
        _goal_id: GoalId,
        _milestone_id: MilestoneId,
    ) -> Result<Option<bool>, RepositoryError> {
        unimplemented!("the lock must fire before the link store")
    }

    async fn set_prompts_checkin(
        &self,
        _goal_id: GoalId,
        _milestone_id: MilestoneId,
        _enabled: bool,
    ) -> Result<(), RepositoryError> {
        unimplemented!("the lock must fire before the link store")
    }

    async fn milestone_ids_for_goals(
        &self,
        _goal_ids: &[GoalId],
    ) -> Result<HashMap<GoalId, Vec<MilestoneId>>, RepositoryError> {
        unimplemented!("the lock must fire before the link store")
    }
}

/// Records snapshot-trigger calls so the table can pin that a refused write
/// never reaches the history.
#[derive(Default)]
struct RecordingTrigger {
    calls: Mutex<Vec<StatusChangeTarget>>,
}

#[async_trait::async_trait]
impl StatusSnapshotTrigger for RecordingTrigger {
    async fn snapshot(&self, target: StatusChangeTarget) -> Result<(), StatusSnapshotError> {
        self.calls.lock().unwrap().push(target);
        Ok(())
    }
}

/// Every goal write surface, wired over one set of empty fakes for a goal
/// that carries a current closure.
struct World {
    goal_id: GoalId,
    seeded_updated_at: DateTime<Utc>,
    goals: Arc<InMemoryGoalRepository>,
    closures: Arc<InMemoryGoalClosureRepository>,
    checkins: Arc<InMemoryGoalCheckinRepository>,
    computation: Arc<RecordingRecomputation>,
    snapshots: Arc<RecordingTrigger>,
    goal_service: GoalService,
    assignment: AssignmentService,
    overrides: StatusOverrideService,
    measure: GoalMeasureService,
    checkin_service: GoalCheckinService,
    link_service: GoalMilestoneLinkService,
}

impl World {
    async fn new() -> Self {
        let goals = Arc::new(InMemoryGoalRepository::new());
        let closures = Arc::new(InMemoryGoalClosureRepository::new());
        let checkins = Arc::new(InMemoryGoalCheckinRepository::new());
        let milestones = Arc::new(InMemoryMilestoneRepository::new());
        let tasks = Arc::new(InMemoryTaskRepository::new());
        let users = Arc::new(InMemoryUserRepository::new());
        let computation = Arc::new(RecordingRecomputation::new());
        let snapshots = Arc::new(RecordingTrigger::default());
        let lock = Arc::new(GoalLock::new(closures.clone()));

        // One goal that looks perfectly open…
        let now = Utc::now();
        let goal = Goal {
            id: GoalId::new(),
            title: "Test goal".to_owned(),
            description: None,
            status: Status::OnTrack,
            status_override: None,
            target_date: Some(day(31)),
            owner_id: None,
            measure: GoalMeasure::YesNo,
            start_date: day(10),
            checkin_cadence: CheckinCadence::None,
            created_at: now,
            updated_at: now,
        };
        goals.create(goal.clone()).await.unwrap();

        // …and its current closure, written straight to the store: closing
        // itself is the close-out service's own test.
        closures
            .create(GoalClosure {
                id: domain::GoalClosureId(uuid::Uuid::new_v4()),
                goal_id: goal.id,
                outcome: GoalOutcome::Achieved,
                note: None,
                closed_by: None,
                closed_at: FixedClock.now(),
                final_value: None,
                measure: GoalMeasure::YesNo,
                start_date: goal.start_date,
                target_date: goal.target_date,
                delivery: domain::DeliverySnapshot {
                    milestones_total: 0,
                    milestones_done: 0,
                    tasks_total: 0,
                    tasks_done: 0,
                },
                reopen: None,
            })
            .await
            .unwrap();

        let goal_service = GoalService::new(
            goals.clone(),
            computation.clone(),
            lock.clone(),
            Arc::new(FixedClock),
        );
        let assignment = AssignmentService::new(
            tasks,
            goals.clone(),
            milestones.clone(),
            users,
            lock.clone(),
        );
        let overrides = StatusOverrideService::new(
            goals.clone(),
            milestones.clone(),
            snapshots.clone(),
            computation.clone(),
            lock.clone(),
        );
        let measure = GoalMeasureService::new(goals.clone(), checkins.clone(), lock.clone());
        let checkin_service = GoalCheckinService::new(
            goals.clone(),
            checkins.clone(),
            Arc::new(FixedClock),
            snapshots.clone(),
            computation.clone(),
            lock.clone(),
        );
        let link_service = GoalMilestoneLinkService::new(
            goals.clone(),
            milestones,
            Arc::new(UntouchedLinks),
            computation.clone(),
            lock,
        );

        World {
            goal_id: goal.id,
            seeded_updated_at: goal.updated_at,
            goals,
            closures,
            checkins,
            computation,
            snapshots,
            goal_service,
            assignment,
            overrides,
            measure,
            checkin_service,
            link_service,
        }
    }

    /// Nothing any of these writes could have left a trace of.
    async fn assert_untouched(&self) {
        let goal = self
            .goals
            .find_by_id(self.goal_id)
            .await
            .unwrap()
            .expect("goal survives");
        assert_eq!(
            goal.updated_at, self.seeded_updated_at,
            "no ordinary update"
        );
        assert!(goal.owner_id.is_none(), "no owner write");
        assert!(goal.status_override.is_none(), "no override write");
        assert!(
            matches!(goal.measure, GoalMeasure::YesNo),
            "no measure write"
        );
        assert_eq!(goal.target_date, Some(day(31)), "no ordinary update");
        assert!(
            self.checkins
                .latest_for_goals(&[self.goal_id])
                .await
                .unwrap()
                .is_empty(),
            "no check-in written"
        );
        assert_eq!(
            self.closures
                .list_for_goal(self.goal_id)
                .await
                .unwrap()
                .len(),
            1,
            "the history holds only the seeding closure"
        );
        assert!(
            self.computation.calls().is_empty(),
            "no recompute triggered"
        );
        assert!(
            self.snapshots.calls.lock().unwrap().is_empty(),
            "no snapshot taken"
        );
    }
}

#[derive(Clone, Copy, Debug)]
enum Op {
    Update,
    Delete,
    SetOwner,
    ClearOwner,
    SetOverride,
    ClearOverride,
    SetMeasure,
    CreateCheckin,
    UpdateCheckin,
    DeleteCheckin,
    Link,
    Unlink,
    SetPrompt,
}

/// Asserts the call answered the service's own `GoalClosed` and nothing else.
macro_rules! assert_closed {
    ($call:expr, $closed:path) => {
        match $call.await {
            Err($closed) => {}
            Err(other) => panic!("expected GoalClosed, got {other:?}"),
            Ok(_) => panic!("expected GoalClosed, the call succeeded"),
        }
    };
}

impl World {
    async fn attempt(&self, op: Op) {
        match op {
            Op::Update => {
                let mut renamed = self.goals.find_by_id(self.goal_id).await.unwrap().unwrap();
                renamed.title = "renamed".to_owned();
                // Start-after-target on purpose: the lock must win over it.
                renamed.target_date = Some(day(5));
                renamed.updated_at = Utc::now();
                assert_closed!(
                    self.goal_service.update(renamed),
                    GoalWriteError::GoalClosed
                );
            }
            Op::Delete => {
                assert_closed!(
                    self.goal_service.delete(self.goal_id),
                    GoalWriteError::GoalClosed
                );
            }
            Op::SetOwner => {
                assert_closed!(
                    self.assignment.set_goal_owner(self.goal_id, UserId::new()),
                    AssignmentError::GoalClosed
                );
            }
            Op::ClearOwner => {
                assert_closed!(
                    self.assignment.clear_goal_owner(self.goal_id),
                    AssignmentError::GoalClosed
                );
            }
            Op::SetOverride => {
                assert_closed!(
                    self.overrides
                        .set_goal_override(self.goal_id, Status::Complete),
                    StatusOverrideError::GoalClosed
                );
            }
            Op::ClearOverride => {
                assert_closed!(
                    self.overrides.clear_goal_override(self.goal_id),
                    StatusOverrideError::GoalClosed
                );
            }
            Op::SetMeasure => {
                // A start date past the target on purpose: the lock wins.
                assert_closed!(
                    self.measure.set_measure_settings(
                        self.goal_id,
                        MeasureSettings {
                            measure: GoalMeasure::numeric("books", 0.0, 1000.0).unwrap(),
                            start_date: day(40),
                            checkin_cadence: CheckinCadence::None,
                        },
                    ),
                    GoalMeasureError::GoalClosed
                );
            }
            Op::CreateCheckin => {
                // A future measured-on date on purpose: the lock wins.
                assert_closed!(
                    self.checkin_service
                        .create(&actor(), self.goal_id, 1.0, day(20), None),
                    GoalCheckinError::GoalClosed
                );
            }
            Op::UpdateCheckin => {
                assert_closed!(
                    self.checkin_service.update(
                        self.goal_id,
                        GoalCheckinId::new(),
                        2.0,
                        day(12),
                        None
                    ),
                    GoalCheckinError::GoalClosed
                );
            }
            Op::DeleteCheckin => {
                assert_closed!(
                    self.checkin_service
                        .delete(self.goal_id, GoalCheckinId::new()),
                    GoalCheckinError::GoalClosed
                );
            }
            Op::Link => {
                // An unknown milestone on purpose: the lock must win over the
                // milestone existence check.
                assert_closed!(
                    self.link_service.link(self.goal_id, MilestoneId::new()),
                    GoalMilestoneLinkError::GoalClosed
                );
            }
            Op::Unlink => {
                assert_closed!(
                    self.link_service.unlink(self.goal_id, MilestoneId::new()),
                    GoalMilestoneLinkError::GoalClosed
                );
            }
            Op::SetPrompt => {
                assert_closed!(
                    self.link_service
                        .set_checkin_prompt(self.goal_id, MilestoneId::new(), true),
                    GoalMilestoneLinkError::GoalClosed
                );
            }
        }
    }
}

#[tokio::test]
async fn every_goal_write_surface_refuses_a_closed_goal() {
    for op in [
        Op::Update,
        Op::Delete,
        Op::SetOwner,
        Op::ClearOwner,
        Op::SetOverride,
        Op::ClearOverride,
        Op::SetMeasure,
        Op::CreateCheckin,
        Op::UpdateCheckin,
        Op::DeleteCheckin,
        Op::Link,
        Op::Unlink,
        Op::SetPrompt,
    ] {
        let world = World::new().await;
        world.attempt(op).await;
        world.assert_untouched().await;
    }
}

#[tokio::test]
async fn an_open_goal_is_still_writable() {
    // The lock refuses closed goals, not writes: with the closure reopened,
    // the goal deletes through the service again.
    let world = World::new().await;
    world
        .closures
        .mark_reopened(
            world.goal_id,
            FixedClock.now(),
            None,
            "back to work".to_owned(),
        )
        .await
        .unwrap();
    world.goal_service.delete(world.goal_id).await.unwrap();
}
