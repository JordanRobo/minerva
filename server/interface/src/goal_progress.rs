//! Read-time progress aggregates for goals (roadmap 3.17, D23).
//!
//! A goal's progress is the sum of the task counts across its linked
//! milestones, resolved on every read and never stored — D21 keeps
//! "no goal percentage" in the snapshot history, and D19's status rollup is
//! untouched. The whole point is that it costs exactly two batched lookups per
//! response or page, never one per row.

use std::collections::{HashMap, HashSet};

use application::ports::{GoalMilestoneRepository, RepositoryError, TaskCounts, TaskRepository};
use domain::{Goal, GoalId, MilestoneId};

/// The goal→milestone link map plus the milestone task counts behind the
/// progress figures on one response or page. Empty (the default) reports every
/// goal as having no milestones and no tasks.
#[derive(Default)]
pub(crate) struct GoalProgress {
    milestone_ids: HashMap<GoalId, Vec<MilestoneId>>,
    counts: HashMap<MilestoneId, TaskCounts>,
}

/// The progress figures for a single goal: how many milestones it links and
/// the summed task counts across them.
pub(crate) struct GoalRollup {
    pub milestone_count: u32,
    pub total: u32,
    pub done: u32,
}

impl GoalProgress {
    /// Sum the task counts of a goal's linked milestones (roadmap 3.17, D23).
    /// A milestone shared across goals counts in full under each; a task lives
    /// in at most one milestone, so nothing is ever double-counted. A milestone
    /// with no tasks raises the milestone count but adds no task.
    pub(crate) fn rollup(&self, goal_id: GoalId) -> GoalRollup {
        let ids = self
            .milestone_ids
            .get(&goal_id)
            .map(Vec::as_slice)
            .unwrap_or(&[]);
        let mut total = 0u32;
        let mut done = 0u32;
        for id in ids {
            if let Some(count) = self.counts.get(id) {
                total += count.total;
                done += count.done;
            }
        }
        GoalRollup {
            milestone_count: ids.len() as u32,
            total,
            done,
        }
    }
}

