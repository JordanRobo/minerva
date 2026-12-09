//! Goal check-ins (roadmap 3.18 step 2, D24): the dated measurements staff
//! enter from an outside measurement.
//!
//! The rules live here, not in a handler: the goal must exist before any
//! check-in operation (an unknown goal is a `GoalNotFound` even when it has
//! zero check-ins); a check-in belongs to a numeric measure — a yes/no goal
//! has no value to record (`NotNumeric`); a check-in must exist *on that
//! goal* — a check-in of another goal is a `CheckinNotFound`, so its
//! existence is not leaked (the comment rule); and any Staff or Admin may
//! create, edit or delete any check-in — there are no ownership rules,
//! unlike comments (D20). Measured-on dates lie in the past: a check-in
//! claims a measurement already taken, so a date after today is refused,
//! while a date before the goal's start is fine (late entry of an early
//! measurement). The note is normalised by the domain rule before any write.
//! Check-ins are not a status change: nothing here recomputes a status or
//! fires a snapshot trigger (D5; 3.20 adds the measured-status recompute).

use std::collections::HashMap;
use std::sync::Arc;

use chrono::NaiveDate;
use domain::{
    CheckinNoteError, Goal, GoalCheckin, GoalCheckinId, GoalId, GoalMeasure, User,
    normalize_checkin_note,
};

use crate::goal_lock::{GoalLock, GoalLockError};
use crate::pagination::{Page, PageRequest};
use crate::ports::{
    Clock, GoalCheckinRepository, GoalRepository, RepositoryError, StatusSnapshotTrigger,
};
use crate::status_computation::StatusRecomputation;

/// An error from a goal-check-in operation.
#[derive(Debug)]
pub enum GoalCheckinError {
    /// No goal with the given id exists.
    GoalNotFound,
    /// The goal is closed (D24, roadmap 3.19 step 2): its check-in history
    /// is frozen until an Admin reopens it.
    GoalClosed,
    /// No check-in with the given id exists on the goal. A check-in that
    /// lives on another goal is reported the same way, so its existence is
    /// not leaked.
    CheckinNotFound,
    /// The goal's measure is a yes/no outcome: there is no value to record.
    NotNumeric,
    /// The measured value was NaN or infinite.
    InvalidValue,
    /// The measured-on date lies after today: a check-in claims a
    /// measurement already taken.
    FutureDate,
    /// The note failed the domain rule (over 1000 characters after
    /// trimming).
    InvalidNote(CheckinNoteError),
    /// The repository failed.
    Repository(RepositoryError),
}

impl std::fmt::Display for GoalCheckinError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            GoalCheckinError::GoalNotFound => write!(f, "no goal with the given id exists"),
            GoalCheckinError::GoalClosed => write!(f, "the goal is closed"),
            GoalCheckinError::CheckinNotFound => {
                write!(f, "no check-in with the given id exists on the goal")
            }
            GoalCheckinError::NotNumeric => {
                write!(f, "a yes/no goal has no measured value to record")
            }
            GoalCheckinError::InvalidValue => {
                write!(f, "the measured value must be a finite number")
            }
            GoalCheckinError::FutureDate => {
                write!(f, "the measured-on date must not be after today")
            }
            GoalCheckinError::InvalidNote(err) => write!(f, "{err}"),
            GoalCheckinError::Repository(err) => write!(f, "{err}"),
        }
    }
}

impl std::error::Error for GoalCheckinError {}

/// Reads, records, edits and deletes the dated measurements of a goal
/// (roadmap 3.18, D24).
pub struct GoalCheckinService {
    goals: Arc<dyn GoalRepository>,
    checkins: Arc<dyn GoalCheckinRepository>,
    /// "Today" is the UTC date (D19); behind the port so the future-date
    /// rule can be tested against a fixed clock.
    clock: Arc<dyn Clock>,
    // Held but never called (D5): a check-in is a measurement, not a status
    // change, so it fires no snapshot trigger and recomputes no statuses.
    // The fakes are injected so the tests can pin that with counters.
    #[allow(dead_code)]
    snapshots: Arc<dyn StatusSnapshotTrigger>,
    #[allow(dead_code)]
    computation: Arc<dyn StatusRecomputation>,
    /// Refuses every check-in write to a closed goal (D24, 3.19 step 2).
    lock: Arc<GoalLock>,
}

