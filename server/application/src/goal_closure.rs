//! The close-out service (roadmap 3.19 step 2, D24): closing a goal freezes
//! its final measured value, its ruler and dates, and a delivery snapshot of
//! what the milestone and task boards looked like at that moment; reopening
//! stamps who, when and why on the closure and hands the goal back, then
//! best-effort recomputes its automatic status.
//!
//! Closing never touches the goal itself — no status, owner, links or
//! check-ins — and the stored automatic status stays exactly as at closing.
//! The delivery counts come from LIVE task counts (D19's Complete rule
//! re-derived: a milestone counts done when it has at least one task and all
//! of them are Done), never from stored or overridden statuses, so the
//! snapshot says what was delivered, not what a label claimed.

use std::collections::HashMap;
use std::sync::Arc;

use domain::{
    ClosureNoteError, DeliverySnapshot, GoalClosure, GoalId, GoalMeasure, GoalOutcome,
    ReopenReasonError, UserId, normalize_closure_note, normalize_reopen_reason,
};

use crate::ports::{
    Clock, GoalCheckinRepository, GoalClosureCreateError, GoalClosureRepository,
    GoalMilestoneRepository, GoalReopenError, GoalRepository, RepositoryError, TaskRepository,
};
use crate::status_computation::StatusRecomputation;

/// Why a close or reopen failed. Carries no role check — permissions are an
/// HTTP concern.
#[derive(Debug)]
pub enum GoalClosureError {
    /// The goal does not exist.
    GoalNotFound,
    /// The goal already has a current closure (D24): reopen it first. Also
    /// the answer when a concurrent close wins the unique index.
    AlreadyClosed,
    /// Reopening a goal that was never closed, or whose closure was already
    /// reopened (D24).
    NotClosed,
    /// The closing note was rejected by [`normalize_closure_note`].
    InvalidNote(ClosureNoteError),
    /// The reopen reason was rejected by [`normalize_reopen_reason`] — blank
    /// reasons are refused, reopening a protected record must say why.
    InvalidReason(ReopenReasonError),
    /// Any other storage failure.
    Repository(RepositoryError),
}

impl std::fmt::Display for GoalClosureError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            GoalClosureError::GoalNotFound => write!(f, "the goal was not found"),
            GoalClosureError::AlreadyClosed => write!(f, "the goal is already closed"),
            GoalClosureError::NotClosed => write!(f, "the goal is not closed"),
            GoalClosureError::InvalidNote(error) => write!(f, "{error}"),
            GoalClosureError::InvalidReason(error) => write!(f, "{error}"),
            GoalClosureError::Repository(error) => write!(f, "{error}"),
        }
    }
}

impl std::error::Error for GoalClosureError {}

/// Closes and reopens goals; read sides are thin pass-throughs to the store.
pub struct GoalClosureService {
    goals: Arc<dyn GoalRepository>,
    closures: Arc<dyn GoalClosureRepository>,
    checkins: Arc<dyn GoalCheckinRepository>,
    goal_milestones: Arc<dyn GoalMilestoneRepository>,
    tasks: Arc<dyn TaskRepository>,
    computation: Arc<dyn StatusRecomputation>,
    clock: Arc<dyn Clock>,
}

