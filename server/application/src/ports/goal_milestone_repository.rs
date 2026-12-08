//! Persistence port for the goal–milestone relation.

use std::collections::HashMap;

use domain::{Goal, GoalId, GoalMilestone, Milestone, MilestoneId};

use crate::pagination::{Page, PageRequest};
use crate::ports::RepositoryError;

/// One linked milestone with the check-in reminder flag its link carries
/// (roadmap 3.18, D24). The flag belongs to the link, not to the milestone,
/// so it travels beside the entity rather than inside it.
#[derive(Debug, Clone, PartialEq)]
pub struct LinkedMilestone {
    pub milestone: Milestone,
    pub prompts_checkin: bool,
}

/// One linked goal with the check-in reminder flag its link carries
/// (roadmap 3.18, D24). See [`LinkedMilestone`].
#[derive(Debug, Clone, PartialEq)]
pub struct LinkedGoal {
    pub goal: Goal,
    pub prompts_checkin: bool,
}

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
    /// linked rows and ignores paging (roadmap 3.10). Each row carries the
    /// reminder flag of its link (roadmap 3.18, D24).
    async fn milestones_for_goal_page(
        &self,
        goal_id: GoalId,
        page: &PageRequest,
    ) -> Result<Page<LinkedMilestone>, RepositoryError>;

    /// One page of [`Self::goals_for_milestone`], same rules.
    async fn goals_for_milestone_page(
        &self,
        milestone_id: MilestoneId,
        page: &PageRequest,
    ) -> Result<Page<LinkedGoal>, RepositoryError>;

    /// The reminder flag of one link, or `None` when the pair is not linked
    /// (roadmap 3.18, D24).
    async fn find_prompts_checkin(
        &self,
        goal_id: GoalId,
        milestone_id: MilestoneId,
    ) -> Result<Option<bool>, RepositoryError>;

    /// Set the reminder flag of the link (roadmap 3.18, D24): one
    /// single-column write that cannot clobber anything else; repeating the
    /// stored value is harmless. An unlinked pair is a `NotFound`.
    async fn set_prompts_checkin(
        &self,
        goal_id: GoalId,
        milestone_id: MilestoneId,
        enabled: bool,
    ) -> Result<(), RepositoryError>;

    /// The milestone ids linked to each of the given goals, in ONE query
    /// (roadmap 3.17, D23): every requested goal is a key, with an empty vec
    /// when it links nothing; empty input answers an empty map. Order within a
    /// goal's vec is unspecified — the only caller sums task counts.
    async fn milestone_ids_for_goals(
        &self,
        goal_ids: &[GoalId],
    ) -> Result<HashMap<GoalId, Vec<MilestoneId>>, RepositoryError>;
}
