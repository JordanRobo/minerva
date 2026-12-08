//! Goal create (roadmap 3.13, step 4): the handler's write goes through this
//! service so the best-effort status computation after the mutation lives with
//! the mutation, not in the handler.
//!
//! Creation carries the goal's measured-goals settings (roadmap 3.18 step 2,
//! D24): the measure is required by the [`Goal`] itself (every goal is
//! numeric or yes/no from creation), while the start date and check-in
//! cadence are optional here — the start date defaults to today (UTC, from
//! the [`Clock`]) and the cadence to none — and the pair is checked with the
//! shared domain rule before the write.
//!
//! Only create is here: a goal's automatic status depends solely on its linked
//! milestones (the link service and the milestone-side triggers recompute it
//! when they change), so updating or deleting a goal changes no stored status.
//! The computation is best-effort, like the snapshot hook on overrides: the
//! write already committed, so a failure only warns (the scheduled sweep in
//! roadmap 3.13 heals any miss) and never fails the request.

use std::sync::Arc;

use chrono::NaiveDate;
use domain::{CheckinCadence, Goal, GoalDatesError, validate_goal_dates};

use crate::ports::{Clock, GoalRepository, RepositoryError};
use crate::status_computation::StatusRecomputation;

/// An error from creating a goal.
#[derive(Debug)]
pub enum GoalCreateError {
    /// The start date falls after the goal's target date (D24).
    InvalidDates(GoalDatesError),
    /// The repository failed.
    Repository(RepositoryError),
}

impl std::fmt::Display for GoalCreateError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            GoalCreateError::InvalidDates(err) => write!(f, "{err}"),
            GoalCreateError::Repository(err) => write!(f, "{err}"),
        }
    }
}

impl std::error::Error for GoalCreateError {}

/// Creates goals (roadmap 3.13, step 4), computing the new goal's initial
/// status after the write.
pub struct GoalService {
    goals: Arc<dyn GoalRepository>,
    computation: Arc<dyn StatusRecomputation>,
    /// Supplies "today" for the start-date default (D24).
    clock: Arc<dyn Clock>,
}

impl GoalService {
    pub fn new(
        goals: Arc<dyn GoalRepository>,
        computation: Arc<dyn StatusRecomputation>,
        clock: Arc<dyn Clock>,
    ) -> Self {
        Self {
            goals,
            computation,
            clock,
        }
    }

    /// Create the goal and compute its initial status. The measure is part of
    /// the goal and required (D24); the start date defaults to today (UTC)
    /// and the cadence to none. The dates are checked against the given
    /// target date before anything is written.
    pub async fn create(
        &self,
        goal: Goal,
        start_date: Option<NaiveDate>,
        checkin_cadence: Option<CheckinCadence>,
    ) -> Result<Goal, GoalCreateError> {
        let start_date = start_date.unwrap_or_else(|| self.clock.today());
        validate_goal_dates(start_date, goal.target_date).map_err(GoalCreateError::InvalidDates)?;
        let goal = Goal {
            start_date,
            checkin_cadence: checkin_cadence.unwrap_or_default(),
            ..goal
        };
        let goal = self
            .goals
            .create(goal)
            .await
            .map_err(GoalCreateError::Repository)?;
        // Best-effort: the write committed, so a failure only warns (roadmap
        // 3.13's sweep heals any miss).
        if let Err(err) = self
            .computation
            .recompute_goals(std::slice::from_ref(&goal.id))
            .await
        {
            eprintln!("warning: status recompute after a goal change failed: {err}");
        }
        Ok(goal)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use chrono::{DateTime, NaiveDate, Utc};
    use domain::{CheckinCadence, GoalId, GoalMeasure, Status};

    use crate::ports::goal_repository::fakes::InMemoryGoalRepository;
    use crate::status_computation::fakes::{RecomputeCall, RecordingRecomputation};

    use super::*;

    /// "Today" for the start-date default: 2026-03-15, fixed.
    fn today() -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 3, 15).expect("valid date")
    }

    fn day(day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 3, day).expect("valid date")
    }

    struct FixedClock;

    impl Clock for FixedClock {
        fn now(&self) -> DateTime<Utc> {
            today().and_hms_opt(9, 0, 0).expect("valid time").and_utc()
        }
    }

    fn test_goal() -> Goal {
        let now = Utc::now();
        Goal {
            id: GoalId::new(),
            title: "Test goal".to_owned(),
            description: None,
            status: Status::OnTrack,
            status_override: None,
            target_date: None,
            owner_id: None,
            measure: GoalMeasure::YesNo,
            start_date: day(9),
            checkin_cadence: CheckinCadence::None,
            created_at: now,
            updated_at: now,
        }
    }

    fn setup() -> (
        Arc<InMemoryGoalRepository>,
        Arc<RecordingRecomputation>,
        GoalService,
    ) {
        let goals = Arc::new(InMemoryGoalRepository::new());
        let computation = Arc::new(RecordingRecomputation::new());
        let service = GoalService::new(goals.clone(), computation.clone(), Arc::new(FixedClock));
        (goals, computation, service)
    }

    #[tokio::test]
    async fn create_computes_the_new_goals_status() {
        let (_goals, computation, service) = setup();

        let created = service.create(test_goal(), None, None).await.unwrap();

        assert_eq!(
            computation.calls(),
            vec![RecomputeCall::Goals(vec![created.id])]
        );
    }

    #[tokio::test]
    async fn a_failing_recompute_does_not_fail_the_create() {
        let (_goals, computation, service) = setup();
        computation.set_fail(true);

        // The write committed; the recompute failure only warns.
        let created = service.create(test_goal(), None, None).await.unwrap();
        assert_eq!(created.title, "Test goal");
    }

    #[tokio::test]
    async fn an_absent_start_date_defaults_to_fixed_clock_today_and_a_cadence_to_none() {
        let (goals, _computation, service) = setup();

        let created = service.create(test_goal(), None, None).await.unwrap();
        assert_eq!(created.start_date, today());
        assert_eq!(created.checkin_cadence, CheckinCadence::None);
        // The service's defaults are what got stored.
        let stored = goals.find_by_id(created.id).await.unwrap().unwrap();
        assert_eq!(stored.start_date, today());
        assert_eq!(stored.checkin_cadence, CheckinCadence::None);

        // Given values win over the defaults.
        let created = service
            .create(test_goal(), Some(day(20)), Some(CheckinCadence::Weekly))
            .await
            .unwrap();
        assert_eq!(created.start_date, day(20));
        assert_eq!(created.checkin_cadence, CheckinCadence::Weekly);
    }

    #[tokio::test]
    async fn a_start_after_the_target_is_rejected_and_writes_nothing() {
        let (goals, _computation, service) = setup();

        for request in [
            // The default start (today, the 15th) is already past the target...
            (None, None, Some(day(10))),
            // ...and an explicit one can be too, equal being fine.
            (Some(day(11)), None, Some(day(10))),
        ] {
            let (start, cadence, target_date) = request;
            let goal = Goal {
                target_date,
                ..test_goal()
            };
            let result = service.create(goal, start, cadence).await;
            assert!(matches!(
                result,
                Err(GoalCreateError::InvalidDates(
                    GoalDatesError::StartAfterTarget
                ))
            ));
        }

        // Equal start and target is fine, and nothing was written for the
        // rejected requests.
        let created = service
            .create(
                Goal {
                    target_date: Some(day(10)),
                    ..test_goal()
                },
                Some(day(10)),
                None,
            )
            .await
            .unwrap();
        assert_eq!(goals.list().await.unwrap(), vec![created]);
    }
}