impl GoalClosureService {
    /// No milestone repository on purpose: `milestones_total` is the linked
    /// count from `milestone_ids_for_goals`, so the delivery snapshot stays
    /// at exactly two lookups.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        goals: Arc<dyn GoalRepository>,
        closures: Arc<dyn GoalClosureRepository>,
        checkins: Arc<dyn GoalCheckinRepository>,
        goal_milestones: Arc<dyn GoalMilestoneRepository>,
        tasks: Arc<dyn TaskRepository>,
        computation: Arc<dyn StatusRecomputation>,
        clock: Arc<dyn Clock>,
    ) -> Self {
        Self {
            goals,
            closures,
            checkins,
            goal_milestones,
            tasks,
            computation,
            clock,
        }
    }

    /// Close a goal, freezing its record. Pinned order: the goal exists, it
    /// is not already closed, the note normalises, then the closure is built
    /// and written. `Achieved` is accepted below target — the judgment is
    /// the closer's, not an arithmetic comparison.
    pub async fn close(
        &self,
        actor: UserId,
        goal_id: GoalId,
        outcome: GoalOutcome,
        note: &str,
    ) -> Result<GoalClosure, GoalClosureError> {
        let goal = self
            .goals
            .find_by_id(goal_id)
            .await?
            .ok_or(GoalClosureError::GoalNotFound)?;
        if self.closures.is_closed(goal_id).await? {
            return Err(GoalClosureError::AlreadyClosed);
        }
        let note = normalize_closure_note(note).map_err(GoalClosureError::InvalidNote)?;
        // The frozen final value is the latest check-in's value, and only
        // for a numeric measure: a yes/no goal has no value to freeze, and
        // an unmeasured one nothing to read — no check-in query either way.
        let final_value = match goal.measure {
            GoalMeasure::Numeric { .. } => self
                .checkins
                .latest_for_goals(std::slice::from_ref(&goal_id))
                .await?
                .get(&goal_id)
                .map(|checkin| checkin.value),
            GoalMeasure::YesNo => None,
        };
        let delivery = self.delivery_snapshot(goal_id).await?;
        let closure = GoalClosure::new(
            goal_id,
            outcome,
            note,
            Some(actor),
            self.clock.now(),
            final_value,
            goal.measure.clone(),
            goal.start_date,
            goal.target_date,
            delivery,
        )
        .map_err(|err| RepositoryError::Unexpected(err.to_string()))?;
        Ok(self.closures.create(closure).await?)
    }

    /// Reopen a closed goal: stamp the current closure with who, when and
    /// why (the closure itself is never erased), then best-effort recompute
    /// the goal's automatic status — a failed recompute only warns, the
    /// reopen stands and the sweeps heal the status.
    pub async fn reopen(
        &self,
        actor: UserId,
        goal_id: GoalId,
        reason: &str,
    ) -> Result<GoalClosure, GoalClosureError> {
        // The existence check is a read that discards the goal; `ok_or`
        // alone answers GoalNotFound for an unknown id.
        self.goals
            .find_by_id(goal_id)
            .await?
            .ok_or(GoalClosureError::GoalNotFound)?;
        let reason = normalize_reopen_reason(reason).map_err(GoalClosureError::InvalidReason)?;
        let closure = self
            .closures
            .mark_reopened(goal_id, self.clock.now(), Some(actor), reason)
            .await?;
        if let Err(error) = self
            .computation
            .recompute_goals(std::slice::from_ref(&goal_id))
            .await
        {
            eprintln!("warning: recomputing goal {goal_id:?} after reopen failed: {error}");
        }
        Ok(closure)
    }

    /// The current closures of the given goals in one call; goals without
    /// one are absent. Empty input answers empty without touching the store.
    pub async fn current_for(
        &self,
        goal_ids: &[GoalId],
    ) -> Result<HashMap<GoalId, GoalClosure>, GoalClosureError> {
        if goal_ids.is_empty() {
            return Ok(HashMap::new());
        }
        Ok(self.closures.current_for_goals(goal_ids).await?)
    }

    /// Every closure of an existing goal, newest first — the store's order.
    pub async fn list(&self, goal_id: GoalId) -> Result<Vec<GoalClosure>, GoalClosureError> {
        self.goals
            .find_by_id(goal_id)
            .await?
            .ok_or(GoalClosureError::GoalNotFound)?;
        Ok(self.closures.list_for_goal(goal_id).await?)
    }

    /// The delivery counts frozen at closing: EXACTLY two lookups — linked
    /// milestone ids, then one grouped task count over them — the second one
    /// skipped entirely when the goal links nothing. A milestone counts done
    /// by D19's Complete rule re-derived from live counts: at least one
    /// task and every task Done.
    async fn delivery_snapshot(
        &self,
        goal_id: GoalId,
    ) -> Result<DeliverySnapshot, RepositoryError> {
        let milestones = self
            .goal_milestones
            .milestone_ids_for_goals(std::slice::from_ref(&goal_id))
            .await?
            .remove(&goal_id)
            .unwrap_or_default();
        if milestones.is_empty() {
            return Ok(DeliverySnapshot {
                milestones_total: 0,
                milestones_done: 0,
                tasks_total: 0,
                tasks_done: 0,
            });
        }
        let counts = self.tasks.task_counts_for_milestones(&milestones).await?;
        let tasks_total = counts.values().map(|count| count.total).sum();
        let tasks_done = counts.values().map(|count| count.done).sum();
        // The struct's invariants hold by construction: per milestone done
        // never exceeds total, and done milestones are a subset of linked
        // ones — hence the plain literal instead of the checked constructor.
        Ok(DeliverySnapshot {
            milestones_total: milestones.len() as u32,
            milestones_done: milestones
                .iter()
                .filter(|id| {
                    counts
                        .get(*id)
                        .is_some_and(|c| c.total > 0 && c.done == c.total)
                })
                .count() as u32,
            tasks_total,
            tasks_done,
        })
    }
}

impl From<RepositoryError> for GoalClosureError {
    fn from(error: RepositoryError) -> Self {
        GoalClosureError::Repository(error)
    }
}