/// Resolve the progress rollups for the goals on one response or page in
/// EXACTLY two lookups (roadmap 3.17, D23): the goal→milestone link map, then
/// one grouped task-count over the deduplicated union of milestone ids. Both
/// lookups are skipped when there is nothing to sum — an empty page, or a page
/// where no goal links a milestone.
pub(crate) async fn load_goal_progress(
    links: &dyn GoalMilestoneRepository,
    tasks: &dyn TaskRepository,
    goals: &[Goal],
) -> Result<GoalProgress, RepositoryError> {
    if goals.is_empty() {
        return Ok(GoalProgress::default());
    }
    let goal_ids: Vec<GoalId> = goals.iter().map(|goal| goal.id).collect();
    let milestone_ids = links.milestone_ids_for_goals(&goal_ids).await?;
    // One grouped lookup over the deduplicated union of every linked milestone.
    let union: Vec<MilestoneId> = milestone_ids
        .values()
        .flatten()
        .copied()
        .collect::<HashSet<_>>()
        .into_iter()
        .collect();
    if union.is_empty() {
        return Ok(GoalProgress {
            milestone_ids,
            counts: HashMap::new(),
        });
    }
    let counts = tasks.task_counts_for_milestones(&union).await?;
    Ok(GoalProgress {
        milestone_ids,
        counts,
    })
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use domain::{CheckinCadence, GoalMeasure, MilestoneId, Task, TaskId, TaskStatus, UserId};

    use super::*;

    fn goal(id: u128) -> Goal {
        let now = chrono::Utc::now();
        Goal {
            id: GoalId(uuid::Uuid::from_u128(id)),
            title: "goal".into(),
            description: None,
            status: domain::Status::OnTrack,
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

    fn milestone(id: u128) -> MilestoneId {
        MilestoneId(uuid::Uuid::from_u128(id))
    }

    /// A link repository returning a fixed map and counting the calls.
    #[derive(Default)]
    struct CountingLinks {
        map: HashMap<GoalId, Vec<MilestoneId>>,
        calls: AtomicUsize,
    }

    #[async_trait::async_trait]
    impl GoalMilestoneRepository for CountingLinks {
        async fn milestone_ids_for_goals(
            &self,
            _goal_ids: &[GoalId],
        ) -> Result<HashMap<GoalId, Vec<MilestoneId>>, RepositoryError> {
            self.calls.fetch_add(1, Ordering::SeqCst);
            Ok(self.map.clone())
        }

        async fn link(&self, _: domain::GoalMilestone) -> Result<bool, RepositoryError> {
            unimplemented!("the progress loader never writes")
        }

        async fn unlink(&self, _: GoalId, _: MilestoneId) -> Result<bool, RepositoryError> {
            unimplemented!("the progress loader never writes")
        }

        async fn milestones_for_goal(
            &self,
            _: GoalId,
        ) -> Result<Vec<domain::Milestone>, RepositoryError> {
            unimplemented!("the progress loader does not list milestones")
        }

        async fn goals_for_milestone(&self, _: MilestoneId) -> Result<Vec<Goal>, RepositoryError> {
            unimplemented!("the progress loader does not list goals")
        }

        async fn milestones_for_goal_page(
            &self,
            _: GoalId,
            _: &application::pagination::PageRequest,
        ) -> Result<
            application::pagination::Page<application::ports::LinkedMilestone>,
            RepositoryError,
        > {
            unimplemented!("the progress loader does not page milestones")
        }

        async fn goals_for_milestone_page(
            &self,
            _: MilestoneId,
            _: &application::pagination::PageRequest,
        ) -> Result<application::pagination::Page<application::ports::LinkedGoal>, RepositoryError>
        {
            unimplemented!("the progress loader does not page goals")
        }

        async fn find_prompts_checkin(
            &self,
            _: GoalId,
            _: MilestoneId,
        ) -> Result<Option<bool>, RepositoryError> {
            unimplemented!("the progress loader never reads the reminder flag")
        }

        async fn set_prompts_checkin(
            &self,
            _: GoalId,
            _: MilestoneId,
            _: bool,
        ) -> Result<(), RepositoryError> {
            unimplemented!("the progress loader never writes the reminder flag")
        }
    }

    /// A task repository returning fixed counts and counting the calls.
    #[derive(Default)]
    struct CountingTasks {
        counts: HashMap<MilestoneId, TaskCounts>,
        calls: AtomicUsize,
    }

    #[async_trait::async_trait]
    impl TaskRepository for CountingTasks {
        async fn task_counts_for_milestones(
            &self,
            milestone_ids: &[MilestoneId],
        ) -> Result<HashMap<MilestoneId, TaskCounts>, RepositoryError> {
            self.calls.fetch_add(1, Ordering::SeqCst);
            Ok(milestone_ids
                .iter()
                .map(|id| {
                    (
                        *id,
                        self.counts
                            .get(id)
                            .copied()
                            .unwrap_or(TaskCounts { total: 0, done: 0 }),
                    )
                })
                .collect())
        }

        async fn create(&self, _: Task) -> Result<Task, RepositoryError> {
            unimplemented!("the progress loader never writes")
        }

        async fn find_by_id(&self, _: TaskId) -> Result<Option<Task>, RepositoryError> {
            unimplemented!("the progress loader never reads a task")
        }

        async fn find_by_ids(&self, _: &[TaskId]) -> Result<Vec<Task>, RepositoryError> {
            unimplemented!("the progress loader never reads a task")
        }

        async fn blocked_task_ids(&self, _: &[TaskId]) -> Result<HashSet<TaskId>, RepositoryError> {
            unimplemented!("the progress loader never checks blocking")
        }

        async fn update(&self, _: Task) -> Result<Task, RepositoryError> {
            unimplemented!("the progress loader never writes")
        }

        async fn set_status(&self, _: TaskId, _: TaskStatus) -> Result<Task, RepositoryError> {
            unimplemented!("the progress loader never writes")
        }

        async fn set_assignee(
            &self,
            _: TaskId,
            _: Option<UserId>,
        ) -> Result<Task, RepositoryError> {
            unimplemented!("the progress loader never writes")
        }

        async fn delete(&self, _: TaskId) -> Result<(), RepositoryError> {
            unimplemented!("the progress loader never writes")
        }

        async fn list_page(
            &self,
            _: &application::ports::TaskListFilter,
            _: &application::pagination::PageRequest,
        ) -> Result<application::pagination::Page<Task>, RepositoryError> {
            unimplemented!("the progress loader never lists tasks")
        }
    }

    #[test]
    fn a_goal_with_no_milestones_reports_zeros() {
        let progress = GoalProgress {
            milestone_ids: HashMap::from([(goal(1).id, vec![])]),
            counts: HashMap::new(),
        };
        let rollup = progress.rollup(goal(1).id);
        assert_eq!(rollup.milestone_count, 0);
        assert_eq!(rollup.total, 0);
        assert_eq!(rollup.done, 0);
    }

    #[test]
    fn tasks_sum_across_a_goals_milestones() {
        let goal_id = goal(1).id;
        let progress = GoalProgress {
            milestone_ids: HashMap::from([(goal_id, vec![milestone(10), milestone(11)])]),
            counts: HashMap::from([
                (milestone(10), TaskCounts { total: 4, done: 2 }),
                (milestone(11), TaskCounts { total: 6, done: 1 }),
            ]),
        };
        let rollup = progress.rollup(goal_id);
        assert_eq!(rollup.milestone_count, 2);
        assert_eq!(rollup.total, 10);
        assert_eq!(rollup.done, 3);
    }

    #[test]
    fn a_shared_milestone_counts_in_full_under_both_goals() {
        let shared = milestone(10);
        let progress = GoalProgress {
            milestone_ids: HashMap::from([
                (goal(1).id, vec![shared]),
                (goal(2).id, vec![shared, milestone(11)]),
            ]),
            counts: HashMap::from([
                (shared, TaskCounts { total: 5, done: 5 }),
                (milestone(11), TaskCounts { total: 2, done: 0 }),
            ]),
        };
        let one = progress.rollup(goal(1).id);
        assert_eq!(one.milestone_count, 1);
        assert_eq!(one.total, 5);
        assert_eq!(one.done, 5);
        let two = progress.rollup(goal(2).id);
        assert_eq!(two.milestone_count, 2);
        assert_eq!(two.total, 7);
        assert_eq!(two.done, 5);
    }

    #[test]
    fn a_taskless_milestone_counts_only_in_the_milestone_count() {
        let goal_id = goal(1).id;
        let progress = GoalProgress {
            milestone_ids: HashMap::from([(goal_id, vec![milestone(10), milestone(11)])]),
            counts: HashMap::from([(milestone(10), TaskCounts { total: 3, done: 1 })]),
        };
        let rollup = progress.rollup(goal_id);
        assert_eq!(rollup.milestone_count, 2);
        assert_eq!(rollup.total, 3);
        assert_eq!(rollup.done, 1);
    }

    #[tokio::test]
    async fn a_page_with_no_linked_milestones_skips_the_task_lookup() {
        let links = CountingLinks {
            map: HashMap::from([(goal(1).id, vec![]), (goal(2).id, vec![])]),
            calls: AtomicUsize::new(0),
        };
        let tasks = CountingTasks::default();
        let progress = load_goal_progress(&links, &tasks, &[goal(1), goal(2)])
            .await
            .unwrap();
        assert_eq!(links.calls.load(Ordering::SeqCst), 1);
        assert_eq!(tasks.calls.load(Ordering::SeqCst), 0);
        assert_eq!(progress.rollup(goal(1).id).total, 0);
    }

    #[tokio::test]
    async fn one_page_resolves_in_exactly_two_lookups() {
        // Three goals sharing two milestones, plus one goal with no links: the
        // loader must issue ONE link query and ONE grouped task-count query,
        // never one per goal (roadmap 3.17, D23).
        let links = CountingLinks {
            map: HashMap::from([
                (goal(1).id, vec![milestone(10), milestone(11)]),
                (goal(2).id, vec![milestone(11)]),
                (goal(3).id, vec![]),
            ]),
            calls: AtomicUsize::new(0),
        };
        let tasks = CountingTasks {
            counts: HashMap::from([
                (milestone(10), TaskCounts { total: 2, done: 2 }),
                (milestone(11), TaskCounts { total: 3, done: 1 }),
            ]),
            calls: AtomicUsize::new(0),
        };
        let progress = load_goal_progress(&links, &tasks, &[goal(1), goal(2), goal(3)])
            .await
            .unwrap();
        assert_eq!(links.calls.load(Ordering::SeqCst), 1);
        assert_eq!(tasks.calls.load(Ordering::SeqCst), 1);
        assert_eq!(progress.rollup(goal(1).id).total, 5);
        assert_eq!(progress.rollup(goal(2).id).total, 3);
        assert_eq!(progress.rollup(goal(3).id).milestone_count, 0);
    }

    #[tokio::test]
    async fn an_empty_page_issues_no_lookups() {
        let links = CountingLinks::default();
        let tasks = CountingTasks::default();
        let progress = load_goal_progress(&links, &tasks, &[]).await.unwrap();
        assert_eq!(links.calls.load(Ordering::SeqCst), 0);
        assert_eq!(tasks.calls.load(Ordering::SeqCst), 0);
        assert_eq!(progress.rollup(goal(1).id).total, 0);
    }
}
