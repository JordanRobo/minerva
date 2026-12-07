//! Persistence port for the goal–milestone relation.

use std::collections::HashMap;

use domain::{Goal, GoalId, GoalMilestone, Milestone, MilestoneId};

use crate::pagination::{Page, PageRequest};
use crate::ports::RepositoryError;

#[async_trait::async_trait]
pub trait GoalMilestoneRepository: Send + Sync {
    /// Idempotent: linking a pair that is already linked is a no-op. Returns
    /// whether a new link was created (`false` when the pair was already
    /// linked, including when a concurrent insert won the race).
    async fn link(&self, link: GoalMilestone) -> Result<bool, RepositoryError>;

    /// Idempotent: unlinking a pair that is not linked is a no-op. Returns
    /// whether a link was removed.
    async fn unlink(
        &self,
        goal_id: GoalId,
        milestone_id: MilestoneId,
    ) -> Result<bool, RepositoryError>;

    /// The milestones linked to the goal, ordered by target date (nulls
    /// last), then created_at, then id.
    async fn milestones_for_goal(&self, goal_id: GoalId)
    -> Result<Vec<Milestone>, RepositoryError>;

    /// The goals linked to the milestone, in the same order.
    async fn goals_for_milestone(
        &self,
        milestone_id: MilestoneId,
    ) -> Result<Vec<Goal>, RepositoryError>;

    /// One page of [`Self::milestones_for_goal`]: `total` counts only the
    /// linked rows and ignores paging (roadmap 3.10).
    async fn milestones_for_goal_page(
        &self,
        goal_id: GoalId,
        page: &PageRequest,
    ) -> Result<Page<Milestone>, RepositoryError>;

    /// One page of [`Self::goals_for_milestone`], same rules.
    async fn goals_for_milestone_page(
        &self,
        milestone_id: MilestoneId,
        page: &PageRequest,
    ) -> Result<Page<Goal>, RepositoryError>;

    /// The milestone ids linked to each of the given goals, in ONE query
    /// (roadmap 3.17, D23): every requested goal is a key, with an empty vec
    /// when it links nothing; empty input answers an empty map. Order within a
    /// goal's vec is unspecified — the only caller sums task counts.
    async fn milestone_ids_for_goals(
        &self,
        goal_ids: &[GoalId],
    ) -> Result<HashMap<GoalId, Vec<MilestoneId>>, RepositoryError>;
}