impl From<GoalClosureCreateError> for GoalClosureError {
    fn from(error: GoalClosureCreateError) -> Self {
        match error {
            // A concurrent close won the unique index after our check.
            GoalClosureCreateError::AlreadyClosed => GoalClosureError::AlreadyClosed,
            GoalClosureCreateError::Repository(error) => GoalClosureError::Repository(error),
        }
    }
}

impl From<GoalReopenError> for GoalClosureError {
    fn from(error: GoalReopenError) -> Self {
        match error {
            GoalReopenError::NotClosed => GoalClosureError::NotClosed,
            GoalReopenError::Repository(error) => GoalClosureError::Repository(error),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicUsize, Ordering};

    use chrono::{DateTime, NaiveDate, Utc};
    use domain::{
        CheckinCadence, Goal, GoalCheckin, GoalCheckinId, GoalMilestone, MAX_CLOSURE_NOTE_CHARS,
        Milestone, MilestoneId, Status, Task, TaskId, TaskStatus,
    };

    use crate::pagination::{Page, PageRequest};
    use crate::ports::goal_checkin_repository::fakes::InMemoryGoalCheckinRepository;
    use crate::ports::goal_closure_repository::fakes::InMemoryGoalClosureRepository;
    use crate::ports::goal_repository::fakes::InMemoryGoalRepository;
    use crate::ports::task_repository::{TaskCounts, TaskListFilter};
    use crate::status_computation::fakes::{RecomputeCall, RecordingRecomputation};

    use super::*;

    fn day(day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 3, day).expect("valid date")
    }

    struct FixedClock;

    impl Clock for FixedClock {
        fn now(&self) -> DateTime<Utc> {
            day(15).and_hms_opt(9, 0, 0).expect("valid time").and_utc()
        }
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

    fn numeric() -> GoalMeasure {
        GoalMeasure::numeric("books", 0.0, 1000.0).expect("valid measure")
    }

    fn stored_checkin(goal_id: GoalId, value: f64, measured_on: NaiveDate) -> GoalCheckin {
        let at = day(12).and_hms_opt(9, 0, 0).expect("valid time").and_utc();
        GoalCheckin {
            id: GoalCheckinId::new(),
            goal_id,
            value,
            measured_on,
            note: None,
            entered_by: None,
            created_at: at,
            updated_at: at,
        }
    }

    /// In-memory check-in store plus the one call counter the close path
    /// must stay honest about.
    #[derive(Default)]
    struct CountingCheckins {
        store: InMemoryGoalCheckinRepository,
        latest_calls: AtomicUsize,
    }

    #[async_trait::async_trait]
    impl GoalCheckinRepository for CountingCheckins {
        async fn create(&self, checkin: GoalCheckin) -> Result<GoalCheckin, RepositoryError> {
            self.store.create(checkin).await
        }

        async fn find_by_id(
            &self,
            id: GoalCheckinId,
        ) -> Result<Option<GoalCheckin>, RepositoryError> {
            self.store.find_by_id(id).await
        }

        async fn list_page_for_goal(
            &self,
            goal_id: GoalId,
            page: &PageRequest,
        ) -> Result<Page<GoalCheckin>, RepositoryError> {
            self.store.list_page_for_goal(goal_id, page).await
        }

        async fn latest_for_goals(
            &self,
            goal_ids: &[GoalId],
        ) -> Result<HashMap<GoalId, GoalCheckin>, RepositoryError> {
            self.latest_calls.fetch_add(1, Ordering::SeqCst);
            self.store.latest_for_goals(goal_ids).await
        }

        async fn update(
            &self,
            id: GoalCheckinId,
            value: f64,
            measured_on: NaiveDate,
            note: Option<String>,
        ) -> Result<GoalCheckin, RepositoryError> {
            self.store.update(id, value, measured_on, note).await
        }

        async fn delete(&self, id: GoalCheckinId) -> Result<(), RepositoryError> {
            self.store.delete(id).await
        }
    }

    /// Closure store plus the call counters the close and read sides pin.
    #[derive(Default)]
    struct CountingClosures {
        store: InMemoryGoalClosureRepository,
        current_calls: AtomicUsize,
        create_calls: AtomicUsize,
    }

    #[async_trait::async_trait]
    impl GoalClosureRepository for CountingClosures {
        async fn create(
            &self,
            closure: GoalClosure,
        ) -> Result<GoalClosure, GoalClosureCreateError> {
            self.create_calls.fetch_add(1, Ordering::SeqCst);
            self.store.create(closure).await
        }

        async fn mark_reopened(
            &self,
            goal_id: GoalId,
            reopened_at: DateTime<Utc>,
            reopened_by: Option<UserId>,
            reason: String,
        ) -> Result<GoalClosure, GoalReopenError> {
            self.store
                .mark_reopened(goal_id, reopened_at, reopened_by, reason)
                .await
        }

