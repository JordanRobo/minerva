//! Goal measure settings (roadmap 3.18 step 2, D24): the measure a goal is
//! tracked against, when measuring starts, and the expected check-in rhythm.
//!
//! The rules live here, not in a handler: the goal must exist; the new start
//! date must not fall after the goal's current target date (the shared domain
//! rule); and switching a goal that already has check-ins from a numeric
//! measure to a yes/no outcome is refused — the check-ins would measure
//! nothing (`MeasureHasCheckins`). Editing the unit, start or target of a
//! numeric measure while check-ins exist is allowed (a corrected unit does
//! not invalidate recorded numbers), and a yes/no goal may always gain
//! numbers — check-ins cannot exist on a yes/no goal. Repeating the stored
//! settings exactly writes nothing (the protected-column no-op rule, as with
//! owners and overrides). The write goes through
//! [`GoalRepository::set_measure_settings`], so it touches only the three
//! settings columns plus `updated_at`; the ordinary goal update keeps never
//! touching them.

use std::sync::Arc;

use domain::{Goal, GoalDatesError, GoalId, GoalMeasure, validate_goal_dates};

use crate::goal_lock::{GoalLock, GoalLockError};
use crate::pagination::PageRequest;
use crate::ports::{GoalCheckinRepository, GoalRepository, MeasureSettings, RepositoryError};

/// An error from setting a goal's measure settings.
#[derive(Debug)]
pub enum GoalMeasureError {
    /// No goal with the given id exists.
    GoalNotFound,
    /// The goal is closed (D24, roadmap 3.19 step 2): no write until an
    /// Admin reopens it.
    GoalClosed,
    /// The new start date falls after the goal's current target date.
    InvalidDates(GoalDatesError),
    /// The goal has check-ins: its numeric measure cannot be traded for a
    /// yes/no outcome, which would leave the recorded values measuring
    /// nothing.
    MeasureHasCheckins,
    /// The repository failed.
    Repository(RepositoryError),
}

impl std::fmt::Display for GoalMeasureError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            GoalMeasureError::GoalNotFound => write!(f, "no goal with the given id exists"),
            GoalMeasureError::GoalClosed => write!(f, "the goal is closed"),
            GoalMeasureError::InvalidDates(err) => write!(f, "{err}"),
            GoalMeasureError::MeasureHasCheckins => write!(
                f,
                "the goal already has check-ins, so its measure cannot become yes/no"
            ),
            GoalMeasureError::Repository(err) => write!(f, "{err}"),
        }
    }
}

impl std::error::Error for GoalMeasureError {}

/// Sets a goal's measure settings (D24).
pub struct GoalMeasureService {
    goals: Arc<dyn GoalRepository>,
    checkins: Arc<dyn GoalCheckinRepository>,
    /// Refuses every write to a closed goal (D24, roadmap 3.19 step 2).
    lock: Arc<GoalLock>,
}

impl GoalMeasureService {
    pub fn new(
        goals: Arc<dyn GoalRepository>,
        checkins: Arc<dyn GoalCheckinRepository>,
        lock: Arc<GoalLock>,
    ) -> Self {
        Self {
            goals,
            checkins,
            lock,
        }
    }

    /// Set the goal's measure, start date and check-in cadence. Pinned check
    /// order: the goal exists, the dates are consistent with the goal's
    /// current target date, an exact repeat is returned without a write, a
    /// numeric measure with check-ins may not become yes/no — then the
    /// single protected-column write.
    pub async fn set_measure_settings(
        &self,
        goal_id: GoalId,
        settings: MeasureSettings,
    ) -> Result<Goal, GoalMeasureError> {
        let goal = self
            .goals
            .find_by_id(goal_id)
            .await
            .map_err(GoalMeasureError::Repository)?
            .ok_or(GoalMeasureError::GoalNotFound)?;
        // The lock runs before any validation or no-op (3.19 step 2): a
        // closed goal answers GoalClosed even to a request that would
        // otherwise be an idempotent repeat.
        self.lock
            .ensure_open(goal_id)
            .await
            .map_err(|err| match err {
                GoalLockError::Closed => GoalMeasureError::GoalClosed,
                GoalLockError::Repository(err) => GoalMeasureError::Repository(err),
            })?;
        validate_goal_dates(settings.start_date, goal.target_date)
            .map_err(GoalMeasureError::InvalidDates)?;
        if goal.measure == settings.measure
            && goal.start_date == settings.start_date
            && goal.checkin_cadence == settings.checkin_cadence
        {
            // Idempotent no-op: the stored settings are returned and nothing
            // is written, so updated_at is untouched.
            return Ok(goal);
        }
        let trading_numbers_for_yes_no = matches!(goal.measure, GoalMeasure::Numeric { .. })
            && settings.measure == GoalMeasure::YesNo;
        if trading_numbers_for_yes_no && self.has_checkins(goal_id).await? {
            return Err(GoalMeasureError::MeasureHasCheckins);
        }
        self.goals
            .set_measure_settings(goal_id, settings)
            .await
            .map_err(GoalMeasureError::Repository)
    }