impl GoalCheckinService {
    pub fn new(
        goals: Arc<dyn GoalRepository>,
        checkins: Arc<dyn GoalCheckinRepository>,
        clock: Arc<dyn Clock>,
        snapshots: Arc<dyn StatusSnapshotTrigger>,
        computation: Arc<dyn StatusRecomputation>,
        lock: Arc<GoalLock>,
    ) -> Self {
        Self {
            goals,
            checkins,
            clock,
            snapshots,
            computation,
            lock,
        }
    }

    /// One page of the goal's check-ins, newest first (the repository's
    /// order). The goal must exist even when it has no check-ins.
    pub async fn list(
        &self,
        goal_id: GoalId,
        page: &PageRequest,
    ) -> Result<Page<GoalCheckin>, GoalCheckinError> {
        self.ensure_goal(goal_id).await?;
        self.checkins
            .list_page_for_goal(goal_id, page)
            .await
            .map_err(GoalCheckinError::Repository)
    }

    /// Record a measurement of the goal. The actor becomes `entered_by`;
    /// `created_at` equals `updated_at` until an edit. Pinned check order:
    /// the goal exists, its measure is numeric, the value is finite, the
    /// date is not in the future, the note normalises — then the write.
    pub async fn create(
        &self,
        actor: &User,
        goal_id: GoalId,
        value: f64,
        measured_on: NaiveDate,
        note: Option<&str>,
    ) -> Result<GoalCheckin, GoalCheckinError> {
        let goal = self.ensure_goal(goal_id).await?;
        // The closed-goal lock (3.19 step 2), right after the goal check.
        self.lock_or_closed(goal_id).await?;
        Self::ensure_numeric(&goal)?;
        Self::ensure_finite(value)?;
        self.ensure_not_future(measured_on)?;
        let note = normalize_note(note)?;
        let now = self.clock.now();
        let checkin = GoalCheckin::new(goal_id, value, measured_on, note, Some(actor.id), now, now)
            .map_err(|_| GoalCheckinError::InvalidValue)?;
        self.checkins
            .create(checkin)
            .await
            .map_err(GoalCheckinError::Repository)
    }

    /// Replace a check-in's value, date and note in place. Pinned order: the
    /// goal exists, the check-in exists on that goal, the same validation as
    /// create — then the write. Re-submitting the identical normalised
    /// values writes nothing and leaves `updated_at` alone.
    pub async fn update(
        &self,
        goal_id: GoalId,
        checkin_id: GoalCheckinId,
        value: f64,
        measured_on: NaiveDate,
        note: Option<&str>,
    ) -> Result<GoalCheckin, GoalCheckinError> {
        self.ensure_goal(goal_id).await?;
        self.lock_or_closed(goal_id).await?;
        let stored = self.find_on_goal(goal_id, checkin_id).await?;
        Self::ensure_finite(value)?;
        self.ensure_not_future(measured_on)?;
        let note = normalize_note(note)?;
        if stored.value == value && stored.measured_on == measured_on && stored.note == note {
            // Idempotent no-op: nothing is written, so updated_at is untouched.
            return Ok(stored);
        }
        self.checkins
            .update(checkin_id, value, measured_on, note)
            .await
            .map_err(GoalCheckinError::Repository)
    }

    /// Delete the check-in — a hard delete (a mistaken entry is corrected,
    /// not kept, D24).
    pub async fn delete(
        &self,
        goal_id: GoalId,
        checkin_id: GoalCheckinId,
    ) -> Result<(), GoalCheckinError> {
        self.ensure_goal(goal_id).await?;
        self.lock_or_closed(goal_id).await?;
        self.find_on_goal(goal_id, checkin_id).await?;
        self.checkins
            .delete(checkin_id)
            .await
            .map_err(GoalCheckinError::Repository)
    }