        async fn current_for_goals(
            &self,
            goal_ids: &[GoalId],
        ) -> Result<HashMap<GoalId, GoalClosure>, RepositoryError> {
            self.current_calls.fetch_add(1, Ordering::SeqCst);
            self.store.current_for_goals(goal_ids).await
        }

        async fn closed_goal_ids(
            &self,
            goal_ids: &[GoalId],
        ) -> Result<HashSet<GoalId>, RepositoryError> {
            self.store.closed_goal_ids(goal_ids).await
        }

        async fn list_for_goal(
            &self,
            goal_id: GoalId,
        ) -> Result<Vec<GoalClosure>, RepositoryError> {
            self.store.list_for_goal(goal_id).await
        }
    }

    /// Link store serving only the linked-milestone-ids lookup; anything
    /// else means the close path grew a third lookup.
    #[derive(Default)]
    struct FakeLinks {
        rows: Mutex<Vec<(GoalId, MilestoneId)>>,
        ids_calls: AtomicUsize,
    }

    #[async_trait::async_trait]
    impl GoalMilestoneRepository for FakeLinks {
        async fn link(&self, link: GoalMilestone) -> Result<bool, RepositoryError> {
            self.rows
                .lock()
                .unwrap()
                .push((link.goal_id, link.milestone_id));
            Ok(true)
        }

        async fn unlink(
            &self,
            goal_id: GoalId,
            milestone_id: MilestoneId,
        ) -> Result<bool, RepositoryError> {
            let mut rows = self.rows.lock().unwrap();
            let before = rows.len();
            rows.retain(|row| *row != (goal_id, milestone_id));
            Ok(rows.len() < before)
        }

        async fn milestones_for_goal(
            &self,
            _goal_id: GoalId,
        ) -> Result<Vec<Milestone>, RepositoryError> {
            unimplemented!("the close path reads only milestone ids")
        }

        async fn goals_for_milestone(
            &self,
            _milestone_id: MilestoneId,
        ) -> Result<Vec<Goal>, RepositoryError> {
            unimplemented!("the close path reads only milestone ids")
        }

        async fn milestones_for_goal_page(
            &self,
            _goal_id: GoalId,
            _page: &PageRequest,
        ) -> Result<Page<crate::ports::goal_milestone_repository::LinkedMilestone>, RepositoryError>
        {
            unimplemented!("the close path reads only milestone ids")
        }

        async fn goals_for_milestone_page(
            &self,
            _milestone_id: MilestoneId,
            _page: &PageRequest,
        ) -> Result<Page<crate::ports::goal_milestone_repository::LinkedGoal>, RepositoryError>
        {
            unimplemented!("the close path reads only milestone ids")
        }

        async fn find_prompts_checkin(
            &self,
            _goal_id: GoalId,
            _milestone_id: MilestoneId,
        ) -> Result<Option<bool>, RepositoryError> {
            unimplemented!("the close path reads only milestone ids")
        }

        async fn set_prompts_checkin(
            &self,
            _goal_id: GoalId,
            _milestone_id: MilestoneId,
            _enabled: bool,
        ) -> Result<(), RepositoryError> {
            unimplemented!("the close path reads only milestone ids")
        }

        async fn milestone_ids_for_goals(
            &self,
            goal_ids: &[GoalId],
        ) -> Result<HashMap<GoalId, Vec<MilestoneId>>, RepositoryError> {
            self.ids_calls.fetch_add(1, Ordering::SeqCst);
            let rows = self.rows.lock().unwrap();
            Ok(goal_ids
                .iter()
                .map(|goal_id| {
                    (
                        *goal_id,
                        rows.iter()
                            .filter(|row| row.0 == *goal_id)
                            .map(|row| row.1)
                            .collect(),
                    )
                })
                .collect())
        }
    }

    /// Task store serving only the grouped count lookup; the delivery
    /// snapshot reads nothing else from tasks.
    #[derive(Default)]
    struct FakeTasks {
        counts: Mutex<HashMap<MilestoneId, TaskCounts>>,
        calls: AtomicUsize,
    }

    impl FakeTasks {
        fn set(&self, milestone_id: MilestoneId, total: u32, done: u32) {
            self.counts
                .lock()
                .unwrap()
                .insert(milestone_id, TaskCounts { total, done });
        }
    }

    #[async_trait::async_trait]
    impl TaskRepository for FakeTasks {
        async fn create(&self, _task: Task) -> Result<Task, RepositoryError> {
            unimplemented!("the close path reads only grouped counts")
        }

        async fn find_by_id(&self, _id: TaskId) -> Result<Option<Task>, RepositoryError> {
            unimplemented!("the close path reads only grouped counts")
        }

        async fn find_by_ids(&self, _ids: &[TaskId]) -> Result<Vec<Task>, RepositoryError> {
            unimplemented!("the close path reads only grouped counts")
        }