    /// Whether the goal has recorded any check-in: one page of one row, and
    /// the total answers it.
    async fn has_checkins(&self, goal_id: GoalId) -> Result<bool, GoalMeasureError> {
        let page = self
            .checkins
            .list_page_for_goal(
                goal_id,
                &PageRequest::new(Some(1), Some(0)).expect("valid page"),
            )
            .await
            .map_err(GoalMeasureError::Repository)?;
        Ok(page.total > 0)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use chrono::{NaiveDate, Utc};
    use domain::{CheckinCadence, Goal, GoalCheckin, GoalCheckinId, GoalId, GoalMeasure, Status};

    use super::*;
    use crate::ports::goal_checkin_repository::fakes::InMemoryGoalCheckinRepository;
    use crate::ports::goal_closure_repository::fakes::InMemoryGoalClosureRepository;
    use crate::ports::goal_repository::fakes::InMemoryGoalRepository;

    fn day(day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 3, day).expect("valid date")
    }

    fn goal_with(measure: GoalMeasure) -> Goal {
        let now = Utc::now();
        Goal {
            id: GoalId::new(),
            title: "Test goal".to_owned(),
            description: None,
            status: Status::OnTrack,
            status_override: None,
            target_date: Some(day(31)),
            owner_id: None,
            measure,
            start_date: day(1),
            checkin_cadence: CheckinCadence::None,
            created_at: now,
            updated_at: now,
        }
    }

    fn numeric(unit: &str, start: f64, target: f64) -> GoalMeasure {
        GoalMeasure::numeric(unit, start, target).expect("valid measure")
    }

    fn setup() -> (
        Arc<InMemoryGoalRepository>,
        Arc<InMemoryGoalCheckinRepository>,
        Arc<InMemoryGoalClosureRepository>,
        GoalMeasureService,
    ) {
        let goals = Arc::new(InMemoryGoalRepository::new());
        let checkins = Arc::new(InMemoryGoalCheckinRepository::new());
        let closures = Arc::new(InMemoryGoalClosureRepository::new());
        let service = GoalMeasureService::new(
            goals.clone(),
            checkins.clone(),
            Arc::new(GoalLock::new(closures.clone())),
        );
        (goals, checkins, closures, service)
    }

    async fn seed(goals: &InMemoryGoalRepository, goal: Goal) -> Goal {
        goals.create(goal.clone()).await.unwrap();
        goal
    }

    async fn seed_checkin(checkins: &InMemoryGoalCheckinRepository, goal_id: GoalId) {
        let now = Utc::now();
        checkins
            .create(GoalCheckin {
                id: GoalCheckinId::new(),
                goal_id,
                value: 10.0,
                measured_on: day(10),
                note: None,
                entered_by: None,
                created_at: now,
                updated_at: now,
            })
            .await
            .unwrap();
    }

    #[tokio::test]
    async fn success_writes_the_new_settings_and_nothing_else() {
        let (goals, _checkins, _closures, service) = setup();
        let goal = seed(&goals, goal_with(numeric("books", 0.0, 1000.0))).await;

        let updated = service
            .set_measure_settings(
                goal.id,
                MeasureSettings {
                    measure: numeric("pages", 0.0, 5000.0),
                    start_date: day(5),
                    checkin_cadence: CheckinCadence::Fortnightly,
                },
            )
            .await
            .unwrap();

        assert_eq!(updated.measure, numeric("pages", 0.0, 5000.0));
        assert_eq!(updated.start_date, day(5));
        assert_eq!(updated.checkin_cadence, CheckinCadence::Fortnightly);
        // Everything outside the three columns is untouched.
        assert_eq!(updated.title, goal.title);
        assert_eq!(updated.target_date, goal.target_date);
    }