    /// The latest check-in of each requested goal (the pages' "last
    /// measured" column): one pass-through call to the repository, and no
    /// call at all for an empty input.
    pub async fn latest_values(
        &self,
        goal_ids: &[GoalId],
    ) -> Result<HashMap<GoalId, GoalCheckin>, GoalCheckinError> {
        if goal_ids.is_empty() {
            return Ok(HashMap::new());
        }
        self.checkins
            .latest_for_goals(goal_ids)
            .await
            .map_err(GoalCheckinError::Repository)
    }

    async fn ensure_goal(&self, goal_id: GoalId) -> Result<Goal, GoalCheckinError> {
        self.goals
            .find_by_id(goal_id)
            .await
            .map_err(GoalCheckinError::Repository)?
            .ok_or(GoalCheckinError::GoalNotFound)
    }

    /// [`GoalLock::ensure_open`] mapped into this service's error.
    async fn lock_or_closed(&self, goal_id: GoalId) -> Result<(), GoalCheckinError> {
        self.lock
            .ensure_open(goal_id)
            .await
            .map_err(|err| match err {
                GoalLockError::Closed => GoalCheckinError::GoalClosed,
                GoalLockError::Repository(err) => GoalCheckinError::Repository(err),
            })
    }

    fn ensure_numeric(goal: &Goal) -> Result<(), GoalCheckinError> {
        match goal.measure {
            GoalMeasure::Numeric { .. } => Ok(()),
            GoalMeasure::YesNo => Err(GoalCheckinError::NotNumeric),
        }
    }

    fn ensure_finite(value: f64) -> Result<(), GoalCheckinError> {
        if value.is_finite() {
            Ok(())
        } else {
            Err(GoalCheckinError::InvalidValue)
        }
    }

    fn ensure_not_future(&self, measured_on: NaiveDate) -> Result<(), GoalCheckinError> {
        if measured_on > self.clock.today() {
            Err(GoalCheckinError::FutureDate)
        } else {
            Ok(())
        }
    }

    /// The check-in if it exists on the given goal; a check-in of another
    /// goal is indistinguishable from a missing one (no existence leak).
    async fn find_on_goal(
        &self,
        goal_id: GoalId,
        checkin_id: GoalCheckinId,
    ) -> Result<GoalCheckin, GoalCheckinError> {
        let Some(checkin) = self
            .checkins
            .find_by_id(checkin_id)
            .await
            .map_err(GoalCheckinError::Repository)?
        else {
            return Err(GoalCheckinError::CheckinNotFound);
        };
        if checkin.goal_id != goal_id {
            return Err(GoalCheckinError::CheckinNotFound);
        }
        Ok(checkin)
    }
}