        async fn task_counts_for_milestones(
            &self,
            milestone_ids: &[MilestoneId],
        ) -> Result<HashMap<MilestoneId, TaskCounts>, RepositoryError> {
            self.calls.fetch_add(1, Ordering::SeqCst);
            let counts = self.counts.lock().unwrap();
            Ok(milestone_ids
                .iter()
                .map(|id| {
                    (
                        *id,
                        counts
                            .get(id)
                            .copied()
                            .unwrap_or(TaskCounts { total: 0, done: 0 }),
                    )
                })
                .collect())
        }

        async fn blocked_task_ids(
            &self,
            _task_ids: &[TaskId],
        ) -> Result<HashSet<TaskId>, RepositoryError> {
            unimplemented!("the close path reads only grouped counts")
        }

        async fn update(&self, _task: Task) -> Result<Task, RepositoryError> {
            unimplemented!("the close path reads only grouped counts")
        }

        async fn set_status(
            &self,
            _id: TaskId,
            _status: TaskStatus,
        ) -> Result<Task, RepositoryError> {
            unimplemented!("the close path reads only grouped counts")
        }

        async fn set_assignee(
            &self,
            _id: TaskId,
            _assignee_id: Option<UserId>,
        ) -> Result<Task, RepositoryError> {
            unimplemented!("the close path reads only grouped counts")
        }

        async fn delete(&self, _id: TaskId) -> Result<(), RepositoryError> {
            unimplemented!("the close path reads only grouped counts")
        }

        async fn list_page(
            &self,
            _filter: &TaskListFilter,
            _page: &PageRequest,
        ) -> Result<Page<Task>, RepositoryError> {
            unimplemented!("the close path reads only grouped counts")
        }
    }

    struct World {
        goals: Arc<InMemoryGoalRepository>,
        closures: Arc<CountingClosures>,
        checkins: Arc<CountingCheckins>,
        links: Arc<FakeLinks>,
        tasks: Arc<FakeTasks>,
        computation: Arc<RecordingRecomputation>,
        service: GoalClosureService,
    }

    fn world() -> World {
        let goals = Arc::new(InMemoryGoalRepository::new());
        let closures = Arc::new(CountingClosures::default());
        let checkins = Arc::new(CountingCheckins::default());
        let links = Arc::new(FakeLinks::default());
        let tasks = Arc::new(FakeTasks::default());
        let computation = Arc::new(RecordingRecomputation::new());
        let service = GoalClosureService::new(
            goals.clone(),
            closures.clone(),
            checkins.clone(),
            links.clone(),
            tasks.clone(),
            computation.clone(),
            Arc::new(FixedClock),
        );
        World {
            goals,
            closures,
            checkins,
            links,
            tasks,
            computation,
            service,
        }
    }

    #[tokio::test]
    async fn closing_freezes_the_goal_and_the_latest_checkin_value() {
        let world = world();
        let goal = world.goals.create(goal_with(numeric())).await.unwrap();
        world
            .checkins
            .store
            .create(stored_checkin(goal.id, 42.0, day(12)))
            .await
            .unwrap();
        let actor = UserId::new();

        let closure = world
            .service
            .close(actor, goal.id, GoalOutcome::Achieved, "  wrapped up  ")
            .await
            .unwrap();

        assert_eq!(closure.goal_id, goal.id);
        assert_eq!(closure.outcome, GoalOutcome::Achieved);
        assert_eq!(closure.note.as_deref(), Some("wrapped up"));
        assert_eq!(closure.closed_by, Some(actor));
        assert_eq!(closure.closed_at, FixedClock.now());
        assert_eq!(closure.final_value, Some(42.0));
        assert_eq!(closure.measure, goal.measure);
        assert_eq!(closure.start_date, goal.start_date);
        assert_eq!(closure.target_date, goal.target_date);
        assert_eq!(
            closure.delivery,
            DeliverySnapshot {
                milestones_total: 0,
                milestones_done: 0,
                tasks_total: 0,
                tasks_done: 0,
            }
        );
        // The latest check-in is read in one batch call…
        assert_eq!(world.checkins.latest_calls.load(Ordering::SeqCst), 1);
        // …an unlinked goal skips the task-count lookup entirely…
        assert_eq!(world.links.ids_calls.load(Ordering::SeqCst), 1);
        assert_eq!(world.tasks.calls.load(Ordering::SeqCst), 0);
        // …and closing changes nothing else — no recompute.
        assert!(world.computation.calls().is_empty());
    }