    #[tokio::test]
    async fn unknown_goal_and_invalid_dates_write_nothing() {
        let (goals, _checkins, _closures, service) = setup();
        let goal = seed(&goals, goal_with(numeric("books", 0.0, 1000.0))).await;
        // A start date past the target date (the 31st is the last of March).
        let after_target = day(31).succ_opt().expect("valid date");

        assert!(matches!(
            service
                .set_measure_settings(
                    GoalId::new(),
                    MeasureSettings {
                        measure: GoalMeasure::YesNo,
                        start_date: day(5),
                        checkin_cadence: CheckinCadence::None,
                    },
                )
                .await,
            Err(GoalMeasureError::GoalNotFound)
        ));

        // A start date after the goal's current target date is refused...
        assert!(matches!(
            service
                .set_measure_settings(
                    goal.id,
                    MeasureSettings {
                        measure: numeric("books", 0.0, 1000.0),
                        start_date: after_target,
                        checkin_cadence: CheckinCadence::None,
                    },
                )
                .await,
            Err(GoalMeasureError::InvalidDates(
                GoalDatesError::StartAfterTarget
            ))
        ));
        // ...and nothing moved.
        let stored = goals.find_by_id(goal.id).await.unwrap().unwrap();
        assert_eq!(stored.start_date, day(1));

        // The pinned order: the goal check wins over the date check.
        assert!(matches!(
            service
                .set_measure_settings(
                    GoalId::new(),
                    MeasureSettings {
                        measure: GoalMeasure::YesNo,
                        start_date: after_target,
                        checkin_cadence: CheckinCadence::None,
                    },
                )
                .await,
            Err(GoalMeasureError::GoalNotFound)
        ));
    }

    #[tokio::test]
    async fn numeric_to_yes_no_is_refused_once_a_checkin_exists() {
        let (goals, checkins, _closures, service) = setup();
        let goal = seed(&goals, goal_with(numeric("books", 0.0, 1000.0))).await;
        seed_checkin(&checkins, goal.id).await;

        let result = service
            .set_measure_settings(
                goal.id,
                MeasureSettings {
                    measure: GoalMeasure::YesNo,
                    start_date: day(1),
                    checkin_cadence: CheckinCadence::None,
                },
            )
            .await;
        assert!(matches!(result, Err(GoalMeasureError::MeasureHasCheckins)));
        // The stored measure is untouched.
        let stored = goals.find_by_id(goal.id).await.unwrap().unwrap();
        assert_eq!(stored.measure, numeric("books", 0.0, 1000.0));
    }

    #[tokio::test]
    async fn numeric_to_yes_no_is_allowed_with_no_checkins() {
        let (goals, _checkins, _closures, service) = setup();
        let goal = seed(&goals, goal_with(numeric("books", 0.0, 1000.0))).await;

        let updated = service
            .set_measure_settings(
                goal.id,
                MeasureSettings {
                    measure: GoalMeasure::YesNo,
                    start_date: day(1),
                    checkin_cadence: CheckinCadence::None,
                },
            )
            .await
            .unwrap();
        assert_eq!(updated.measure, GoalMeasure::YesNo);
    }

    #[tokio::test]
    async fn editing_a_numeric_measure_and_gaining_numbers_stay_allowed_with_checkins() {
        let (goals, checkins, _closures, service) = setup();
        let numeric_goal = seed(&goals, goal_with(numeric("books", 0.0, 1000.0))).await;
        let yes_no_goal = seed(&goals, goal_with(GoalMeasure::YesNo)).await;
        seed_checkin(&checkins, numeric_goal.id).await;
        seed_checkin(&checkins, yes_no_goal.id).await;

        // Unit and target edits survive beside the check-ins (start and
        // target must still differ — the measure constructor guards it).
        let edited = service
            .set_measure_settings(
                numeric_goal.id,
                MeasureSettings {
                    measure: numeric("readers", 0.0, 800.0),
                    start_date: day(1),
                    checkin_cadence: CheckinCadence::Monthly,
                },
            )
            .await
            .unwrap();
        assert_eq!(edited.measure, numeric("readers", 0.0, 800.0));

        // A yes/no goal may always gain numbers.
        let numbered = service
            .set_measure_settings(
                yes_no_goal.id,
                MeasureSettings {
                    measure: numeric("books", 0.0, 100.0),
                    start_date: day(1),
                    checkin_cadence: CheckinCadence::None,
                },
            )
            .await
            .unwrap();
        assert_eq!(numbered.measure, numeric("books", 0.0, 100.0));
    }

    #[tokio::test]
    async fn repeating_the_stored_settings_writes_nothing() {
        let (goals, _checkins, _closures, service) = setup();
        let goal = seed(&goals, goal_with(numeric("books", 0.0, 1000.0))).await;

        let repeated = service
            .set_measure_settings(
                goal.id,
                MeasureSettings {
                    measure: numeric("books", 0.0, 1000.0),
                    start_date: day(1),
                    checkin_cadence: CheckinCadence::None,
                },
            )
            .await
            .unwrap();

        // The stored goal, byte for byte: the repository write would have
        // bumped updated_at.
        assert_eq!(repeated, goal);
    }
}