/// Normalise the optional note with the domain rule: `None` stays `None`, a
/// Some is trimmed (a blank note clears to `None`) and length-checked.
fn normalize_note(note: Option<&str>) -> Result<Option<String>, GoalCheckinError> {
    match note {
        Some(note) => normalize_checkin_note(note).map_err(GoalCheckinError::InvalidNote),
        None => Ok(None),
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
    use std::sync::{Arc, Mutex, MutexGuard};

    use chrono::{NaiveDate, Utc};
    use domain::{
        CheckinCadence, Goal, GoalCheckin, GoalCheckinId, GoalId, GoalMeasure, Role, Status, User,
        UserId,
    };

    use super::*;
    use crate::pagination::PageRequest;
    use crate::ports::goal_repository::fakes::InMemoryGoalRepository;
    use crate::ports::{StatusChangeTarget, StatusSnapshotError};
    use crate::status_computation::fakes::RecordingRecomputation;

    /// "Today" for the future-date rule: 2026-03-15, fixed.
    fn today() -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 3, 15).expect("valid date")
    }

    fn day(day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 3, day).expect("valid date")
    }

    struct FixedClock;

    impl Clock for FixedClock {
        fn now(&self) -> chrono::DateTime<Utc> {
            today().and_hms_opt(9, 0, 0).expect("valid time").and_utc()
        }
    }

    fn user() -> User {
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

    /// A goal with the given measure, starting 2026-03-01.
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

    fn numeric_goal() -> Goal {
        goal_with(GoalMeasure::numeric("books", 0.0, 1000.0).expect("valid measure"))
    }

    /// A stored check-in with a deterministic timestamp.
    fn stored_checkin(
        goal_id: GoalId,
        value: f64,
        measured_on: NaiveDate,
        note: Option<&str>,
    ) -> GoalCheckin {
        let at = day(10).and_hms_opt(9, 0, 0).expect("valid time").and_utc();
        GoalCheckin {
            id: GoalCheckinId::new(),
            goal_id,
            value,
            measured_on,
            note: note.map(str::to_owned),
            entered_by: None,
            created_at: at,
            updated_at: at,
        }
    }

    /// A [`GoalCheckinRepository`] mirroring the in-memory fake, plus call
    /// counters and a failure switch so tests can pin what was written.
    #[derive(Default)]
    struct CountingCheckinRepository {
        checkins: Mutex<Vec<GoalCheckin>>,
        create_writes: AtomicUsize,
        update_writes: AtomicUsize,
        delete_writes: AtomicUsize,
        latest_calls: AtomicUsize,
        fail_create: AtomicBool,
    }

    impl CountingCheckinRepository {
        fn new() -> Self {
            Self::default()
        }

        fn locked(&self) -> MutexGuard<'_, Vec<GoalCheckin>> {
            self.checkins.lock().unwrap()
        }

        fn writes(&self) -> usize {
            self.create_writes.load(Ordering::Relaxed)
                + self.update_writes.load(Ordering::Relaxed)
                + self.delete_writes.load(Ordering::Relaxed)
        }
    }

    #[async_trait::async_trait]
    impl GoalCheckinRepository for CountingCheckinRepository {
        async fn create(&self, checkin: GoalCheckin) -> Result<GoalCheckin, RepositoryError> {
            if self.fail_create.load(Ordering::Relaxed) {
                return Err(RepositoryError::Unexpected(
                    "faking a write failure".to_owned(),
                ));
            }
            self.create_writes.fetch_add(1, Ordering::Relaxed);
            self.locked().push(checkin.clone());
            Ok(checkin)
        }

        async fn find_by_id(
            &self,
            id: GoalCheckinId,
        ) -> Result<Option<GoalCheckin>, RepositoryError> {
            Ok(self.locked().iter().find(|c| c.id == id).cloned())
        }

        async fn list_page_for_goal(
            &self,
            goal_id: GoalId,
            page: &PageRequest,
        ) -> Result<Page<GoalCheckin>, RepositoryError> {
            let mut matched: Vec<GoalCheckin> = self
                .locked()
                .iter()
                .filter(|c| c.goal_id == goal_id)
                .cloned()
                .collect();
            matched.sort_by(|a, b| {
                b.measured_on
                    .cmp(&a.measured_on)
                    .then_with(|| b.created_at.cmp(&a.created_at))
                    .then_with(|| b.id.0.cmp(&a.id.0))
            });
            let total = matched.len() as u64;
            let items = matched
                .into_iter()
                .skip(page.offset as usize)
                .take(page.limit as usize)
                .collect();
            Ok(Page {
                items,
                total,
                limit: page.limit,
                offset: page.offset,
            })
        }

        async fn latest_for_goals(
            &self,
            goal_ids: &[GoalId],
        ) -> Result<HashMap<GoalId, GoalCheckin>, RepositoryError> {
            self.latest_calls.fetch_add(1, Ordering::Relaxed);
            let mut latest: HashMap<GoalId, GoalCheckin> = HashMap::new();
            for checkin in self.locked().iter() {
                if !goal_ids.contains(&checkin.goal_id) {
                    continue;
                }
                match latest.get(&checkin.goal_id) {
                    Some(current)
                        if current.measured_on >= checkin.measured_on
                            && current.created_at >= checkin.created_at => {}
                    _ => {
                        latest.insert(checkin.goal_id, checkin.clone());
                    }
                }
            }
            Ok(latest)
        }

        async fn update(
            &self,
            id: GoalCheckinId,
            value: f64,
            measured_on: NaiveDate,
            note: Option<String>,
        ) -> Result<GoalCheckin, RepositoryError> {
            let mut checkins = self.locked();
            let Some(checkin) = checkins.iter_mut().find(|c| c.id == id) else {
                return Err(RepositoryError::NotFound);
            };
            if checkin.value == value && checkin.measured_on == measured_on && checkin.note == note
            {
                return Ok(checkin.clone());
            }
            checkin.value = value;
            checkin.measured_on = measured_on;
            checkin.note = note;
            checkin.updated_at = Utc::now();
            self.update_writes.fetch_add(1, Ordering::Relaxed);
            Ok(checkin.clone())
        }

        async fn delete(&self, id: GoalCheckinId) -> Result<(), RepositoryError> {
            let mut checkins = self.locked();
            let before = checkins.len();
            checkins.retain(|c| c.id != id);
            if checkins.len() == before {
                return Err(RepositoryError::NotFound);
            }
            self.delete_writes.fetch_add(1, Ordering::Relaxed);
            Ok(())
        }
    }

    /// A [`StatusSnapshotTrigger`] that counts every call.
    #[derive(Default)]
    struct CountingSnapshotTrigger {
        snapshots: AtomicUsize,
    }

    #[async_trait::async_trait]
    impl StatusSnapshotTrigger for CountingSnapshotTrigger {
        async fn snapshot(&self, _target: StatusChangeTarget) -> Result<(), StatusSnapshotError> {
            self.snapshots.fetch_add(1, Ordering::Relaxed);
            Ok(())
        }
    }

    fn setup() -> (
        Arc<InMemoryGoalRepository>,
        Arc<CountingCheckinRepository>,
        Arc<CountingSnapshotTrigger>,
        Arc<RecordingRecomputation>,
        GoalCheckinService,
    ) {
        let goals = Arc::new(InMemoryGoalRepository::new());
        let checkins = Arc::new(CountingCheckinRepository::new());
        let snapshots = Arc::new(CountingSnapshotTrigger::default());
        let computation = Arc::new(RecordingRecomputation::new());
        let service = GoalCheckinService::new(
            goals.clone(),
            checkins.clone(),
            Arc::new(FixedClock),
            snapshots.clone(),
            computation.clone(),
            // Nothing is closed in these tests.
            Arc::new(GoalLock::new(Arc::new(
                crate::ports::goal_closure_repository::fakes::InMemoryGoalClosureRepository::new(),
            ))),
        );
        (goals, checkins, snapshots, computation, service)
    }

    async fn seed_goal(goals: &InMemoryGoalRepository, goal: Goal) -> Goal {
        goals.create(goal.clone()).await.unwrap();
        goal
    }

    #[tokio::test]
    async fn create_stamps_the_actor_with_equal_timestamps_and_normalises_the_note() {
        let (goals, _checkins, _snapshots, _computation, service) = setup();
        let goal = seed_goal(&goals, numeric_goal()).await;
        let actor = user();

        let checkin = service
            .create(&actor, goal.id, 120.0, day(10), Some("  week 2 \n"))
            .await
            .unwrap();

        assert_eq!(checkin.goal_id, goal.id);
        assert_eq!(checkin.entered_by, Some(actor.id));
        assert_eq!(checkin.value, 120.0);
        assert_eq!(checkin.measured_on, day(10));
        assert_eq!(checkin.note.as_deref(), Some("week 2"));
        assert_eq!(checkin.created_at, checkin.updated_at);
    }

    #[tokio::test]
    async fn create_rejects_every_invalid_input_without_writing() {
        let (goals, checkins, _snapshots, _computation, service) = setup();
        let yes_no = seed_goal(&goals, goal_with(GoalMeasure::YesNo)).await;
        let numeric = seed_goal(&goals, numeric_goal()).await;
        let actor = user();

        let unknown_goal = service
            .create(&actor, GoalId::new(), 1.0, day(10), None)
            .await;
        assert!(matches!(unknown_goal, Err(GoalCheckinError::GoalNotFound)));

        let yes_no_goal = service.create(&actor, yes_no.id, 1.0, day(10), None).await;
        assert!(matches!(yes_no_goal, Err(GoalCheckinError::NotNumeric)));

        for value in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            let result = service
                .create(&actor, numeric.id, value, day(10), None)
                .await;
            assert!(
                matches!(result, Err(GoalCheckinError::InvalidValue)),
                "{value}"
            );
        }

        let future = service.create(&actor, numeric.id, 1.0, day(16), None).await;
        assert!(matches!(future, Err(GoalCheckinError::FutureDate)));

        let overlong = "a".repeat(domain::MAX_CHECKIN_NOTE_CHARS + 1);
        let result = service
            .create(&actor, numeric.id, 1.0, day(10), Some(&overlong))
            .await;
        assert!(matches!(
            result,
            Err(GoalCheckinError::InvalidNote(CheckinNoteError::TooLong(len)))
                if len == domain::MAX_CHECKIN_NOTE_CHARS + 1
        ));

        assert_eq!(checkins.writes(), 0, "a rejected create must not write");
    }

    #[tokio::test]
    async fn create_accepts_a_past_date_before_the_goals_start() {
        let (goals, _checkins, _snapshots, _computation, service) = setup();
        let goal = seed_goal(&goals, numeric_goal()).await;

        // Late entry of an early measurement: before the start date is fine.
        let checkin = service
            .create(&user(), goal.id, 5.0, day(1).pred_opt().unwrap(), None)
            .await
            .unwrap();
        assert_eq!(checkin.measured_on, day(1).pred_opt().unwrap());
    }

    #[tokio::test]
    async fn the_create_check_order_is_pinned() {
        let (goals, _checkins, _snapshots, _computation, service) = setup();
        let yes_no = seed_goal(&goals, goal_with(GoalMeasure::YesNo)).await;
        let numeric = seed_goal(&goals, numeric_goal()).await;
        let actor = user();
        let overlong = "a".repeat(domain::MAX_CHECKIN_NOTE_CHARS + 1);

        // An unknown goal wins over everything else...
        assert!(matches!(
            service
                .create(&actor, GoalId::new(), f64::NAN, day(20), Some(&overlong))
                .await,
            Err(GoalCheckinError::GoalNotFound)
        ));
        // ...the yes/no measure wins over an invalid value...
        assert!(matches!(
            service
                .create(&actor, yes_no.id, f64::NAN, day(20), Some(&overlong))
                .await,
            Err(GoalCheckinError::NotNumeric)
        ));
        // ...the value wins over a future date...
        assert!(matches!(
            service
                .create(&actor, numeric.id, f64::NAN, day(20), Some(&overlong))
                .await,
            Err(GoalCheckinError::InvalidValue)
        ));
        // ...and the date wins over the note.
        assert!(matches!(
            service
                .create(&actor, numeric.id, 1.0, day(20), Some(&overlong))
                .await,
            Err(GoalCheckinError::FutureDate)
        ));
    }

    #[tokio::test]
    async fn update_changes_the_row_once_and_bumps_updated_at() {
        let (goals, checkins, _snapshots, _computation, service) = setup();
        let goal = seed_goal(&goals, numeric_goal()).await;
        let original = stored_checkin(goal.id, 10.0, day(10), Some("first"));
        checkins.create(original.clone()).await.unwrap();

        let edited = service
            .update(goal.id, original.id, 12.5, day(11), Some(" recounted "))
            .await
            .unwrap();

        assert_eq!(edited.value, 12.5);
        assert_eq!(edited.measured_on, day(11));
        assert_eq!(edited.note.as_deref(), Some("recounted"));
        assert_eq!(edited.created_at, original.created_at);
        assert!(edited.updated_at > original.updated_at);
        assert_eq!(checkins.update_writes.load(Ordering::Relaxed), 1);
    }

    #[tokio::test]
    async fn an_identical_resubmit_writes_nothing() {
        let (goals, checkins, _snapshots, _computation, service) = setup();
        let goal = seed_goal(&goals, numeric_goal()).await;
        let original = stored_checkin(goal.id, 10.0, day(10), Some("note"));
        checkins.create(original.clone()).await.unwrap();

        // Normalised to the stored values, so it is a no-op: no write, and
        // updated_at stays where the seed left it.
        let same = service
            .update(goal.id, original.id, 10.0, day(10), Some("  note \n"))
            .await
            .unwrap();

        assert_eq!(same, original);
        assert_eq!(checkins.update_writes.load(Ordering::Relaxed), 0);
    }

    #[tokio::test]
    async fn update_and_delete_report_the_right_not_founds() {
        let (goals, checkins, _snapshots, _computation, service) = setup();
        let goal_a = seed_goal(&goals, numeric_goal()).await;
        let goal_b = seed_goal(&goals, numeric_goal()).await;
        let checkin = stored_checkin(goal_a.id, 10.0, day(10), None);
        checkins.create(checkin.clone()).await.unwrap();

        // An unknown goal is a GoalNotFound...
        assert!(matches!(
            service
                .update(GoalId::new(), checkin.id, 1.0, day(10), None)
                .await,
            Err(GoalCheckinError::GoalNotFound)
        ));
        assert!(matches!(
            service.delete(GoalId::new(), checkin.id).await,
            Err(GoalCheckinError::GoalNotFound)
        ));
        // ...an unknown check-in on a real goal is a CheckinNotFound...
        assert!(matches!(
            service
                .update(goal_a.id, GoalCheckinId::new(), 1.0, day(10), None)
                .await,
            Err(GoalCheckinError::CheckinNotFound)
        ));
        assert!(matches!(
            service.delete(goal_a.id, GoalCheckinId::new()).await,
            Err(GoalCheckinError::CheckinNotFound)
        ));
        // ...and a check-in of another goal is a CheckinNotFound too, so its
        // existence is not leaked.
        assert!(matches!(
            service
                .update(goal_b.id, checkin.id, 1.0, day(10), None)
                .await,
            Err(GoalCheckinError::CheckinNotFound)
        ));
        assert!(matches!(
            service.delete(goal_b.id, checkin.id).await,
            Err(GoalCheckinError::CheckinNotFound)
        ));
        // The only write is the seeded create above.
        assert_eq!(checkins.writes(), 1, "a not-found must not write");
    }

    #[tokio::test]
    async fn the_update_check_order_is_pinned() {
        let (goals, checkins, _snapshots, _computation, service) = setup();
        let goal = seed_goal(&goals, numeric_goal()).await;
        let stored = stored_checkin(goal.id, 10.0, day(10), None);
        checkins.create(stored.clone()).await.unwrap();
        let overlong = "a".repeat(domain::MAX_CHECKIN_NOTE_CHARS + 1);

        // An unknown goal wins over an unknown check-in and an invalid value...
        assert!(matches!(
            service
                .update(
                    GoalId::new(),
                    GoalCheckinId::new(),
                    f64::NAN,
                    day(20),
                    Some(&overlong)
                )
                .await,
            Err(GoalCheckinError::GoalNotFound)
        ));
        // ...the check-in wins over the value...
        assert!(matches!(
            service
                .update(
                    goal.id,
                    GoalCheckinId::new(),
                    f64::NAN,
                    day(20),
                    Some(&overlong)
                )
                .await,
            Err(GoalCheckinError::CheckinNotFound)
        ));
        // ...the value wins over the date...
        assert!(matches!(
            service
                .update(goal.id, stored.id, f64::NAN, day(20), Some(&overlong))
                .await,
            Err(GoalCheckinError::InvalidValue)
        ));
        // ...and the date wins over the note.
        assert!(matches!(
            service
                .update(goal.id, stored.id, 1.0, day(20), Some(&overlong))
                .await,
            Err(GoalCheckinError::FutureDate)
        ));
    }

    #[tokio::test]
    async fn list_pages_newest_first_and_requires_the_goal_to_exist() {
        let (goals, checkins, _snapshots, _computation, service) = setup();
        let goal = seed_goal(&goals, numeric_goal()).await;

        // A goal with no check-ins lists an empty page, not an error.
        let page = service
            .list(goal.id, &PageRequest::new(None, None).unwrap())
            .await
            .unwrap();
        assert!(page.items.is_empty());
        assert_eq!(page.total, 0);

        for (value, day_n) in [(1.0, 10u32), (3.0, 12), (2.0, 11)] {
            checkins
                .create(stored_checkin(goal.id, value, day(day_n), None))
                .await
                .unwrap();
        }
        let page = service
            .list(goal.id, &PageRequest::new(None, None).unwrap())
            .await
            .unwrap();
        assert_eq!(
            page.items.iter().map(|c| c.value).collect::<Vec<_>>(),
            vec![3.0, 2.0, 1.0]
        );

        assert!(matches!(
            service
                .list(GoalId::new(), &PageRequest::new(None, None).unwrap())
                .await,
            Err(GoalCheckinError::GoalNotFound)
        ));
    }

    #[tokio::test]
    async fn latest_values_calls_the_repository_exactly_once_and_never_for_empty_input() {
        let (goals, checkins, _snapshots, _computation, service) = setup();
        let goal = seed_goal(&goals, numeric_goal()).await;
        checkins
            .create(stored_checkin(goal.id, 7.0, day(10), None))
            .await
            .unwrap();

        // Empty input performs no call at all.
        let empty = service.latest_values(&[]).await.unwrap();
        assert!(empty.is_empty());
        assert_eq!(checkins.latest_calls.load(Ordering::Relaxed), 0);

        let latest = service.latest_values(&[goal.id]).await.unwrap();
        assert_eq!(latest.get(&goal.id).map(|c| c.value), Some(7.0));
        assert_eq!(checkins.latest_calls.load(Ordering::Relaxed), 1);
    }

    #[tokio::test]
    async fn a_repository_failure_surfaces_as_the_typed_error() {
        let (goals, checkins, _snapshots, _computation, service) = setup();
        let goal = seed_goal(&goals, numeric_goal()).await;
        checkins.fail_create.store(true, Ordering::Relaxed);

        let result = service.create(&user(), goal.id, 1.0, day(10), None).await;
        assert!(matches!(result, Err(GoalCheckinError::Repository(_))));
    }

    #[tokio::test]
    async fn checkins_fire_no_snapshot_and_no_recompute() {
        let (goals, _checkins, snapshots, computation, service) = setup();
        let goal = seed_goal(&goals, numeric_goal()).await;

        let checkin = service
            .create(&user(), goal.id, 1.0, day(10), None)
            .await
            .unwrap();
        service
            .update(goal.id, checkin.id, 2.0, day(11), None)
            .await
            .unwrap();
        service.delete(goal.id, checkin.id).await.unwrap();

        assert_eq!(
            snapshots.snapshots.load(Ordering::Relaxed),
            0,
            "a check-in fires no snapshot (D5)"
        );
        assert!(
            computation.calls().is_empty(),
            "a check-in recomputes no statuses (3.20 adds the hook)"
        );
    }
}