    #[tokio::test]
    async fn an_unmeasured_numeric_goal_freezes_none_but_still_reads_once() {
        let world = world();
        let goal = world.goals.create(goal_with(numeric())).await.unwrap();

        let closure = world
            .service
            .close(UserId::new(), goal.id, GoalOutcome::NotAchieved, "")
            .await
            .unwrap();

        assert_eq!(closure.final_value, None);
        assert_eq!(closure.note, None);
        assert_eq!(world.checkins.latest_calls.load(Ordering::SeqCst), 1);
    }

    #[tokio::test]
    async fn a_yes_no_goal_freezes_no_value_and_asks_no_checkin() {
        let world = world();
        let goal = world
            .goals
            .create(goal_with(GoalMeasure::YesNo))
            .await
            .unwrap();

        let closure = world
            .service
            .close(UserId::new(), goal.id, GoalOutcome::Achieved, "")
            .await
            .unwrap();

        assert_eq!(closure.final_value, None);
        assert_eq!(world.checkins.latest_calls.load(Ordering::SeqCst), 0);
    }

    #[tokio::test]
    async fn delivery_counts_come_from_live_task_counts_in_two_lookups() {
        let world = world();
        let goal = world.goals.create(goal_with(numeric())).await.unwrap();
        let (m1, m2, m3) = (MilestoneId::new(), MilestoneId::new(), MilestoneId::new());
        world
            .links
            .rows
            .lock()
            .unwrap()
            .extend([(goal.id, m1), (goal.id, m2), (goal.id, m3)]);
        // Live counts decide: all-Done with at least one task counts;
        // partial and empty ones do not, whatever a label might claim.
        world.tasks.set(m1, 3, 3);
        world.tasks.set(m2, 2, 1);
        world.tasks.set(m3, 0, 0);

        let closure = world
            .service
            .close(UserId::new(), goal.id, GoalOutcome::NotAchieved, "")
            .await
            .unwrap();

        assert_eq!(
            closure.delivery,
            DeliverySnapshot {
                milestones_total: 3,
                milestones_done: 1,
                tasks_total: 5,
                tasks_done: 4,
            }
        );
        assert_eq!(world.links.ids_calls.load(Ordering::SeqCst), 1);
        assert_eq!(world.tasks.calls.load(Ordering::SeqCst), 1);
    }

    #[tokio::test]
    async fn closing_a_closed_goal_is_refused_and_writes_nothing() {
        let world = world();
        let goal = world.goals.create(goal_with(numeric())).await.unwrap();
        world
            .service
            .close(UserId::new(), goal.id, GoalOutcome::Achieved, "")
            .await
            .unwrap();
        let first_calls = world.closures.create_calls.load(Ordering::SeqCst);

        let error = world
            .service
            .close(UserId::new(), goal.id, GoalOutcome::NotAchieved, "again")
            .await
            .unwrap_err();
        assert!(matches!(error, GoalClosureError::AlreadyClosed));
        assert_eq!(
            world.closures.create_calls.load(Ordering::SeqCst),
            first_calls
        );
    }

    #[tokio::test]
    async fn a_concurrent_close_winning_the_index_maps_to_already_closed() {
        // The pre-check said open; the unique index says otherwise.
        struct Loser;

        #[async_trait::async_trait]
        impl GoalClosureRepository for Loser {
            async fn create(
                &self,
                _closure: GoalClosure,
            ) -> Result<GoalClosure, GoalClosureCreateError> {
                Err(GoalClosureCreateError::AlreadyClosed)
            }

            async fn mark_reopened(
                &self,
                _goal_id: GoalId,
                _reopened_at: DateTime<Utc>,
                _reopened_by: Option<UserId>,
                _reason: String,
            ) -> Result<GoalClosure, GoalReopenError> {
                unimplemented!()
            }

            async fn current_for_goals(
                &self,
                _goal_ids: &[GoalId],
            ) -> Result<HashMap<GoalId, GoalClosure>, RepositoryError> {
                unimplemented!()
            }

            async fn closed_goal_ids(
                &self,
                _goal_ids: &[GoalId],
            ) -> Result<HashSet<GoalId>, RepositoryError> {
                Ok(HashSet::new())
            }

            async fn list_for_goal(
                &self,
                _goal_id: GoalId,
            ) -> Result<Vec<GoalClosure>, RepositoryError> {
                unimplemented!()
            }
        }

        let world = world();
        let goal = world.goals.create(goal_with(numeric())).await.unwrap();
        let service = GoalClosureService::new(
            world.goals.clone(),
            Arc::new(Loser),
            world.checkins.clone(),
            world.links.clone(),
            world.tasks.clone(),
            world.computation.clone(),
            Arc::new(FixedClock),
        );

        let error = service
            .close(UserId::new(), goal.id, GoalOutcome::Achieved, "")
            .await
            .unwrap_err();
        assert!(matches!(error, GoalClosureError::AlreadyClosed));
    }

    #[tokio::test]
    async fn achieved_below_target_is_the_closers_judgment() {
        let world = world();
        let goal = world.goals.create(goal_with(numeric())).await.unwrap();
        world
            .checkins
            .store
            .create(stored_checkin(goal.id, 10.0, day(12)))
            .await
            .unwrap();

        // 10 of a 1000 maximum — the service never compares the numbers.
        let closure = world
            .service
            .close(UserId::new(), goal.id, GoalOutcome::Achieved, "")
            .await
            .unwrap();
        assert_eq!(closure.final_value, Some(10.0));
    }

    #[tokio::test]
    async fn an_over_long_note_is_rejected_before_anything_is_frozen() {
        let world = world();
        let goal = world.goals.create(goal_with(numeric())).await.unwrap();

        let error = world
            .service
            .close(
                UserId::new(),
                goal.id,
                GoalOutcome::Achieved,
                &"x".repeat(MAX_CLOSURE_NOTE_CHARS + 1),
            )
            .await
            .unwrap_err();

        assert!(matches!(error, GoalClosureError::InvalidNote(_)));
        assert!(
            world
                .closures
                .store
                .list_for_goal(goal.id)
                .await
                .unwrap()
                .is_empty()
        );
        assert_eq!(world.checkins.latest_calls.load(Ordering::SeqCst), 0);
        assert_eq!(world.links.ids_calls.load(Ordering::SeqCst), 0);
    }

    #[tokio::test]
    async fn closing_checks_the_goal_then_the_closed_flag_then_the_note() {
        let world = world();
        let goal = world.goals.create(goal_with(numeric())).await.unwrap();
        let long_note = "x".repeat(MAX_CLOSURE_NOTE_CHARS + 1);

        // Unknown goal: not even the closure store is asked.
        let error = world
            .service
            .close(
                UserId::new(),
                GoalId::new(),
                GoalOutcome::Achieved,
                &long_note,
            )
            .await
            .unwrap_err();
        assert!(matches!(error, GoalClosureError::GoalNotFound));

        // Already closed with an invalid note: the closed flag answers first.
        world
            .service
            .close(UserId::new(), goal.id, GoalOutcome::Achieved, "")
            .await
            .unwrap();
        let error = world
            .service
            .close(UserId::new(), goal.id, GoalOutcome::Achieved, &long_note)
            .await
            .unwrap_err();
        assert!(matches!(error, GoalClosureError::AlreadyClosed));
    }

    #[tokio::test]
    async fn reopening_stamps_the_closure_and_recomputes_once() {
        let world = world();
        let goal = world
            .goals
            .create(goal_with(GoalMeasure::YesNo))
            .await
            .unwrap();
        let closer = UserId::new();
        world
            .service
            .close(closer, goal.id, GoalOutcome::Achieved, "")
            .await
            .unwrap();

        let actor = UserId::new();
        let reopened = world
            .service
            .reopen(actor, goal.id, "  entered wrong  ")
            .await
            .unwrap();

        let reopen = reopened.reopen.clone().expect("stamped reopen");
        assert_eq!(reopen.reopened_at, FixedClock.now());
        assert_eq!(reopen.reopened_by, Some(actor));
        assert_eq!(reopen.reason, "entered wrong");
        assert_eq!(reopened.closed_by, Some(closer)); // the record is kept, not erased
        assert!(
            !world.closures.store.is_closed(goal.id).await.unwrap(),
            "the reopened goal is open again"
        );
        assert_eq!(
            world.computation.calls(),
            vec![RecomputeCall::Goals(vec![goal.id])]
        );
    }

    #[tokio::test]
    async fn reopening_checks_the_goal_then_the_reason_then_the_store() {
        // Unknown goal with a blank reason: existence answers first.
        let world = world();
        let error = world
            .service
            .reopen(UserId::new(), GoalId::new(), "")
            .await
            .unwrap_err();
        assert!(matches!(error, GoalClosureError::GoalNotFound));

        // Open goal with a blank reason: validation beats the store's answer.
        let goal = world
            .goals
            .create(goal_with(GoalMeasure::YesNo))
            .await
            .unwrap();
        let error = world
            .service
            .reopen(UserId::new(), goal.id, "   ")
            .await
            .unwrap_err();
        assert!(matches!(error, GoalClosureError::InvalidReason(_)));

        // Reopening twice: the second finds no current closure.
        world
            .service
            .close(UserId::new(), goal.id, GoalOutcome::Achieved, "")
            .await
            .unwrap();
        world
            .service
            .reopen(UserId::new(), goal.id, "why")
            .await
            .unwrap();
        let error = world
            .service
            .reopen(UserId::new(), goal.id, "why")
            .await
            .unwrap_err();
        assert!(matches!(error, GoalClosureError::NotClosed));
    }

    #[tokio::test]
    async fn a_failing_recompute_leaves_the_reopen_standing() {
        let world = world();
        let goal = world
            .goals
            .create(goal_with(GoalMeasure::YesNo))
            .await
            .unwrap();
        world
            .service
            .close(UserId::new(), goal.id, GoalOutcome::Achieved, "")
            .await
            .unwrap();
        world.computation.set_fail(true);

        let reopened = world
            .service
            .reopen(UserId::new(), goal.id, "fix")
            .await
            .unwrap();
        assert!(reopened.reopen.is_some());
    }

    #[tokio::test]
    async fn reopening_frees_the_slot_for_a_new_close() {
        let world = world();
        let goal = world
            .goals
            .create(goal_with(GoalMeasure::YesNo))
            .await
            .unwrap();
        world
            .service
            .close(UserId::new(), goal.id, GoalOutcome::Achieved, "")
            .await
            .unwrap();
        world
            .service
            .reopen(UserId::new(), goal.id, "wrong")
            .await
            .unwrap();

        world
            .service
            .close(
                UserId::new(),
                goal.id,
                GoalOutcome::NotAchieved,
                "second time",
            )
            .await
            .unwrap();
        assert_eq!(
            world
                .closures
                .store
                .list_for_goal(goal.id)
                .await
                .unwrap()
                .len(),
            2
        );
    }

    #[tokio::test]
    async fn the_history_is_newest_first_and_unknown_goals_are_not_found() {
        let world = world();
        let goal = world
            .goals
            .create(goal_with(GoalMeasure::YesNo))
            .await
            .unwrap();
        let at = |d: u32| day(d).and_hms_opt(9, 0, 0).expect("valid time").and_utc();
        // Two rows in the history: the first is reopened to free the slot,
        // exactly how a real goal accumulates two closures.
        world
            .closures
            .store
            .create(literal_closure(goal.id, GoalOutcome::Achieved, at(1)))
            .await
            .unwrap();
        world
            .closures
            .store
            .mark_reopened(goal.id, at(2), None, "why".to_owned())
            .await
            .unwrap();
        world
            .closures
            .store
            .create(literal_closure(goal.id, GoalOutcome::NotAchieved, at(3)))
            .await
            .unwrap();

        let history = world.service.list(goal.id).await.unwrap();
        assert_eq!(history.len(), 2);
        assert_eq!(history[0].closed_at, at(3));
        assert_eq!(history[1].closed_at, at(1));

        let error = world.service.list(GoalId::new()).await.unwrap_err();
        assert!(matches!(error, GoalClosureError::GoalNotFound));
    }

    fn literal_closure(
        goal_id: GoalId,
        outcome: GoalOutcome,
        closed_at: DateTime<Utc>,
    ) -> GoalClosure {
        GoalClosure {
            id: domain::GoalClosureId(uuid::Uuid::new_v4()),
            goal_id,
            outcome,
            note: None,
            closed_by: None,
            closed_at,
            final_value: None,
            measure: GoalMeasure::YesNo,
            start_date: day(1),
            target_date: Some(day(31)),
            delivery: DeliverySnapshot {
                milestones_total: 0,
                milestones_done: 0,
                tasks_total: 0,
                tasks_done: 0,
            },
            reopen: None,
        }
    }

    #[tokio::test]
    async fn current_for_is_one_batch_call_and_empty_input_touches_nothing() {
        let world = world();
        let closed = world
            .goals
            .create(goal_with(GoalMeasure::YesNo))
            .await
            .unwrap();
        let open = world
            .goals
            .create(goal_with(GoalMeasure::YesNo))
            .await
            .unwrap();
        world
            .service
            .close(UserId::new(), closed.id, GoalOutcome::Achieved, "")
            .await
            .unwrap();

        let current = world
            .service
            .current_for(&[closed.id, open.id, GoalId::new()])
            .await
            .unwrap();
        assert_eq!(
            current.keys().copied().collect::<HashSet<_>>(),
            HashSet::from([closed.id])
        );
        assert_eq!(world.closures.current_calls.load(Ordering::SeqCst), 1);

        assert!(world.service.current_for(&[]).await.unwrap().is_empty());
        assert_eq!(world.closures.current_calls.load(Ordering::SeqCst), 1);
    }

    #[tokio::test]
    async fn closing_and_reopening_an_unknown_goal_is_not_found() {
        let world = world();
        assert!(matches!(
            world
                .service
                .close(UserId::new(), GoalId::new(), GoalOutcome::Achieved, "")
                .await,
            Err(GoalClosureError::GoalNotFound)
        ));
        assert!(matches!(
            world
                .service
                .reopen(UserId::new(), GoalId::new(), "why")
                .await,
            Err(GoalClosureError::GoalNotFound)
        ));
    }
}
